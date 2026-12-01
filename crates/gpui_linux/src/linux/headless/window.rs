//! Windows for the headless platform client.
//!
//! A headless window has no compositor surface and no GPU: layout, text
//! shaping, and entity plumbing run normally, `draw` discards the scene, and
//! the sprite atlas hands out tiles without uploading pixels (the same
//! `HeadlessAtlas` GPUI's `TestWindow` uses). This lets command-line tools
//! drive real `Window`-based code paths without a display server.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use uuid::Uuid;

use gpui::{
    Bounds, Capslock, DispatchEventResult, DisplayId, GpuSpecs, HeadlessAtlas, Modifiers, Pixels,
    PlatformAtlas, PlatformDisplay, PlatformInput, PlatformWindow, Point, PromptButton,
    PromptLevel, RequestFrameOptions, Scene, Size, TextInputClient, WindowAppearance,
    WindowBackgroundAppearance, WindowBounds, WindowControlArea, WindowParams, px,
};

#[derive(Debug)]
pub(crate) struct HeadlessDisplay {
    bounds: Bounds<Pixels>,
}

impl HeadlessDisplay {
    pub(crate) fn new() -> Self {
        Self {
            bounds: Bounds::from_corners(Point::default(), Point::new(px(1920.), px(1080.))),
        }
    }
}

impl PlatformDisplay for HeadlessDisplay {
    fn id(&self) -> DisplayId {
        DisplayId::new(0)
    }

    fn uuid(&self) -> anyhow::Result<Uuid> {
        // Stable identity: there is exactly one headless display.
        Ok(Uuid::nil())
    }

    fn bounds(&self) -> Bounds<Pixels> {
        self.bounds
    }
}

struct HeadlessWindowState {
    bounds: Bounds<Pixels>,
    display: Rc<dyn PlatformDisplay>,
    input_handler: Option<TextInputClient>,
    title: Option<String>,
    is_fullscreen: bool,
}

pub(crate) struct HeadlessWindow(Rc<RefCell<HeadlessWindowState>>);

impl raw_window_handle::HasWindowHandle for HeadlessWindow {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        // Headless windows are not backed by a native window.
        Err(raw_window_handle::HandleError::NotSupported)
    }
}

impl raw_window_handle::HasDisplayHandle for HeadlessWindow {
    fn display_handle(
        &self,
    ) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Err(raw_window_handle::HandleError::NotSupported)
    }
}

impl HeadlessWindow {
    pub(crate) fn new(params: WindowParams, display: Rc<dyn PlatformDisplay>) -> Self {
        Self(Rc::new(RefCell::new(HeadlessWindowState {
            bounds: params.bounds,
            display,
            input_handler: None,
            title: None,
            is_fullscreen: false,
        })))
    }
}

fn headless_capabilities() -> gpui::PlatformCapabilities {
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

fn headless_window_controls() -> gpui::WindowControls {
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

impl gpui::AccessibilityBridge for HeadlessWindow {}

impl gpui::TextInputBridge for HeadlessWindow {
    fn set_input_handler(&mut self, input_handler: TextInputClient) {
        self.0.borrow_mut().input_handler = Some(input_handler);
    }

    fn take_input_handler(&mut self) -> Option<TextInputClient> {
        self.0.borrow_mut().input_handler.take()
    }

    fn update_ime_position(&self, _bounds: Bounds<Pixels>) {}
}

impl gpui::InputSource for HeadlessWindow {
    fn mouse_position(&self) -> Point<Pixels> {
        Point::default()
    }

    fn modifiers(&self) -> Modifiers {
        Modifiers::default()
    }

    fn capslock(&self) -> Capslock {
        Capslock::default()
    }

    fn on_input(&self, _callback: Box<dyn FnMut(PlatformInput) -> DispatchEventResult>) {}
}

impl gpui::WindowHost for HeadlessWindow {
    fn on_request_frame(&self, _callback: Box<dyn FnMut(RequestFrameOptions)>) {}

    fn bounds(&self) -> Bounds<Pixels> {
        self.0.borrow().bounds
    }

    fn is_maximized(&self) -> bool {
        false
    }

    fn window_bounds(&self) -> WindowBounds {
        WindowBounds::Windowed(self.bounds())
    }

    fn content_size(&self) -> Size<Pixels> {
        self.bounds().size
    }

    fn resize(&mut self, size: Size<Pixels>) {
        self.0.borrow_mut().bounds.size = size;
    }

    fn scale_factor(&self) -> f32 {
        1.0
    }

    fn appearance(&self) -> WindowAppearance {
        WindowAppearance::Dark
    }

    fn display(&self) -> Option<Rc<dyn PlatformDisplay>> {
        Some(self.0.borrow().display.clone())
    }

    fn activate(&self) {}

    fn is_active(&self) -> bool {
        false
    }

    fn is_hovered(&self) -> bool {
        false
    }

    fn background_appearance(&self) -> WindowBackgroundAppearance {
        WindowBackgroundAppearance::Opaque
    }

    fn set_title(&mut self, title: &str) {
        self.0.borrow_mut().title = Some(title.to_owned());
    }

    fn set_background_appearance(&self, _background: WindowBackgroundAppearance) {}

    // minimize/zoom are deliberately not overridden: they inherit
    // WindowHost's "unsupported" error rather than silently succeeding.

    fn toggle_fullscreen(&self) {
        let mut state = self.0.borrow_mut();
        state.is_fullscreen.toggle();
    }

    fn is_fullscreen(&self) -> bool {
        self.0.borrow().is_fullscreen
    }

    fn on_active_status_change(&self, _callback: Box<dyn FnMut(bool)>) {}

    fn on_hover_status_change(&self, _callback: Box<dyn FnMut(bool)>) {}

    fn on_resize(&self, _callback: Box<dyn FnMut(Size<Pixels>, f32)>) {}

    fn on_moved(&self, _callback: Box<dyn FnMut()>) {}

    fn on_should_close(&self, _callback: Box<dyn FnMut() -> bool>) {}

    fn on_hit_test_window_control(&self, _callback: Box<dyn FnMut() -> Option<WindowControlArea>>) {
    }

    fn on_close(&self, _callback: Box<dyn FnOnce()>) {}

    fn on_appearance_changed(&self, _callback: Box<dyn FnMut()>) {}
}

impl gpui::SystemServices for HeadlessWindow {
    fn prompt(
        &self,
        _level: PromptLevel,
        _msg: &str,
        _detail: Option<&str>,
        _answers: &[PromptButton],
    ) -> Option<futures::channel::oneshot::Receiver<usize>> {
        // Fall back to GPUI's rendered prompts.
        None
    }
}

impl gpui::PlatformRenderTarget for HeadlessWindow {
    fn draw(&self, _scene: &Scene) -> bool {
        false
    }

    fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        Arc::new(HeadlessAtlas::default())
    }

    fn is_subpixel_rendering_supported(&self) -> bool {
        false
    }

    fn gpu_specs(&self) -> Option<GpuSpecs> {
        None
    }
}

impl PlatformWindow for HeadlessWindow {
    fn get_title(&self) -> String {
        self.0.borrow().title.clone().unwrap_or_default()
    }

    // No compositor drives a frame loop, so frame and status callbacks are
    // dropped: anything that awaits a frame will never resolve headlessly.

    fn capabilities(&self) -> gpui::PlatformCapabilities {
        headless_capabilities()
    }

    fn window_controls(&self) -> gpui::WindowControls {
        headless_window_controls()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_matrix_marks_compositor_services_unsupported() {
        let capabilities = headless_capabilities();
        assert!(!capabilities.text_input);
        assert!(!capabilities.ime_candidate_position);
        assert!(!capabilities.accessibility);
        assert!(!capabilities.headless_renderer);
        assert!(!capabilities.frame_callbacks);
        assert!(!capabilities.system_bell);
        assert!(!capabilities.native_prompt);
        assert_eq!(capabilities.clipboard, gpui::ClipboardCapabilities::NONE);
        assert_eq!(
            headless_window_controls(),
            gpui::WindowControls {
                attention: false,
                move_window: false,
                resize_window: false,
                fullscreen: true,
                maximize: false,
                minimize: false,
                window_menu: false,
            }
        );
        assert_eq!(
            capabilities.window_services,
            gpui::WindowServiceCapabilities::default()
        );
    }
}
