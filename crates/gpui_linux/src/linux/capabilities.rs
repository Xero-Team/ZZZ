//! What each Linux backend supports.
//!
//! The three backends answer the same questions and are easiest to compare when
//! the answers sit beside each other, so the matrices live here rather than next
//! to each window implementation.

/// The services X11 provides.
#[cfg(feature = "x11")]
pub(crate) fn x11_capabilities() -> gpui::PlatformCapabilities {
    let mut capabilities = gpui::PlatformCapabilities::default();
    capabilities.text_input = true;
    capabilities.ime_candidate_position = true;
    capabilities.accessibility = cfg!(feature = "accessibility");
    capabilities.accessibility_settings = true;
    capabilities.headless_renderer = false;
    capabilities.frame_callbacks = true;
    capabilities.system_bell = true;
    capabilities.native_prompt = false;
    capabilities.clipboard = gpui::ClipboardCapabilities::READ_WRITE;
    capabilities.window_services = gpui::WindowServiceCapabilities {
        decorations: true,
        client_inset: true,
        app_id: true,
        ..Default::default()
    };
    capabilities
}

/// The services Wayland provides, plus whether the compositor has a bell.
#[cfg(feature = "wayland")]
pub(crate) fn wayland_capabilities(system_bell: bool) -> gpui::PlatformCapabilities {
    let mut capabilities = gpui::PlatformCapabilities::default();
    capabilities.text_input = true;
    capabilities.ime_candidate_position = true;
    capabilities.accessibility = cfg!(feature = "accessibility");
    capabilities.accessibility_settings = true;
    capabilities.headless_renderer = false;
    capabilities.frame_callbacks = true;
    capabilities.system_bell = system_bell;
    capabilities.native_prompt = false;
    capabilities.clipboard = gpui::ClipboardCapabilities::READ_WRITE;
    capabilities.window_services = gpui::WindowServiceCapabilities {
        decorations: true,
        input_region: true,
        client_inset: true,
        app_id: true,
        ..Default::default()
    };
    capabilities
}

/// The services the headless backend provides.
///
/// It reaches no desktop, so it cannot report an accessibility preference
/// either; `accessibility_settings` stays at its default.
pub(crate) fn headless_capabilities() -> gpui::PlatformCapabilities {
    let mut capabilities = gpui::PlatformCapabilities::default();
    capabilities.text_input = false;
    capabilities.ime_candidate_position = false;
    capabilities.accessibility = false;
    capabilities.headless_renderer = false;
    capabilities.frame_callbacks = false;
    capabilities.system_bell = false;
    capabilities.native_prompt = false;
    capabilities.clipboard = gpui::ClipboardCapabilities::NONE;
    capabilities.window_services = gpui::WindowServiceCapabilities::default();
    capabilities
}
