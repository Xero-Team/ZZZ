//! Simple fullscreen: hiding the menu bar and Dock through the application's
//! presentation options and swapping the window to a borderless screen frame.

use super::*;

const NS_APPLICATION_PRESENTATION_AUTO_HIDE_DOCK: NSUInteger = 1 << 0;
const NS_APPLICATION_PRESENTATION_AUTO_HIDE_MENU_BAR: NSUInteger = 1 << 2;

pub(super) struct SimpleFullscreenState {
    pub(super) frame: NSRect,
    pub(super) bounds: Bounds<Pixels>,
    pub(super) style_mask: NSWindowStyleMask,
}

pub(super) enum SimpleFullscreenPlan {
    Enter { screen_frame: NSRect },
    Exit(SimpleFullscreenState),
}

struct SimpleFullscreenAppState {
    window_count: usize,
    saved_presentation_options: NSUInteger,
}

static SIMPLE_FULLSCREEN_APP_STATE: Mutex<Option<SimpleFullscreenAppState>> = Mutex::new(None);

pub(super) fn push_simple_fullscreen_presentation_options(_: MainThreadMarker) {
    let mut app_state = SIMPLE_FULLSCREEN_APP_STATE.lock();
    if let Some(app_state) = app_state.as_mut() {
        app_state.window_count += 1
    } else {
        // SAFETY: the marker proves this runs on the main thread, where AppKit allows
        // reading and setting the application's presentation options.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let saved_presentation_options: NSUInteger = msg_send![app, presentationOptions];
            let _: () = msg_send![
                app,
                setPresentationOptions: NS_APPLICATION_PRESENTATION_AUTO_HIDE_DOCK
                    | NS_APPLICATION_PRESENTATION_AUTO_HIDE_MENU_BAR
            ];
            *app_state = Some(SimpleFullscreenAppState {
                window_count: 1,
                saved_presentation_options,
            });
        }
    }
}

pub(super) fn pop_simple_fullscreen_presentation_options(_: MainThreadMarker) {
    let mut app_state = SIMPLE_FULLSCREEN_APP_STATE.lock();
    if let Some(state) = app_state.as_mut() {
        state.window_count = state.window_count.saturating_sub(1);
        if state.window_count == 0 {
            // SAFETY: the marker proves this runs on the main thread, where AppKit allows
            // setting the application's presentation options.
            unsafe {
                let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
                let _: () = msg_send![
                    app,
                    setPresentationOptions: state.saved_presentation_options
                ];
            }
            *app_state = None;
        }
    }
}

/// Applies a simple fullscreen transition to `native_window`.
///
/// # Safety
///
/// `native_window` must be a live `NSWindow` and `native_view` its content
/// view, both owned by the caller for the duration of the call.
pub(super) unsafe fn apply_simple_fullscreen_plan(
    native_window: *mut AnyObject,
    native_view: *mut AnyObject,
    plan: SimpleFullscreenPlan,
    main_thread: MainThreadMarker,
) {
    // SAFETY: the caller guarantees both objects are live; the marker proves this
    // runs on the main thread, where AppKit allows these calls.
    unsafe {
        match plan {
            SimpleFullscreenPlan::Exit(saved) => {
                pop_simple_fullscreen_presentation_options(main_thread);
                let _: () = msg_send![native_window, setStyleMask: saved.style_mask];
                let _: () = msg_send![native_window, setFrame: saved.frame display: Bool::YES];
            }
            SimpleFullscreenPlan::Enter { screen_frame } => {
                push_simple_fullscreen_presentation_options(main_thread);
                let _: () = msg_send![native_window, setStyleMask: NSWindowStyleMask::Borderless];
                let _: () = msg_send![native_window, setFrame: screen_frame display: Bool::YES];
            }
        }

        let _: () = msg_send![native_window, makeKeyAndOrderFront: ptr::null_mut::<AnyObject>()];
        let _: () = msg_send![native_window, makeFirstResponder: native_view];
    }
}
