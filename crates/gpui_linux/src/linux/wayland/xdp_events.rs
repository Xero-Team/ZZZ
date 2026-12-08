//! What the desktop portal tells the Wayland client.
//!
//! Filed out of `client.rs` so that file stays about the connection and its
//! event loop; the portal's vocabulary is small and self-contained.

use std::cell::RefCell;
use std::rc::Weak;

use gpui::{AccessibilitySettings, WindowButtonLayout};
use util::ResultExt as _;

use super::client::WaylandClientState;
use crate::linux::xdg_desktop_portal::Event as XDPEvent;

/// Applies one portal event to the client `state` points at, if it is alive.
pub(crate) fn apply(event: XDPEvent, state: &Weak<RefCell<WaylandClientState>>) {
    match event {
        XDPEvent::WindowAppearance(appearance) => {
            if let Some(client) = state.upgrade() {
                let mut client = client.borrow_mut();

                client.common.appearance = appearance;

                for window in client.windows.values_mut() {
                    window.set_appearance(appearance);
                }
            }
        }
        XDPEvent::ReducedMotion(reduce_motion) => {
            apply_settings(state, AccessibilitySettings { reduce_motion });
        }
        XDPEvent::ButtonLayout(layout_str) => {
            if let Some(client) = state.upgrade() {
                let layout = WindowButtonLayout::parse(&layout_str)
                    .log_err()
                    .unwrap_or_else(WindowButtonLayout::linux_default);
                let mut client = client.borrow_mut();
                client.common.button_layout = layout;

                for window in client.windows.values_mut() {
                    window.set_button_layout();
                }
            }
        }
        XDPEvent::CursorTheme(theme) => {
            if let Some(client) = state.upgrade() {
                let mut client = client.borrow_mut();
                client.cursor.set_theme(theme);
            }
        }
        XDPEvent::CursorSize(size) => {
            if let Some(client) = state.upgrade() {
                let mut client = client.borrow_mut();
                client.cursor.set_size(size);
            }
        }
    }
}

/// Records `settings` and tells the app to re-read them.
///
/// This cannot go through `LinuxClient::set_accessibility_settings` like the
/// X11 client does: the only handle available here is the weak state pointer,
/// and wrapping it in a `WaylandClient` would run that type's `Drop` and clear
/// the windows. The callback is taken out of the borrow before it runs, because
/// it reads the new value back through this same state.
fn apply_settings(state: &Weak<RefCell<WaylandClientState>>, settings: AccessibilitySettings) {
    let Some(client) = state.upgrade() else {
        return;
    };
    let callback = {
        let mut client = client.borrow_mut();
        client.common.accessibility_settings = settings;
        client
            .common
            .callbacks
            .accessibility_settings_changed
            .take()
    };
    if let Some(mut callback) = callback {
        callback();
        client
            .borrow_mut()
            .common
            .callbacks
            .accessibility_settings_changed = Some(callback);
    }
}
