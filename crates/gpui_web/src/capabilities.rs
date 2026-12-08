//! What the web backend supports.
//!
//! The declarations sit beside [`crate::window`] rather than inside it so the
//! capability matrix and the control matrix can be compared in one place, and
//! so the window implementation stays about windows.

/// The window controls the browser lets a page draw.
pub(crate) fn web_window_controls() -> gpui::WindowControls {
    gpui::WindowControls {
        attention: false,
        move_window: false,
        resize_window: false,
        fullscreen: true,
        maximize: false,
        minimize: false,
        window_menu: false,
    }
}

/// The platform services the web backend implements.
pub(crate) fn web_capabilities() -> gpui::PlatformCapabilities {
    let mut capabilities = gpui::PlatformCapabilities::default();
    capabilities.text_input = false;
    capabilities.ime_candidate_position = false;
    capabilities.accessibility = false;
    capabilities.accessibility_settings = true;
    capabilities.headless_renderer = false;
    capabilities.frame_callbacks = true;
    capabilities.system_bell = false;
    capabilities.native_prompt = false;
    capabilities.clipboard = gpui::ClipboardCapabilities::WRITE_ONLY;
    capabilities.window_services = gpui::WindowServiceCapabilities::default();
    capabilities
}
