pub mod kvp;
pub mod query;
pub mod query_history;

// Re-export
pub use anyhow;
use anyhow::Context as _;
pub use gpui;
use gpui::{App, AppContext, Global};
pub use indoc::indoc;
pub use inventory;
pub use paths::database_dir;
pub use sqlez;
pub use sqlez_macros;
pub use uuid;

pub use release_channel::RELEASE_CHANNEL;
use release_channel::ReleaseChannel;
use sqlez::domain::Migrator;
use sqlez::migrations::UnknownMigrationsError;
use sqlez::thread_safe_connection::ThreadSafeConnection;
use sqlez_macros::sql;
use std::fs::create_dir_all;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{LazyLock, atomic::Ordering};
use util::{ResultExt, maybe};

pub use env_var::{EnvVar, bool_env_var, env_var};

/// Whether ZZZ is running in stateless mode.
/// When true, ZZZ will use in-memory databases instead of persistent storage.
pub static ZZZ_STATELESS: LazyLock<bool> = bool_env_var!("ZZZ_STATELESS");

/// A migration registered via `static_connection!` and collected at link time.
pub struct DomainMigration {
    pub name: &'static str,
    pub migrations: &'static [&'static str],
    pub dependencies: &'static [&'static str],
    pub should_allow_migration_change: fn(usize, &str, &str) -> bool,
}

inventory::collect!(DomainMigration);

/// The shared database connection backing all domain-specific DB wrappers.
/// Set as a GPUI global per-App. Falls back to a shared LazyLock if not set.
pub struct AppDatabase(pub ThreadSafeConnection);

impl Global for AppDatabase {}

/// Migrator that runs all inventory-registered domain migrations.
pub struct AppMigrator;

impl Migrator for AppMigrator {
    fn migrate(connection: &sqlez::connection::Connection) -> anyhow::Result<()> {
        let registrations: Vec<&DomainMigration> = inventory::iter::<DomainMigration>().collect();
        let sorted = topological_sort(&registrations)?;
        for reg in &sorted {
            let mut should_allow = reg.should_allow_migration_change;
            connection.migrate(reg.name, reg.migrations, &mut should_allow)?;
        }
        Ok(())
    }
}

impl AppDatabase {
    /// Opens the production database and runs all inventory-registered
    /// migrations in dependency order.
    pub fn new() -> Self {
        let db_dir = database_dir();
        let connection = gpui::block_on(open_db::<AppMigrator>(db_dir, *RELEASE_CHANNEL));
        Self(connection)
    }

    /// Creates a new in-memory database with a unique name and runs all
    /// inventory-registered migrations in dependency order.
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_new() -> Self {
        let name = format!("test-db-{}", uuid::Uuid::new_v4());
        let connection = gpui::block_on(open_test_db::<AppMigrator>(&name));
        Self(connection)
    }

    /// Returns the per-App connection if set, otherwise falls back to
    /// the shared LazyLock.
    pub fn global(cx: &App) -> &ThreadSafeConnection {
        if let Some(db) = cx.try_global::<Self>() {
            return &db.0;
        }

        #[cfg(any(feature = "test-support", test))]
        {
            return &TEST_APP_DATABASE.0;
        }

        #[cfg(not(any(feature = "test-support", test)))]
        {
            panic!("database not initialized");
        }
    }
}

fn topological_sort<'a>(
    registrations: &[&'a DomainMigration],
) -> anyhow::Result<Vec<&'a DomainMigration>> {
    let mut sorted: Vec<&DomainMigration> = Vec::new();
    let mut visited: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut visiting: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut registered_names = std::collections::HashSet::new();
    for registration in registrations {
        anyhow::ensure!(
            registered_names.insert(registration.name),
            "database migration domain {:?} is registered more than once",
            registration.name
        );
    }

    fn visit<'a>(
        name: &str,
        registrations: &[&'a DomainMigration],
        sorted: &mut Vec<&'a DomainMigration>,
        visited: &mut std::collections::HashSet<&'a str>,
        visiting: &mut std::collections::HashSet<&'a str>,
    ) -> anyhow::Result<()> {
        if visited.contains(name) {
            return Ok(());
        }
        let reg = registrations
            .iter()
            .find(|registration| registration.name == name)
            .with_context(|| format!("database migration dependency {name:?} is not registered"))?;
        anyhow::ensure!(
            visiting.insert(reg.name),
            "database migration dependency cycle includes {:?}",
            reg.name
        );
        for dependency in reg.dependencies {
            visit(dependency, registrations, sorted, visited, visiting)?;
        }
        visiting.remove(reg.name);
        visited.insert(reg.name);
        sorted.push(reg);
        Ok(())
    }

    for reg in registrations {
        visit(
            reg.name,
            registrations,
            &mut sorted,
            &mut visited,
            &mut visiting,
        )?;
    }
    Ok(sorted)
}

/// Shared fallback `AppDatabase` used when no per-App global is set.
#[cfg(any(test, feature = "test-support"))]
static TEST_APP_DATABASE: LazyLock<AppDatabase> = LazyLock::new(AppDatabase::test_new);

const CONNECTION_INITIALIZE_QUERY: &str = sql!(
    PRAGMA foreign_keys=TRUE;
);

const DB_INITIALIZE_QUERY: &str = sql!(
    PRAGMA journal_mode=WAL;
    PRAGMA busy_timeout=500;
    PRAGMA case_sensitive_like=TRUE;
    PRAGMA synchronous=NORMAL;
);

const FALLBACK_DB_NAME: &str = "FALLBACK_MEMORY_DB";

const DB_FILE_NAME: &str = "db.sqlite";

static ALL_FILE_DB_FAILED: LazyLock<AtomicBool> = LazyLock::new(|| AtomicBool::new(false));

static FILE_DB_MIGRATED_BY_NEWER_VERSION: AtomicBool = AtomicBool::new(false);

/// Why a database file wasn't loaded and an in-memory database replaced it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileDbFailure {
    /// A newer version of the app migrated the release channel's database.
    NewerVersion,
    Other,
}

pub fn file_db_failure() -> Option<FileDbFailure> {
    if FILE_DB_MIGRATED_BY_NEWER_VERSION.load(Ordering::Acquire) {
        Some(FileDbFailure::NewerVersion)
    } else if ALL_FILE_DB_FAILED.load(Ordering::Acquire) {
        Some(FileDbFailure::Other)
    } else {
        None
    }
}

/// A type that can be used as a database scope for path construction.
pub trait DbScope {
    fn scope_name(&self) -> &str;

    /// Whether all release channels share this scope's database.
    fn is_shared(&self) -> bool {
        false
    }
}

impl DbScope for ReleaseChannel {
    fn scope_name(&self) -> &str {
        self.dev_name()
    }
}

/// A database scope shared across all release channels.
pub struct GlobalDbScope;

impl DbScope for GlobalDbScope {
    fn scope_name(&self) -> &'static str {
        "global"
    }

    fn is_shared(&self) -> bool {
        true
    }
}

/// Returns the path to the `AppDatabase` SQLite file for the given scope
/// under `db_dir`.
pub fn db_path(db_dir: &Path, scope: impl DbScope) -> PathBuf {
    db_dir
        .join(format!("0-{}", scope.scope_name()))
        .join(DB_FILE_NAME)
}

/// Open or create a database at the given directory path.
/// This will retry a couple times if there are failures. If opening fails once, the db directory
/// is moved to a backup folder and a new one is created. If that fails, a shared in memory db is created.
/// In either case, static variables are set so that the user can be notified.
pub async fn open_db<M: Migrator + 'static>(
    db_dir: &Path,
    scope: impl DbScope,
) -> ThreadSafeConnection {
    if *ZZZ_STATELESS {
        return open_fallback_db::<M>().await;
    }

    let shared = scope.is_shared();
    let db_path = db_path(db_dir, scope);

    let connection = maybe!(async {
        if let Some(parent) = db_path.parent() {
            create_dir_all(parent)
                .context("Could not create db directory")
                .log_err()?;
        }
        open_main_db::<M>(&db_path, shared).await
    })
    .await;

    if let Some(connection) = connection {
        return connection;
    }

    // Set another static ref so that we can escalate the notification
    ALL_FILE_DB_FAILED.store(true, Ordering::Release);

    // If still failed, create an in memory db with a known name
    open_fallback_db::<M>().await
}

async fn open_main_db<M: Migrator>(db_path: &Path, shared: bool) -> Option<ThreadSafeConnection> {
    log::trace!("Opening database {}", db_path.display());
    ThreadSafeConnection::builder::<M>(db_path.to_string_lossy().as_ref(), true)
        .with_db_initialization_query(DB_INITIALIZE_QUERY)
        .with_connection_initialize_query(CONNECTION_INITIALIZE_QUERY)
        .build()
        .await
        .inspect_err(|error| {
            // Only the release channel's database holds the workspace.
            if !shared && error.is::<UnknownMigrationsError>() {
                FILE_DB_MIGRATED_BY_NEWER_VERSION.store(true, Ordering::Release);
            }
        })
        .log_err()
}

async fn open_fallback_db<M: Migrator>() -> ThreadSafeConnection {
    log::warn!("Opening fallback in-memory database");
    ThreadSafeConnection::builder::<M>(FALLBACK_DB_NAME, false)
        .with_db_initialization_query(DB_INITIALIZE_QUERY)
        .with_connection_initialize_query(CONNECTION_INITIALIZE_QUERY)
        .build()
        .await
        .expect("invariant: the hardcoded in-memory database schema is valid")
}

#[cfg(any(test, feature = "test-support"))]
pub async fn open_test_db<M: Migrator>(db_name: &str) -> ThreadSafeConnection {
    use sqlez::thread_safe_connection::locking_queue;

    ThreadSafeConnection::builder::<M>(db_name, false)
        .with_db_initialization_query(DB_INITIALIZE_QUERY)
        .with_connection_initialize_query(CONNECTION_INITIALIZE_QUERY)
        // Serialize queued writes via a mutex and run them synchronously
        .with_write_queue_constructor(locking_queue())
        .build()
        .await
        .unwrap()
}

/// Implements a basic DB wrapper for a given domain
///
/// Arguments:
/// - type of connection wrapper
/// - dependencies, whose migrations should be run prior to this domain's migrations
#[macro_export]
macro_rules! static_connection {
    ($t:ident, [ $($d:ty),* ]) => {
        impl ::std::ops::Deref for $t {
            type Target = $crate::sqlez::thread_safe_connection::ThreadSafeConnection;

            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }

        impl ::std::clone::Clone for $t {
            fn clone(&self) -> Self {
                $t(self.0.clone())
            }
        }

        impl $t {
            /// Returns an instance backed by the per-App database if set,
            /// or the shared fallback connection otherwise.
            pub fn global(cx: &$crate::gpui::App) -> Self {
                $t($crate::AppDatabase::global(cx).clone())
            }

            #[cfg(any(test, feature = "test-support"))]
            pub async fn open_test_db(name: &'static str) -> Self {
                $t($crate::open_test_db::<$t>(name).await)
            }
        }

        $crate::inventory::submit! {
            $crate::DomainMigration {
                name: <$t as $crate::sqlez::domain::Domain>::NAME,
                migrations: <$t as $crate::sqlez::domain::Domain>::MIGRATIONS,
                dependencies: &[$(<$d as $crate::sqlez::domain::Domain>::NAME),*],
                should_allow_migration_change: <$t as $crate::sqlez::domain::Domain>::should_allow_migration_change,
            }
        }
    }
}

pub fn write_and_log<F>(cx: &App, db_write: impl FnOnce() -> F + Send + 'static)
where
    F: Future<Output = anyhow::Result<()>> + Send,
{
    cx.background_spawn(async move { db_write().await.log_err() })
        .detach()
}

#[cfg(test)]
mod tests {
    use std::thread;

    use release_channel::ReleaseChannel;
    use sqlez::domain::Domain;
    use sqlez_macros::sql;

    use crate::{
        DomainMigration, FileDbFailure, GlobalDbScope, file_db_failure, open_db, topological_sort,
    };

    fn reject_migration_change(_: usize, _: &str, _: &str) -> bool {
        false
    }

    #[test]
    fn migration_sort_rejects_missing_dependencies() {
        let migration = DomainMigration {
            name: "dependent",
            migrations: &[],
            dependencies: &["missing"],
            should_allow_migration_change: reject_migration_change,
        };

        let error = topological_sort(&[&migration])
            .err()
            .expect("missing migration dependencies should be rejected");
        assert!(error.to_string().contains("missing"));
    }

    #[test]
    fn migration_sort_rejects_dependency_cycles() {
        let first = DomainMigration {
            name: "first",
            migrations: &[],
            dependencies: &["second"],
            should_allow_migration_change: reject_migration_change,
        };
        let second = DomainMigration {
            name: "second",
            migrations: &[],
            dependencies: &["first"],
            should_allow_migration_change: reject_migration_change,
        };

        let error = topological_sort(&[&first, &second])
            .err()
            .expect("migration dependency cycles should be rejected");
        assert!(error.to_string().contains("cycle"));
    }

    #[test]
    fn migration_sort_rejects_duplicate_domains() {
        let first = DomainMigration {
            name: "duplicate",
            migrations: &[],
            dependencies: &[],
            should_allow_migration_change: reject_migration_change,
        };
        let second = DomainMigration {
            name: "duplicate",
            migrations: &[],
            dependencies: &[],
            should_allow_migration_change: reject_migration_change,
        };

        let error = topological_sort(&[&first, &second])
            .err()
            .expect("duplicate migration domains should be rejected");
        assert!(error.to_string().contains("more than once"));
    }

    // Test bad migration panics
    #[gpui::test]
    #[should_panic]
    async fn test_bad_migration_panics() {
        #[expect(
            clippy::empty_enums,
            reason = "uninhabited marker; each test needs a distinct type"
        )]
        enum BadDB {}

        impl Domain for BadDB {
            const NAME: &str = "db_tests";
            const MIGRATIONS: &[&str] = &[
                sql!(CREATE TABLE test(value);),
                // failure because test already exists
                sql!(CREATE TABLE test(value);),
            ];
        }

        let tempdir = tempfile::Builder::new()
            .prefix("DbTests")
            .tempdir()
            .unwrap();
        let _bad_db = open_db::<BadDB>(tempdir.path(), release_channel::ReleaseChannel::Dev).await;
    }

    /// Test that DB exists but corrupted (causing recreate)
    #[gpui::test]
    async fn test_db_corruption(cx: &mut gpui::TestAppContext) {
        cx.executor().allow_parking();

        #[expect(
            clippy::empty_enums,
            reason = "uninhabited marker; each test needs a distinct type"
        )]
        enum CorruptedDB {}

        impl Domain for CorruptedDB {
            const NAME: &str = "db_tests";
            const MIGRATIONS: &[&str] = &[sql!(CREATE TABLE test(value);)];
        }

        #[expect(
            clippy::empty_enums,
            reason = "uninhabited marker; each test needs a distinct type"
        )]
        enum GoodDB {}

        impl Domain for GoodDB {
            const NAME: &str = "db_tests"; //Notice same name
            const MIGRATIONS: &[&str] = &[sql!(CREATE TABLE test2(value);)];
        }

        let tempdir = tempfile::Builder::new()
            .prefix("DbTests")
            .tempdir()
            .unwrap();
        {
            let corrupt_db =
                open_db::<CorruptedDB>(tempdir.path(), release_channel::ReleaseChannel::Dev).await;
            assert!(corrupt_db.persistent());
        }

        let good_db = open_db::<GoodDB>(tempdir.path(), release_channel::ReleaseChannel::Dev).await;
        assert!(
            good_db.select_row::<usize>("SELECT * FROM test2").unwrap()()
                .unwrap()
                .is_none()
        );
    }

    #[gpui::test]
    async fn test_db_migrated_by_newer_version(cx: &mut gpui::TestAppContext) {
        cx.executor().allow_parking();

        #[expect(
            clippy::empty_enums,
            reason = "uninhabited marker; each test needs a distinct type"
        )]
        enum NewerDB {}

        impl Domain for NewerDB {
            const NAME: &str = "newer_version_tests";
            const MIGRATIONS: &[&str] = &[
                sql!(CREATE TABLE newer(value);),
                sql!(ALTER TABLE newer RENAME COLUMN value TO renamed;),
            ];
        }

        #[expect(
            clippy::empty_enums,
            reason = "uninhabited marker; each test needs a distinct type"
        )]
        enum OlderDB {}

        impl Domain for OlderDB {
            const NAME: &str = "newer_version_tests";
            const MIGRATIONS: &[&str] = &[sql!(CREATE TABLE newer(value);)];
        }

        let tempdir = tempfile::Builder::new()
            .prefix("DbTests")
            .tempdir()
            .unwrap();
        let newer_db = open_db::<NewerDB>(tempdir.path(), GlobalDbScope).await;
        assert!(newer_db.persistent());
        let older_db = open_db::<OlderDB>(tempdir.path(), GlobalDbScope).await;
        assert!(!older_db.persistent());
        assert_eq!(file_db_failure(), Some(FileDbFailure::Other));

        let newer_db = open_db::<NewerDB>(tempdir.path(), ReleaseChannel::Dev).await;
        assert!(newer_db.persistent());
        let older_db = open_db::<OlderDB>(tempdir.path(), ReleaseChannel::Dev).await;
        assert!(!older_db.persistent());
        assert_eq!(file_db_failure(), Some(FileDbFailure::NewerVersion));

        let newer_db = open_db::<NewerDB>(tempdir.path(), ReleaseChannel::Dev).await;
        assert!(newer_db.persistent());
    }

    /// Test that DB exists but corrupted (causing recreate)
    #[gpui::test(iterations = 30)]
    async fn test_simultaneous_db_corruption(cx: &mut gpui::TestAppContext) {
        cx.executor().allow_parking();

        #[expect(
            clippy::empty_enums,
            reason = "uninhabited marker; each test needs a distinct type"
        )]
        enum CorruptedDB {}

        impl Domain for CorruptedDB {
            const NAME: &str = "db_tests";

            const MIGRATIONS: &[&str] = &[sql!(CREATE TABLE test(value);)];
        }

        #[expect(
            clippy::empty_enums,
            reason = "uninhabited marker; each test needs a distinct type"
        )]
        enum GoodDB {}

        impl Domain for GoodDB {
            const NAME: &str = "db_tests"; //Notice same name
            const MIGRATIONS: &[&str] = &[sql!(CREATE TABLE test2(value);)]; // But different migration
        }

        let tempdir = tempfile::Builder::new()
            .prefix("DbTests")
            .tempdir()
            .unwrap();
        {
            // Setup the bad database
            let corrupt_db =
                open_db::<CorruptedDB>(tempdir.path(), release_channel::ReleaseChannel::Dev).await;
            assert!(corrupt_db.persistent());
        }

        // Try to connect to it a bunch of times at once
        let mut guards = vec![];
        for _ in 0..10 {
            let tmp_path = tempdir.path().to_path_buf();
            let guard = thread::spawn(move || {
                let good_db = gpui::block_on(open_db::<GoodDB>(
                    tmp_path.as_path(),
                    release_channel::ReleaseChannel::Dev,
                ));
                assert!(
                    good_db.select_row::<usize>("SELECT * FROM test2").unwrap()()
                        .unwrap()
                        .is_none()
                );
            });

            guards.push(guard);
        }

        for guard in guards.into_iter() {
            assert!(guard.join().is_ok());
        }
    }
}
