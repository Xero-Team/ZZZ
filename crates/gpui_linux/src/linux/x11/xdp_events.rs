//! What the desktop portal tells the X11 client.
//!
//! Filed out of `client.rs` so that file stays about the X connection and its
//! event loop; the portal's vocabulary is small and self-contained.

use gpui::{AccessibilitySettings, WindowButtonLayout};
use util::ResultExt as _;

use super::X11Client;
use crate::linux::LinuxClient as _;
use crate::linux::xdg_desktop_portal::Event as XDPEvent;

/// Applies one portal event to `client`.
pub(crate) fn apply(event: XDPEvent, client: &mut X11Client) {
    match event {
        XDPEvent::WindowAppearance(appearance) => {
            client.with_common(|common| common.appearance = appearance);
            for window in client.0.borrow_mut().windows.values_mut() {
                window.window.set_appearance(appearance);
            }
        }
        XDPEvent::ReducedMotion(reduce_motion) => {
            client.set_accessibility_settings(AccessibilitySettings { reduce_motion });
        }
        XDPEvent::ButtonLayout(layout_str) => {
            let layout = WindowButtonLayout::parse(&layout_str)
                .log_err()
                .unwrap_or_else(WindowButtonLayout::linux_default);
            client.with_common(|common| common.button_layout = layout);
            for window in client.0.borrow_mut().windows.values_mut() {
                window.window.set_button_layout();
            }
        }
        XDPEvent::CursorTheme(_) | XDPEvent::CursorSize(_) => {
            // noop, X11 manages this for us.
        }
    }
}
