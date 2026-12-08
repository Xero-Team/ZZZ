//! What the macOS backend supports.
//!
//! The declarations sit beside [`crate::window`] so the capability matrix and
//! the control matrix can be compared in one place, and so the window
//! implementation stays about windows.

/// The platform services the macOS backend implements.
pub(crate) fn macos_capabilities() -> gpui::PlatformCapabilities {
    let mut capabilities = gpui::PlatformCapabilities::default();
    capabilities.text_input = true;
    capabilities.ime_candidate_position = true;
    capabilities.accessibility = cfg!(feature = "accessibility");
    capabilities.accessibility_settings = true;
    capabilities.headless_renderer = cfg!(any(test, feature = "test-support"));
    capabilities.frame_callbacks = true;
    capabilities.system_bell = true;
    capabilities.native_prompt = true;
    capabilities.clipboard = gpui::ClipboardCapabilities::READ_WRITE;
    capabilities.window_services = gpui::WindowServiceCapabilities {
        document_metadata: true,
        character_palette: true,
        simple_fullscreen: true,
        system_tabs: true,
        titlebar_actions: true,
        ..Default::default()
    };
    capabilities
}

/// The window controls macOS draws in the titlebar.
pub(crate) fn macos_window_controls() -> gpui::WindowControls {
    gpui::WindowControls {
        resize_window: false,
        ..gpui::WindowControls::default()
    }
}
