#[cfg(feature = "d3d11")]
pub(crate) use gpui_d3d::{Renderer as GraphicsRenderer, Session as GraphicsSession};

#[cfg(not(feature = "d3d11"))]
pub(crate) use unavailable::{GraphicsRenderer, GraphicsSession};

#[cfg(not(feature = "d3d11"))]
#[allow(dead_code, reason = "the headless platform never opens a window")]
mod unavailable {
    use std::sync::Arc;

    use anyhow::Result;
    use gpui::{
        DevicePixels, GpuSpecs, PlatformAtlas, PlatformTextSystem, Scene, Size,
        WindowBackgroundAppearance,
    };
    use windows::Win32::Foundation::HWND;

    #[derive(Clone, Copy)]
    pub(crate) enum GraphicsSession {}

    impl GraphicsSession {
        pub(crate) fn new() -> Result<Self> {
            anyhow::bail!(crate::graphics::WINDOWING_REQUIRES_D3D11)
        }

        pub(crate) fn device_monitor(
            &self,
            _on_recovered: impl Fn(&Self) + Send + 'static,
        ) -> fn() -> Result<()> {
            match *self {}
        }

        pub(crate) fn uses_direct_composition(&self) -> bool {
            match *self {}
        }

        pub(crate) fn text_system(&self) -> Arc<dyn PlatformTextSystem> {
            match *self {}
        }

        pub(crate) fn create_renderer(&self, _hwnd: HWND) -> Result<GraphicsRenderer> {
            match *self {}
        }

        pub(crate) fn recover_renderer(&self, _renderer: &mut GraphicsRenderer) -> Result<()> {
            match *self {}
        }

        pub(crate) fn same_session(&self, _other: &Self) -> bool {
            match *self {}
        }
    }

    pub(crate) enum GraphicsRenderer {}

    impl GraphicsRenderer {
        pub(crate) fn resize(&mut self, _size: Size<DevicePixels>) {
            match *self {}
        }

        pub(crate) fn mark_drawable(&mut self) {
            match *self {}
        }

        pub(crate) fn draw(
            &mut self,
            _scene: &Scene,
            _background_appearance: WindowBackgroundAppearance,
        ) -> Result<()> {
            match *self {}
        }

        #[cfg(feature = "test-support")]
        pub(crate) fn render_to_image(
            &mut self,
            _scene: &Scene,
            _background_appearance: WindowBackgroundAppearance,
        ) -> Result<image::RgbaImage> {
            match *self {}
        }

        pub(crate) fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
            match *self {}
        }

        pub(crate) fn gpu_specs(&self) -> Result<GpuSpecs> {
            match *self {}
        }
    }
}

pub(crate) const WINDOWING_REQUIRES_D3D11: &str = "Windows windowing requires the `d3d11` feature";
