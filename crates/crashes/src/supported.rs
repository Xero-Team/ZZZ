//! Local crash reporting.
//!
//! ZZZ does not upload crashes. When enabled, a sidecar process inspects the
//! editor's memory after a panic and writes a minidump plus a metadata file to
//! the logs directory. Nothing here contacts the network; enabling the sidecar
//! is opt-in through `ZZZ_GENERATE_MINIDUMPS` (see the privacy boundary docs).

use crash_handler::{CrashEventResult, CrashHandler};
use futures::future::BoxFuture;
use log::info;
use minidumper::{Client, LoopAction, MinidumpBinary, Server, SocketName};
use parking_lot::Mutex;
use release_channel::{RELEASE_CHANNEL, ReleaseChannel};
use serde::{Deserialize, Serialize};
use std::mem;

#[cfg(not(target_os = "windows"))]
use async_process::Command;
use system_specs::GpuSpecs;

#[cfg(target_os = "macos")]
use std::sync::atomic::AtomicU32;
use std::{
    env,
    fs::{self, File},
    io,
    panic::{self, PanicHookInfo},
    path::{Path, PathBuf},
    process,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

// Set once the crash handler has initialized and the client has connected to it.
static CRASH_HANDLER: OnceLock<Arc<Client>> = OnceLock::new();
// Set when the first minidump request is made to avoid generating duplicate crash reports.
pub static REQUESTED_MINIDUMP: AtomicBool = AtomicBool::new(false);
const CRASH_HANDLER_PING_TIMEOUT: Duration = Duration::from_mins(1);
const CRASH_HANDLER_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

static PENDING_CRASH_SERVER_MESSAGES: Mutex<Vec<CrashServerMessage>> = Mutex::new(Vec::new());

#[cfg(target_os = "macos")]
static PANIC_THREAD_ID: AtomicU32 = AtomicU32::new(0);

fn should_install_crash_handler() -> bool {
    if let Ok(value) = env::var("ZZZ_GENERATE_MINIDUMPS") {
        return value == "true" || value == "1";
    }

    // Local development builds do not install the sidecar unless asked to.
    *RELEASE_CHANNEL != ReleaseChannel::Dev
}

/// Install crash signal handlers and spawn the crash-handler subprocess.
///
/// The synchronous portion (signal handlers, panic hook) runs inline.
/// The async keepalive task is passed to `spawn` so the caller decides
/// which executor to schedule it on.
pub fn init<F: Future<Output = ()> + Send + Sync + 'static>(
    crash_init: InitCrashHandler,
    spawn: impl FnOnce(BoxFuture<'static, ()>),
    wait_timer: impl (Fn(Duration) -> F) + Send + Sync + 'static,
) {
    if !should_install_crash_handler() {
        let old_hook = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            unsafe { env::set_var("RUST_BACKTRACE", "1") };
            old_hook(info);
            // Prevent the macOS crash dialog from popping up.
            if cfg!(target_os = "macos") {
                std::process::exit(1);
            }
        }));
        return;
    }

    panic::set_hook(Box::new(panic_hook));

    let handler = match CrashHandler::attach(unsafe {
        crash_handler::make_crash_event(move |crash_context: &crash_handler::CrashContext| {
            let Some(client) = CRASH_HANDLER.get() else {
                return CrashEventResult::Handled(false);
            };

            // Only request a minidump once.
            let res = if REQUESTED_MINIDUMP
                .try_update(Ordering::Acquire, Ordering::Relaxed, |requested| {
                    (!requested).then_some(true)
                })
                .is_ok()
            {
                #[cfg(target_os = "macos")]
                suspend_all_other_threads();

                // On macOS this "ping" is needed to ensure that all our
                // `client.send_message` calls have been processed before we
                // trigger the minidump request.
                //
                // The error is deliberately dropped: this runs inside a crash
                // signal handler, where taking the logger's lock could deadlock.
                // A failed ping surfaces through `request_dump` below anyway.
                client.ping().ok();
                client.request_dump(crash_context).is_ok()
            } else {
                true
            };
            CrashEventResult::Handled(res)
        })
    }) {
        Ok(handler) => handler,
        Err(error) => {
            log::error!("failed to attach crash signal handler: {error}");
            return;
        }
    };

    info!("crash signal handlers installed");

    spawn(Box::pin(connect_and_keepalive(
        crash_init, handler, wait_timer,
    )));
}

/// Spawn the crash-handler subprocess, connect the IPC client, and run the
/// keepalive ping loop. Called on a background executor by [`init`].
async fn connect_and_keepalive<F: Future<Output = ()> + Send + Sync + 'static>(
    crash_init: InitCrashHandler,
    handler: CrashHandler,
    wait_timer: impl (Fn(Duration) -> F) + Send + Sync + 'static,
) {
    // Leak the handler so that its `Drop` (which detaches the signal handlers)
    // never runs while the process is alive. Only Linux reads it back.
    #[cfg_attr(
        not(target_os = "linux"),
        allow(
            unused_variables,
            reason = "only the Linux crash handler reads this binding"
        )
    )]
    let handler = std::mem::ManuallyDrop::new(handler);
    let exe = match env::current_exe() {
        Ok(exe) => exe,
        Err(error) => {
            log::error!("unable to locate the crash handler executable: {error}");
            return;
        }
    };
    let zzz_pid = process::id();
    let socket_name = paths::temp_dir().join(format!("zzz-crash-handler-{zzz_pid}"));
    // The child handle stays alive for the process lifetime; only Linux reads
    // its pid back, to point the tracer at it.
    #[cfg(not(target_os = "windows"))]
    #[cfg_attr(
        not(target_os = "linux"),
        allow(
            unused_variables,
            reason = "only the Linux crash handler reads this binding"
        )
    )]
    let crash_handler = match Command::new(exe)
        .arg("--crash-handler")
        .arg(&socket_name)
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            log::error!("unable to spawn the crash handler process: {error}");
            return;
        }
    };

    #[cfg(target_os = "windows")]
    if let Err(error) = spawn_crash_handler_windows(&exe, &socket_name) {
        log::error!("unable to spawn the crash handler process: {error}");
        return;
    }

    info!("spawning crash handler process");
    send_crash_server_message(CrashServerMessage::Init(crash_init));

    let mut elapsed = Duration::ZERO;
    let retry_frequency = Duration::from_millis(100);
    let mut maybe_client = None;
    while elapsed <= CRASH_HANDLER_CONNECT_TIMEOUT {
        if let Ok(client) = Client::with_name(SocketName::Path(&socket_name)) {
            maybe_client = Some(client);
            info!("connected to crash handler process after {elapsed:?}");
            break;
        }
        elapsed += retry_frequency;
        wait_timer(retry_frequency).await;
    }
    let Some(client) = maybe_client else {
        log::error!("crash handler process never accepted a connection");
        return;
    };
    let client = Arc::new(client);

    #[cfg(target_os = "linux")]
    handler.set_ptracer(Some(crash_handler.id()));

    // Publishing the client to the OnceLock makes it visible to the signal
    // handler callback installed earlier.
    if CRASH_HANDLER.set(client.clone()).is_err() {
        log::error!("crash handler client was already registered, keeping the first one");
    }
    let messages: Vec<_> = mem::take(PENDING_CRASH_SERVER_MESSAGES.lock().as_mut());
    for message in messages {
        send_crash_server_message(message);
    }
    info!("crash handler registered");

    loop {
        if let Err(err) = client.ping() {
            log::warn!("failed to ping the crash handler process: {err:?}");
        }
        wait_timer(Duration::from_secs(10)).await;
    }
}

#[cfg(target_os = "macos")]
fn suspend_all_other_threads() {
    let task = unsafe { mach2::traps::current_task() };
    let mut threads: mach2::mach_types::thread_act_array_t = std::ptr::null_mut();
    let mut count = 0;
    unsafe {
        mach2::task::task_threads(task, &raw mut threads, &raw mut count);
    }
    let current = unsafe { mach2::mach_init::mach_thread_self() };
    let panic_thread = PANIC_THREAD_ID.load(Ordering::SeqCst);
    for i in 0..count {
        let thread_ptr = unsafe { threads.add(i as usize) };
        let t = unsafe { *thread_ptr };
        if t != current && t != panic_thread {
            // `thread_suspend2`, the replacement the deprecation points at, is
            // absent from the macOS 15 and earlier SDKs, so it cannot be used
            // under this build's 10.15.7 deployment floor.
            #[expect(
                deprecated,
                reason = "`thread_suspend2` needs an SDK newer than the 10.15.7 deployment floor"
            )]
            unsafe {
                mach2::thread_act::thread_suspend(t)
            };
        }
    }
}

pub struct CrashServer {
    initialization_params: Mutex<Option<InitCrashHandler>>,
    panic_info: Mutex<Option<CrashPanic>>,
    active_gpu: Mutex<Option<system_specs::GpuSpecs>>,
    has_connection: Arc<AtomicBool>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct CrashInfo {
    pub init: InitCrashHandler,
    pub panic: Option<CrashPanic>,
    pub minidump_error: Option<String>,
    pub gpus: Vec<system_specs::GpuInfo>,
    pub active_gpu: Option<system_specs::GpuSpecs>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct InitCrashHandler {
    pub session_id: String,
    pub zzz_version: String,
    pub binary: String,
    pub release_channel: String,
    pub commit_sha: String,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct CrashPanic {
    pub message: String,
    pub span: String,
}

fn send_crash_server_message(message: CrashServerMessage) {
    let Some(crash_server) = CRASH_HANDLER.get() else {
        PENDING_CRASH_SERVER_MESSAGES.lock().push(message);
        return;
    };
    let data = match serde_json::to_vec(&message) {
        Ok(data) => data,
        Err(err) => {
            log::warn!("Failed to serialize crash server message: {:?}", err);
            return;
        }
    };

    if let Err(err) = crash_server.send_message(0, data) {
        log::warn!("Failed to send data to crash server {:?}", err);
    }
}

pub fn set_gpu_info(specs: GpuSpecs) {
    send_crash_server_message(CrashServerMessage::GPUInfo(specs));
}

#[derive(Serialize, Deserialize, Debug)]
enum CrashServerMessage {
    Init(InitCrashHandler),
    Panic(CrashPanic),
    GPUInfo(GpuSpecs),
}

impl minidumper::ServerHandler for CrashServer {
    fn create_minidump_file(&self) -> Result<(File, PathBuf), io::Error> {
        let session_id = self
            .initialization_params
            .lock()
            .as_ref()
            .map(|init| init.session_id.clone())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "missing crash handler initialization data",
                )
            })?;
        let dump_path = paths::logs_dir().join(session_id).with_extension("dmp");
        let file = File::create(&dump_path)?;
        Ok((file, dump_path))
    }

    fn on_minidump_created(&self, result: Result<MinidumpBinary, minidumper::Error>) -> LoopAction {
        let minidump_error = match result {
            Ok(MinidumpBinary { mut file, path, .. }) => {
                use io::Write;
                if let Err(err) = file.flush() {
                    log::warn!("Failed to flush minidump file: {err:?}");
                }
                // TODO: clean this up once https://github.com/EmbarkStudios/crash-handling/issues/101 is addressed
                drop(file);
                let compress = || -> io::Result<()> {
                    let original_file = File::open(&path)?;
                    let compressed_path = path.with_extension("zstd");
                    let compressed_file = File::create(&compressed_path)?;
                    zstd::stream::copy_encode(original_file, compressed_file, 0)?;
                    fs::rename(&compressed_path, path)
                };
                if let Err(err) = compress() {
                    log::warn!("Failed to compress minidump: {err:?}");
                }
                None
            }
            Err(e) => Some(format!("{e:?}")),
        };

        #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
        let gpus = vec![];

        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let gpus = match system_specs::read_gpu_info_from_sys_class_drm() {
            Ok(gpus) => gpus,
            Err(err) => {
                log::warn!("Failed to collect GPU information for crash report: {err}");
                vec![]
            }
        };

        let Some(init) = self.initialization_params.lock().clone() else {
            log::error!("crash handler received a minidump without initialization data");
            return LoopAction::Exit;
        };

        let crash_info = CrashInfo {
            init,
            panic: self.panic_info.lock().clone(),
            minidump_error,
            active_gpu: self.active_gpu.lock().clone(),
            gpus,
        };

        let crash_data_path = paths::logs_dir()
            .join(&crash_info.init.session_id)
            .with_extension("json");

        match serde_json::to_vec(&crash_info) {
            Ok(bytes) => {
                if let Err(err) = fs::write(crash_data_path, bytes) {
                    log::warn!("Failed to write crash report metadata: {err:?}");
                }
            }
            Err(err) => log::error!("Failed to serialize crash report: {err:?}"),
        }

        LoopAction::Exit
    }

    fn on_message(&self, _: u32, buffer: Vec<u8>) {
        let message: CrashServerMessage = match serde_json::from_slice(&buffer) {
            Ok(message) => message,
            Err(err) => {
                log::warn!("Ignoring invalid crash server message: {err:?}");
                return;
            }
        };
        match message {
            CrashServerMessage::Init(init_data) => {
                self.initialization_params.lock().replace(init_data);
            }
            CrashServerMessage::Panic(crash_panic) => {
                self.panic_info.lock().replace(crash_panic);
            }
            CrashServerMessage::GPUInfo(gpu_specs) => {
                self.active_gpu.lock().replace(gpu_specs);
            }
        }
    }

    fn on_client_disconnected(&self, _clients: usize) -> LoopAction {
        LoopAction::Exit
    }

    fn on_client_connected(&self, _clients: usize) -> LoopAction {
        self.has_connection.store(true, Ordering::SeqCst);
        LoopAction::Continue
    }
}

/// Rust's string-slicing panics embed the user's string content in the message,
/// e.g. "byte index 4 is out of bounds of `a`". Strip that suffix so we
/// don't persist arbitrary user text in crash reports.
fn strip_user_string_from_panic(message: &str) -> String {
    const STRING_PANIC_PREFIXES: &[&str] = &[
        // Older rustc (pre-1.95):
        "byte index ",
        "begin <= end (",
        // Newer rustc (1.95+):
        // https://github.com/rust-lang/rust/pull/145024
        "start byte index ",
        "end byte index ",
        "begin > end (",
    ];

    if (message.ends_with('`') || message.ends_with("`[...]"))
        && STRING_PANIC_PREFIXES
            .iter()
            .any(|prefix| message.starts_with(prefix))
        && let Some(open) = message.find('`')
    {
        return format!("{} `<redacted>`", message[..open].trim_end());
    }
    message.to_owned()
}

pub fn panic_hook(info: &PanicHookInfo) {
    let message = strip_user_string_from_panic(info.payload_as_str().unwrap_or("Box<Any>"));

    let span = info
        .location()
        .map_or_default(|loc| format!("{}:{}", loc.file(), loc.line()));

    let current_thread = std::thread::current();
    let thread_name = current_thread.name().unwrap_or("<unnamed>");

    // Wait 500ms for the crash handler process to start up. If it's still not
    // there, just write panic info and no minidump.
    let retry_frequency = Duration::from_millis(100);
    for _ in 0..5 {
        if CRASH_HANDLER.get().is_some() {
            break;
        }
        thread::sleep(retry_frequency);
    }
    let location = info
        .location()
        .map_or_else(|| "<unknown>".to_owned(), |location| location.to_string());
    log::error!("thread '{thread_name}' panicked at {location}:\n{message}...");

    send_crash_server_message(CrashServerMessage::Panic(CrashPanic { message, span }));
    log::error!("triggering a crash to generate a minidump...");

    #[cfg(target_os = "macos")]
    PANIC_THREAD_ID.store(
        unsafe { mach2::mach_init::mach_thread_self() },
        Ordering::SeqCst,
    );

    cfg_select! {
        target_os = "windows" => {
            // https://learn.microsoft.com/en-us/windows/win32/debug/system-error-codes--0-499-
            CrashHandler.simulate_exception(Some(234)); // (MORE_DATA_AVAILABLE)
        }
        _ => {
            std::process::abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::strip_user_string_from_panic;

    #[test]
    fn redacts_the_user_string_of_a_slice_panic() {
        assert_eq!(
            strip_user_string_from_panic("byte index 4 is out of bounds of `secret`"),
            "byte index 4 is out of bounds of `<redacted>`"
        );
        assert_eq!(
            strip_user_string_from_panic("begin <= end (4 <= 2) when slicing `secret`"),
            "begin <= end (4 <= 2) when slicing `<redacted>`"
        );
    }

    #[test]
    fn keeps_messages_that_do_not_embed_a_user_string() {
        let message = "called `Option::unwrap()` on a `None` value";
        assert_eq!(strip_user_string_from_panic(message), message);

        let message = "byte index 4 is out of bounds";
        assert_eq!(strip_user_string_from_panic(message), message);
    }
}

#[cfg(target_os = "windows")]
fn spawn_crash_handler_windows(exe: &Path, socket_name: &Path) -> windows::core::Result<()> {
    use std::ffi::OsStr;
    use std::iter::once;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::System::Threading::{
        CreateProcessW, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTF_FORCEOFFFEEDBACK,
        STARTUPINFOW,
    };
    use windows::core::PWSTR;

    let mut command_line: Vec<u16> = OsStr::new(&format!(
        "\"{}\" --crash-handler \"{}\"",
        exe.display(),
        socket_name.display()
    ))
    .encode_wide()
    .chain(once(0))
    .collect();

    let mut startup_info = STARTUPINFOW::default();
    startup_info.cb = std::mem::size_of::<STARTUPINFOW>() as u32;

    // By default, Windows enables a "busy" cursor when a GUI application is launched.
    // This cursor is disabled once the application starts processing window messages.
    // Since the crash handler process doesn't process messages, this "busy" cursor stays enabled for a long time.
    // Disable the cursor feedback to prevent this from happening.
    startup_info.dwFlags = STARTF_FORCEOFFFEEDBACK;

    let mut process_info = PROCESS_INFORMATION::default();

    unsafe {
        CreateProcessW(
            None,
            Some(PWSTR(command_line.as_mut_ptr())),
            None,
            None,
            false,
            PROCESS_CREATION_FLAGS(0),
            None,
            None,
            &startup_info,
            &mut process_info,
        )?;

        if let Err(error) = windows::Win32::Foundation::CloseHandle(process_info.hProcess) {
            log::warn!("failed to close the crash handler process handle: {error}");
        }
        if let Err(error) = windows::Win32::Foundation::CloseHandle(process_info.hThread) {
            log::warn!("failed to close the crash handler thread handle: {error}");
        }
    }

    Ok(())
}

pub fn crash_server(socket: &Path) {
    let Ok(mut server) = Server::with_name(SocketName::Path(socket)) else {
        log::info!("Couldn't create socket, there may already be a running crash server");
        return;
    };

    let shutdown = Arc::new(AtomicBool::new(false));
    let has_connection = Arc::new(AtomicBool::new(false));

    let timeout_thread = thread::Builder::new()
        .name("CrashServerTimeout".to_owned())
        .spawn({
            let shutdown = shutdown.clone();
            let has_connection = has_connection.clone();
            move || {
                std::thread::sleep(CRASH_HANDLER_CONNECT_TIMEOUT);
                if !has_connection.load(Ordering::SeqCst) {
                    shutdown.store(true, Ordering::SeqCst);
                }
            }
        });
    if let Err(err) = timeout_thread {
        log::error!("Failed to spawn crash server timeout thread: {err:?}");
    }

    if let Err(err) = server.run(
        Box::new(CrashServer {
            initialization_params: Mutex::default(),
            panic_info: Mutex::default(),
            has_connection,
            active_gpu: Mutex::default(),
        }),
        &shutdown,
        Some(CRASH_HANDLER_PING_TIMEOUT),
    ) {
        log::error!("Crash server failed: {err:?}");
    }
}
