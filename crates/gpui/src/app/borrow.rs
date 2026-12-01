use std::{
    cell::{Cell, Ref, RefCell, RefMut},
    mem::DropGuard,
};

use anyhow::Result;
use derive_more::{Deref, DerefMut};

use super::{App, entity_map::Lease};
use crate::Entity;

/// Temporary(?) wrapper around [`RefCell<App>`] to help us debug any double borrows.
/// Strongly consider removing after stabilization.
#[doc(hidden)]
pub struct AppCell {
    pub(super) app: RefCell<App>,
    pub(super) borrow_origin: Cell<Option<(&'static std::panic::Location<'static>, &'static str)>>,
}

struct AppBorrowError {
    attempted: &'static std::panic::Location<'static>,
    kind: &'static str,
    origin: Option<(&'static std::panic::Location<'static>, &'static str)>,
}

impl std::fmt::Display for AppBorrowError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            attempted,
            kind,
            origin,
        } = self;
        write!(
            formatter,
            "RefCell already borrowed: attempted {kind} App borrow at {attempted}; "
        )?;
        match origin {
            Some((origin, existing_kind)) => write!(
                formatter,
                "existing {existing_kind} borrow group began at {origin}"
            ),
            None => write!(formatter, "origin unavailable"),
        }
    }
}

impl std::fmt::Debug for AppBorrowError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, formatter)
    }
}

impl std::error::Error for AppBorrowError {}

impl AppCell {
    #[doc(hidden)]
    #[track_caller]
    pub fn borrow(&self) -> AppRef<'_> {
        if option_env!("TRACK_THREAD_BORROWS").is_some() {
            let thread_id = std::thread::current().id();
            eprintln!("borrowed {thread_id:?}");
        }
        // Keep the first origin across overlapping shared borrows. The old
        // origin may remain after release; the next group replaces it.
        let starts_borrow_group = self.app.try_borrow_mut().is_ok();
        let attempted = std::panic::Location::caller();
        // GPUI runs all entity and UI work on one foreground thread, so a
        // shared `App` borrow can only fail if an entity update re-entered
        // itself. That is an unrecoverable invariant violation with no valid
        // `Ref` to return; keep the diagnostic and surface it.
        let borrow = self
            .app
            .try_borrow()
            .map_err(|_error| AppBorrowError {
                attempted,
                kind: "shared",
                origin: self.borrow_origin.get(),
            })
            .unwrap(); // reason: see the comment above — a re-entered borrow has no `Ref` to return.
        if starts_borrow_group {
            self.borrow_origin
                .set(Some((std::panic::Location::caller(), "shared")));
        }
        AppRef(borrow)
    }

    #[doc(hidden)]
    #[track_caller]
    pub fn borrow_mut(&self) -> AppRefMut<'_> {
        // reason: a conflicting mutable borrow is an unrecoverable re-entry with no error channel.
        self.try_borrow_mut().unwrap()
    }

    #[doc(hidden)]
    #[track_caller]
    pub fn try_borrow_mut(&self) -> Result<AppRefMut<'_>> {
        if option_env!("TRACK_THREAD_BORROWS").is_some() {
            let thread_id = std::thread::current().id();
            eprintln!("borrowed {thread_id:?}");
        }
        let borrow = match self.app.try_borrow_mut() {
            Ok(borrow) => borrow,
            Err(_error) => {
                return Err(AppBorrowError {
                    attempted: std::panic::Location::caller(),
                    kind: "mutable",
                    origin: self.borrow_origin.get(),
                }
                .into());
            }
        };
        self.borrow_origin
            .set(Some((std::panic::Location::caller(), "mutable")));
        Ok(AppRefMut(borrow))
    }
}

#[doc(hidden)]
#[derive(Deref, DerefMut)]
pub struct AppRef<'a>(Ref<'a, App>);

impl Drop for AppRef<'_> {
    fn drop(&mut self) {
        if option_env!("TRACK_THREAD_BORROWS").is_some() {
            let thread_id = std::thread::current().id();
            eprintln!("dropped borrow from {thread_id:?}");
        }
    }
}

#[doc(hidden)]
#[derive(Deref, DerefMut)]
pub struct AppRefMut<'a>(RefMut<'a, App>);

impl Drop for AppRefMut<'_> {
    fn drop(&mut self) {
        if option_env!("TRACK_THREAD_BORROWS").is_some() {
            let thread_id = std::thread::current().id();
            eprintln!("dropped {thread_id:?}");
        }
    }
}

/// A mutable reference to an entity owned by GPUI
pub struct GpuiBorrow<'a, T> {
    guard: DropGuard<(Lease<T>, &'a mut App), fn((Lease<T>, &'a mut App))>,
}

impl<'a, T: 'static> GpuiBorrow<'a, T> {
    pub(super) fn new(inner: Entity<T>, app: &'a mut App) -> Self {
        app.start_update();
        let lease = app.entities.lease(&inner);
        Self {
            guard: DropGuard::new((lease, app), |(lease, app)| {
                app.notify(lease.id);
                app.entities.end_lease(lease);
                app.finish_update();
            }),
        }
    }
}

impl<T: 'static> std::borrow::Borrow<T> for GpuiBorrow<'_, T> {
    fn borrow(&self) -> &T {
        &self.guard.0
    }
}

impl<T: 'static> std::borrow::BorrowMut<T> for GpuiBorrow<'_, T> {
    fn borrow_mut(&mut self) -> &mut T {
        &mut self.guard.0
    }
}

impl<T: 'static> std::ops::Deref for GpuiBorrow<'_, T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.guard.0
    }
}

impl<T: 'static> std::ops::DerefMut for GpuiBorrow<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.guard.0
    }
}
