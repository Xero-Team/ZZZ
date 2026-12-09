//! The `CADisplayLink` a window's view ticks from.
//!
//! The link is created once when the window opens and only paused or resumed
//! afterwards, except when the window turns visible again: a display that slept
//! or reconnected can leave AppKit's link bound to a display object macOS
//! discarded, so the occlusion handler rebuilds it before starting it.

use std::ptr::NonNull;

use objc2::msg_send;
use objc2_app_kit::{NSView, NSWindowOcclusionState};

use super::MacWindowState;
use crate::DisplayLinkFrames;

impl MacWindowState {
    /// The view's `CADisplayLink` is created when the window opens and is only
    /// paused or resumed afterwards, except when the window turns visible again:
    /// a display that slept or reconnected can leave AppKit's link bound to a
    /// discarded display object, so `window_did_change_occlusion_state` rebuilds
    /// it before calling this.
    pub(super) fn start_display_link(&mut self) {
        // SAFETY: `native_window` outlives the view, and `occlusionState` returns a bitfield.
        let occlusion_state: NSWindowOcclusionState =
            unsafe { msg_send![self.native_window, occlusionState] };
        if !occlusion_state.contains(NSWindowOcclusionState::Visible) {
            self.stop_display_link();
            return;
        }
        match &self.frame_source {
            Some(frames) => frames.resume(),
            // Before macOS 14 the window draws on demand instead of following
            // the display.
            None => log::info!("CADisplayLink is unavailable; frames are drawn on demand"),
        }
    }

    pub(super) fn stop_display_link(&mut self) {
        if let Some(frames) = &self.frame_source {
            frames.stop();
        }
    }
}

/// Replaces the view's `CADisplayLink` when its window becomes visible.
///
/// Works around a macOS bug: when a display wakes or reconnects and keeps its
/// `CGDirectDisplayID`, AppKit's view display link can stay bound to the display
/// object macOS discarded, so it reports itself unpaused but never fires again.
/// AppKit only rebinds the link when the window's display ID changes, which is
/// why moving the window to another display revived it. macOS occludes windows
/// while their display sleeps or reconnects and marks them visible once it is
/// ready, so a link created then binds to the live display.
pub(super) fn rebuild_view_display_link(frames: &DisplayLinkFrames, native_view: NonNull<NSView>) {
    frames.rebuild(|target, selector| {
        // SAFETY: the window is visible, so its `GPUIView` is alive for the
        // duration of the call, and `DisplayLink` supplies a target that
        // implements `selector`.
        unsafe {
            native_view
                .as_ref()
                .displayLinkWithTarget_selector(target, selector)
        }
    });
}
