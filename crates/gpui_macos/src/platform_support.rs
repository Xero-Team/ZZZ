//! Helpers the macOS platform impl uses that do not need its state.
//!
//! They are filed here rather than inside [`crate::platform`] so the long
//! `impl Platform for MacPlatform` block and its Objective-C entry points stay
//! about the platform itself.

use anyhow::Result;
use futures::channel::oneshot;
use gpui::WindowAppearance;
use objc2::{class, msg_send, runtime::AnyObject};
use objc2_app_kit::{NSAppearanceNameVibrantDark, NSAppearanceNameVibrantLight};
use objc2_foundation::NSUInteger;
use std::{path::PathBuf, ptr, slice};

use crate::platform::APP_CLASS;

#[allow(
    non_upper_case_globals,
    reason = "mirrors the Objective-C constant name"
)]
const NSUTF8StringEncoding: NSUInteger = 4;

pub(crate) fn apply_window_appearance(appearance: Option<WindowAppearance>) {
    unsafe {
        let app: *mut AnyObject = msg_send![APP_CLASS, sharedApplication];
        let ns_appearance: *mut AnyObject = match appearance {
            None => ptr::null_mut(),
            Some(WindowAppearance::Light) => msg_send![
                class!(NSAppearance),
                appearanceNamed: crate::window_appearance::NSAppearanceNameAqua
            ],
            Some(WindowAppearance::Dark) => msg_send![
                class!(NSAppearance),
                appearanceNamed: crate::window_appearance::NSAppearanceNameDarkAqua
            ],
            Some(WindowAppearance::VibrantLight) => msg_send![
                class!(NSAppearance),
                appearanceNamed: NSAppearanceNameVibrantLight
            ],
            Some(WindowAppearance::VibrantDark) => msg_send![
                class!(NSAppearance),
                appearanceNamed: NSAppearanceNameVibrantDark
            ],
        };
        let _: () = msg_send![app, setAppearance: ns_appearance];
    }
}

/// Returns a prompt channel that reports `error` instead of panicking when the
/// prompt cannot be shown.
pub(crate) fn failed_prompt<T>(error: anyhow::Error) -> oneshot::Receiver<Result<T>> {
    let (done_tx, done_rx) = oneshot::channel();
    if done_tx.send(Err(error)).is_err() {
        log::error!("path prompt failed to show and the caller had already gone away");
    }
    done_rx
}

pub(crate) unsafe fn path_from_objc(path: *mut AnyObject) -> PathBuf {
    if path.is_null() {
        return PathBuf::new();
    }
    let len: usize = unsafe { msg_send![path, lengthOfBytesUsingEncoding: NSUTF8StringEncoding] };
    let bytes: *const u8 = unsafe { msg_send![path, UTF8String] };
    if bytes.is_null() {
        return PathBuf::new();
    }
    // Paths on macOS are not guaranteed to be valid UTF-8, so lossily convert
    // rather than panicking on a name the filesystem allowed but Rust does not.
    let bytes = unsafe { slice::from_raw_parts(bytes, len) };
    PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
}
