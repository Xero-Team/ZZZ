#[cfg(feature = "accessibility")]
use crate::{AccessibilityCallbacks, AccessibilityUpdate};
use crate::{
    AnyWindowHandle, Bounds, DevicePixels, DispatchEventResult, GpuSpecs, HeadlessAtlas, Pixels,
    PlatformAtlas, PlatformDisplay, PlatformHeadlessRenderer, PlatformInput, PlatformWindow, Point,
    PromptButton, RequestFrameOptions, Scene, Size, TestPlatform, TextInputClient,
    WindowAppearance, WindowBackgroundAppearance, WindowBounds, WindowControlArea, WindowHost as _,
    WindowParams,
};
use image::RgbaImage;
use parking_lot::Mutex;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use std::{
    cell::Cell,
    rc::{Rc, Weak},
    sync::{self, Arc},
};

pub(crate) struct TestWindowState {
    pub(crate) bounds: Bounds<Pixels>,
    pub(crate) handle: AnyWindowHandle,
    display: Rc<dyn PlatformDisplay>,
    pub(crate) title: Option<String>,
    pub(crate) edited: bool,
    pub(crate) document_path: Option<std::path::PathBuf>,
    platform: Weak<TestPlatform>,
    // TODO: Replace with `Rc`
    sprite_atlas: Arc<dyn PlatformAtlas>,
    renderer: Option<Box<dyn PlatformHeadlessRenderer>>,
    pub(crate) should_close_handler: Option<Box<dyn FnMut() -> bool>>,
    close_callback: Option<Box<dyn FnOnce()>>,
    hit_test_window_control_callback: Option<Box<dyn FnMut() -> Option<WindowControlArea>>>,
    input_callback: Option<Box<dyn FnMut(PlatformInput) -> DispatchEventResult>>,
    active_status_change_callback: Option<Box<dyn FnMut(bool)>>,
    hover_status_change_callback: Option<Box<dyn FnMut(bool)>>,
    resize_callback: Option<Box<dyn FnMut(Size<Pixels>, f32)>>,
    moved_callback: Option<Box<dyn FnMut()>>,
    appearance_change_callback: Option<Box<dyn FnMut()>>,
    request_frame_callback: Option<Box<dyn FnMut(RequestFrameOptions)>>,
    frame_wake_count: Rc<Cell<usize>>,
    draw_result: bool,
    input_handler: Option<TextInputClient>,
    is_fullscreen: bool,
    scale_factor: f32,
    appearance: WindowAppearance,
    #[cfg(feature = "accessibility")]
    accessibility_callbacks: Option<AccessibilityCallbacks>,
    #[cfg(feature = "accessibility")]
    accessibility_update: Option<AccessibilityUpdate>,
}

#[derive(Clone)]
pub struct TestWindow(pub(crate) Rc<Mutex<TestWindowState>>);

// Test windows are not backed by a real platform window, so there is no raw
// handle to report; `NotSupported` is `raw_window_handle`'s variant for exactly this.
impl HasWindowHandle for TestWindow {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        Err(raw_window_handle::HandleError::NotSupported)
    }
}

impl HasDisplayHandle for TestWindow {
    fn display_handle(
        &self,
    ) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Err(raw_window_handle::HandleError::NotSupported)
    }
}

impl TestWindow {
    pub(crate) fn new(
        handle: AnyWindowHandle,
        params: WindowParams,
        platform: Weak<TestPlatform>,
        display: Rc<dyn PlatformDisplay>,
        renderer: Option<Box<dyn PlatformHeadlessRenderer>>,
    ) -> Self {
        let sprite_atlas: Arc<dyn PlatformAtlas> = match &renderer {
            Some(r) => r.sprite_atlas(),
            None => Arc::new(HeadlessAtlas::default()),
        };
        Self(Rc::new(Mutex::new(TestWindowState {
            bounds: params.window_bounds.get_bounds(),
            display,
            platform,
            handle,
            sprite_atlas,
            renderer,
            title: Default::default(),
            edited: false,
            document_path: None,
            should_close_handler: None,
            close_callback: None,
            hit_test_window_control_callback: None,
            input_callback: None,
            active_status_change_callback: None,
            hover_status_change_callback: None,
            resize_callback: None,
            moved_callback: None,
            appearance_change_callback: None,
            request_frame_callback: None,
            frame_wake_count: Rc::new(Cell::new(0)),
            draw_result: true,
            input_handler: None,
            is_fullscreen: false,
            // Preserve the test platform's historical 2x default.
            scale_factor: 2.0,
            appearance: WindowAppearance::Light,
            #[cfg(feature = "accessibility")]
            accessibility_callbacks: None,
            #[cfg(feature = "accessibility")]
            accessibility_update: None,
        })))
    }

    pub fn simulate_close(&self) {
        let callback = self.0.lock().close_callback.take();
        if let Some(callback) = callback {
            callback();
        }
    }

    pub fn simulate_resize(&mut self, size: Size<Pixels>) {
        let scale_factor = self.scale_factor();
        let mut lock = self.0.lock();
        // Always update bounds, even if no callback is registered
        lock.bounds.size = size;
        let Some(mut callback) = lock.resize_callback.take() else {
            return;
        };
        drop(lock);
        callback(size, scale_factor);
        self.0.lock().resize_callback = Some(callback);
    }

    /// Simulates a display scale change through the resize callback, preserving logical bounds.
    pub fn simulate_scale_factor_change(&mut self, scale_factor: f32) {
        let size = {
            let mut lock = self.0.lock();
            lock.scale_factor = scale_factor;
            lock.bounds.size
        };
        self.simulate_resize(size);
    }

    pub(crate) fn simulate_active_status_change(&self, active: bool) {
        let mut lock = self.0.lock();
        let Some(mut callback) = lock.active_status_change_callback.take() else {
            return;
        };
        drop(lock);
        callback(active);
        self.0.lock().active_status_change_callback = Some(callback);
    }

    pub fn simulate_appearance_change(&self, appearance: WindowAppearance) {
        let mut lock = self.0.lock();
        lock.appearance = appearance;
        let Some(mut callback) = lock.appearance_change_callback.take() else {
            return;
        };
        drop(lock);
        callback();
        self.0.lock().appearance_change_callback = Some(callback);
    }

    pub fn frame_wake_count(&self) -> usize {
        self.0.lock().frame_wake_count.get()
    }

    pub fn set_draw_result(&self, submitted: bool) {
        self.0.lock().draw_result = submitted;
    }

    pub fn simulate_frame_request(&self, options: RequestFrameOptions) {
        let mut lock = self.0.lock();
        let Some(mut callback) = lock.request_frame_callback.take() else {
            return;
        };
        drop(lock);
        callback(options);
        self.0.lock().request_frame_callback = Some(callback);
    }

    /// Requests a frame the platform must present.
    ///
    /// `require_presentation` opts out of the display-refresh throttle. Test
    /// windows report themselves inactive and the throttle keeps an inactive
    /// window at its configured interval, so consecutive requests would otherwise
    /// wait in real time and a test that expects a drawn frame would see none.
    #[cfg(test)]
    pub(crate) fn simulate_presented_frame_request(&self) {
        self.simulate_frame_request(RequestFrameOptions {
            require_presentation: true,
            ..RequestFrameOptions::default()
        });
    }

    pub fn simulate_input(&mut self, event: PlatformInput) -> bool {
        let mut lock = self.0.lock();
        let Some(mut callback) = lock.input_callback.take() else {
            return false;
        };
        drop(lock);
        let result = callback(event);
        self.0.lock().input_callback = Some(callback);
        !result.propagate
    }

    #[cfg(feature = "accessibility")]
    pub fn simulate_accessibility_activation(&self) -> Option<accesskit::TreeUpdate> {
        let state = self.0.lock();
        state
            .accessibility_callbacks
            .as_ref()
            .and_then(|callbacks| (callbacks.activation)())
    }

    #[cfg(feature = "accessibility")]
    pub fn simulate_accessibility_action(&self, request: accesskit::ActionRequest) {
        if let Some(callbacks) = self.0.lock().accessibility_callbacks.as_ref() {
            (callbacks.action)(request);
        }
    }

    #[cfg(feature = "accessibility")]
    pub fn accessibility_update(&self) -> Option<AccessibilityUpdate> {
        self.0.lock().accessibility_update.clone()
    }
}

impl crate::AccessibilityBridge for TestWindow {
    #[cfg(feature = "accessibility")]
    fn initialize_accessibility(
        &mut self,
        callbacks: AccessibilityCallbacks,
    ) -> anyhow::Result<()> {
        self.0.lock().accessibility_callbacks = Some(callbacks);
        Ok(())
    }

    fn update_accessibility(&mut self, update: crate::AccessibilityUpdate) -> anyhow::Result<()> {
        #[cfg(feature = "accessibility")]
        {
            self.0.lock().accessibility_update = Some(update);
            return Ok(());
        }

        #[cfg(not(feature = "accessibility"))]
        {
            if update.is_empty() {
                Ok(())
            } else {
                anyhow::bail!("accessibility support is not compiled in")
            }
        }
    }

    fn update_accessibility_window_bounds(&mut self) -> anyhow::Result<()> {
        Ok(())
    }
}

impl crate::TextInputBridge for TestWindow {
    fn set_input_handler(&mut self, input_handler: TextInputClient) {
        self.0.lock().input_handler = Some(input_handler);
    }

    fn take_input_handler(&mut self) -> Option<TextInputClient> {
        self.0.lock().input_handler.take()
    }

    fn update_ime_position(&self, _bounds: Bounds<Pixels>) {}
}

impl crate::InputSource for TestWindow {
    fn mouse_position(&self) -> Point<Pixels> {
        Point::default()
    }

    fn modifiers(&self) -> crate::Modifiers {
        crate::Modifiers::default()
    }

    fn capslock(&self) -> crate::Capslock {
        crate::Capslock::default()
    }

    fn on_input(&self, callback: Box<dyn FnMut(crate::PlatformInput) -> DispatchEventResult>) {
        self.0.lock().input_callback = Some(callback)
    }
}

impl crate::WindowHost for TestWindow {
    fn frame_waker(&self) -> Option<Rc<dyn Fn()>> {
        let frame_wake_count = self.0.lock().frame_wake_count.clone();
        Some(Rc::new(move || {
            frame_wake_count.set(frame_wake_count.get() + 1);
        }))
    }

    fn on_request_frame(&self, callback: Box<dyn FnMut(RequestFrameOptions)>) {
        self.0.lock().request_frame_callback = Some(callback);
    }

    fn bounds(&self) -> Bounds<Pixels> {
        self.0.lock().bounds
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
        let mut lock = self.0.lock();
        lock.bounds.size = size;
    }

    fn scale_factor(&self) -> f32 {
        self.0.lock().scale_factor
    }

    fn appearance(&self) -> WindowAppearance {
        self.0.lock().appearance
    }

    fn display(&self) -> Option<std::rc::Rc<dyn crate::PlatformDisplay>> {
        Some(self.0.lock().display.clone())
    }

    fn activate(&self) {
        self.0
            .lock()
            .platform
            .upgrade()
            .expect("entity should be alive")
            .set_active_window(Some(self.clone()))
    }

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
        self.0.lock().title = Some(title.to_owned());
    }

    fn set_background_appearance(&self, _background: WindowBackgroundAppearance) {}

    // minimize/zoom are deliberately not overridden: they inherit
    // WindowHost's "unsupported" error rather than panicking.

    fn toggle_fullscreen(&self) {
        let mut lock = self.0.lock();
        lock.is_fullscreen.toggle();
    }

    fn is_fullscreen(&self) -> bool {
        self.0.lock().is_fullscreen
    }

    fn on_active_status_change(&self, callback: Box<dyn FnMut(bool)>) {
        self.0.lock().active_status_change_callback = Some(callback)
    }

    fn on_hover_status_change(&self, callback: Box<dyn FnMut(bool)>) {
        self.0.lock().hover_status_change_callback = Some(callback)
    }

    fn on_resize(&self, callback: Box<dyn FnMut(Size<Pixels>, f32)>) {
        self.0.lock().resize_callback = Some(callback)
    }

    fn on_moved(&self, callback: Box<dyn FnMut()>) {
        self.0.lock().moved_callback = Some(callback)
    }

    fn on_should_close(&self, callback: Box<dyn FnMut() -> bool>) {
        self.0.lock().should_close_handler = Some(callback);
    }

    fn on_hit_test_window_control(&self, callback: Box<dyn FnMut() -> Option<WindowControlArea>>) {
        self.0.lock().hit_test_window_control_callback = Some(callback);
    }

    fn on_close(&self, callback: Box<dyn FnOnce()>) {
        self.0.lock().close_callback = Some(callback);
    }

    fn on_appearance_changed(&self, callback: Box<dyn FnMut()>) {
        self.0.lock().appearance_change_callback = Some(callback);
    }
}

impl crate::SystemServices for TestWindow {
    fn prompt(
        &self,
        _level: crate::PromptLevel,
        msg: &str,
        detail: Option<&str>,
        answers: &[PromptButton],
    ) -> Option<futures::channel::oneshot::Receiver<usize>> {
        Some(
            self.0
                .lock()
                .platform
                .upgrade()
                .expect("platform dropped")
                .prompt(msg, detail, answers),
        )
    }
}

impl crate::PlatformRenderTarget for TestWindow {
    fn draw(&self, _scene: &Scene) -> bool {
        self.0.lock().draw_result
    }

    fn sprite_atlas(&self) -> sync::Arc<dyn crate::PlatformAtlas> {
        self.0.lock().sprite_atlas.clone()
    }

    fn is_subpixel_rendering_supported(&self) -> bool {
        false
    }

    fn gpu_specs(&self) -> Option<GpuSpecs> {
        None
    }

    #[cfg(any(test, feature = "test-support"))]
    fn render_to_image(&self, scene: &Scene) -> anyhow::Result<RgbaImage> {
        let mut state = self.0.lock();
        let size = state.bounds.size;
        if let Some(renderer) = &mut state.renderer {
            let scale_factor = 2.0;
            let device_size: Size<DevicePixels> = size.to_device_pixels(scale_factor);
            renderer.render_scene_to_image(scene, device_size)
        } else {
            anyhow::bail!("render_to_image not available: no HeadlessRenderer configured")
        }
    }
}

impl PlatformWindow for TestWindow {
    fn set_app_id(&mut self, _app_id: &str) {}

    fn set_edited(&mut self, edited: bool) {
        self.0.lock().edited = edited;
    }

    fn set_document_path(&self, path: Option<&std::path::Path>) {
        self.0.lock().document_path = path.map(|p| p.to_path_buf());
    }

    fn show_character_palette(&self) {
        unimplemented!()
    }

    fn capabilities(&self) -> crate::PlatformCapabilities {
        crate::PlatformCapabilities {
            text_input: true,
            ime_candidate_position: false,
            accessibility: cfg!(feature = "accessibility"),
            accessibility_settings: false,
            headless_renderer: self.0.lock().renderer.is_some(),
            frame_callbacks: true,
            system_bell: false,
            native_prompt: true,
            clipboard: crate::ClipboardCapabilities::READ_WRITE,
            window_services: crate::WindowServiceCapabilities {
                document_metadata: true,
                ..Default::default()
            },
        }
    }

    fn window_controls(&self) -> crate::WindowControls {
        crate::WindowControls {
            attention: false,
            move_window: true,
            resize_window: false,
            fullscreen: true,
            maximize: false,
            minimize: false,
            window_menu: false,
        }
    }

    fn as_test(&mut self) -> Option<&mut TestWindow> {
        Some(self)
    }

    #[cfg(target_os = "windows")]
    fn get_raw_handle(&self) -> windows::Win32::Foundation::HWND {
        unimplemented!()
    }

    fn show_window_menu(&self, _position: Point<Pixels>) {
        unimplemented!()
    }

    fn start_window_move(&self) {
        unimplemented!()
    }
}
