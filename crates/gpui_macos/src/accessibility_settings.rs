//! Reads macOS's "Reduce motion" accessibility preference.
//!
//! `NSWorkspace` exposes the value as a read-only property and announces changes
//! with `NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification` on the
//! workspace's own notification center, which is why the observer below
//! registers there rather than on the default center.

use gpui::AccessibilitySettings;
use objc2::{
    class, msg_send,
    runtime::{AnyObject, Bool},
    sel,
};

/// Reads the accessibility display options the system currently reports.
pub(crate) fn current_settings() -> AccessibilitySettings {
    // SAFETY: `NSWorkspace` is a process-wide singleton that exists once AppKit
    // is initialized, and the getter returns a scalar by value.
    let reduce_motion = unsafe {
        let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let reduced: Bool = msg_send![workspace, accessibilityDisplayShouldReduceMotion];
        reduced.as_bool()
    };

    AccessibilitySettings { reduce_motion }
}

/// Registers `observer` to be told when the accessibility display options change.
///
/// The observer must implement `onAccessibilityDisplayOptionsChange:`, which
/// [`MacPlatform`](crate::MacPlatform)'s delegate installs.
pub(crate) fn observe_changes(observer: &AnyObject) {
    // SAFETY: the workspace and its notification center live for the rest of the
    // process, and the selector is installed on the delegate class before this
    // runs.
    unsafe {
        let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let center: *mut AnyObject = msg_send![workspace, notificationCenter];
        let name = crate::ns_string("NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification");
        let _: () = msg_send![
            center,
            addObserver: observer
            selector: sel!(onAccessibilityDisplayOptionsChange:)
            name: name
            object: workspace
        ];
    }
}
