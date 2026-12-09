#![cfg(target_os = "windows")]

mod composition;
mod d3d11;
mod device_lost;
mod direct_write;
mod dxgi;
mod instances;
mod shaders;

pub use direct_write::DirectWriteTextSystem;

use std::{
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use anyhow::{Context, Result};
use gpui::{DevicePixels, GpuSpecs, PlatformAtlas, Scene, Size, WindowBackgroundAppearance};
use windows::{
    Win32::{
        Foundation::HWND,
        Graphics::DirectWrite::{
            DWRITE_FACTORY_TYPE_SHARED, DWRITE_PIXEL_GEOMETRY_BGR, DWriteCreateFactory,
            IDWriteFactory5, IDWriteRenderingParams1,
        },
    },
    core::Interface,
};

use d3d11::directx_devices::DirectXDevices;
use d3d11::directx_renderer::DirectXRenderer;
use device_lost::try_to_recover_from_device_lost;

/// Set to `true` or `1` to present through a plain HWND swap chain instead of
/// DirectComposition. Child views and WebView overlays need this.
pub const DISABLE_DIRECT_COMPOSITION: &str = "GPUI_DISABLE_DIRECT_COMPOSITION";

/// Text rendering preferences the D3D glyph shaders apply.
#[derive(Clone, Copy, Debug)]
pub struct FontRenderingParams {
    pub gamma_ratios: [f32; 4],
    pub grayscale_enhanced_contrast: f32,
    pub subpixel_enhanced_contrast: f32,
    pub is_bgr: bool,
}

/// Returns the process-wide snapshot of DirectWrite's default rendering parameters.
pub fn system_font_rendering_params() -> FontRenderingParams {
    static PARAMS: OnceLock<FontRenderingParams> = OnceLock::new();
    *PARAMS.get_or_init(|| unsafe {
        let factory: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
            .expect("DWriteCreateFactory should be present");
        let params: IDWriteRenderingParams1 = factory
            .CreateRenderingParams()
            .expect("CreateRenderingParams should be present")
            .cast()
            .expect("cast should be present");
        FontRenderingParams {
            gamma_ratios: gpui::get_gamma_correction_ratios(params.GetGamma()),
            grayscale_enhanced_contrast: params.GetGrayscaleEnhancedContrast(),
            subpixel_enhanced_contrast: params.GetEnhancedContrast(),
            is_bgr: params.GetPixelGeometry() == DWRITE_PIXEL_GEOMETRY_BGR,
        }
    })
}

/// Shared Direct3D state for every window of one graphics session.
#[derive(Clone)]
pub struct Session {
    devices: DirectXDevices,
    text_system: Arc<DirectWriteTextSystem>,
    disable_direct_composition: bool,
    invalidate_devices: Arc<AtomicBool>,
}

impl Session {
    /// Creates the device set shared by the windows of a platform instance,
    /// reading the presentation preferences from the environment.
    pub fn new() -> Result<Self> {
        let disable_direct_composition = std::env::var(DISABLE_DIRECT_COMPOSITION)
            .is_ok_and(|value| value == "true" || value == "1");
        let devices = DirectXDevices::new().context("Creating DirectX devices")?;
        let text_system = Arc::new(
            DirectWriteTextSystem::new(&devices).context("Error creating DirectWriteTextSystem")?,
        );
        Ok(Self {
            devices,
            text_system,
            disable_direct_composition,
            invalidate_devices: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Whether windows need a DirectComposition presentation target.
    pub fn uses_direct_composition(&self) -> bool {
        !self.disable_direct_composition
    }

    /// The DirectWrite text system backed by this session's devices.
    pub fn text_system(&self) -> Arc<DirectWriteTextSystem> {
        self.text_system.clone()
    }

    /// Creates the renderer for a window.
    pub fn create_renderer(&self, hwnd: HWND) -> Result<Renderer> {
        Ok(Renderer(RendererBackend::D3D11(
            DirectXRenderer::new(
                hwnd,
                &self.devices,
                self.disable_direct_composition,
                system_font_rendering_params(),
                self.invalidate_devices.clone(),
            )
            .context("Creating DirectX renderer")?,
        )))
    }

    /// Rebuilds one window's resources using the recovered session's devices.
    pub fn recover_renderer(&self, renderer: &mut Renderer) -> Result<()> {
        let RendererBackend::D3D11(renderer) = &mut renderer.0;
        renderer.handle_device_lost(&self.devices)
    }

    /// True for snapshots of the same session, including after device replacement.
    pub fn same_session(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.invalidate_devices, &other.invalidate_devices)
    }

    /// Returns a check for the frame thread. On device loss the callback receives
    /// the replacement session snapshot to install before drawing again.
    pub fn device_monitor(
        &self,
        on_recovered: impl Fn(&Session) + Send + 'static,
    ) -> impl FnMut() -> Result<()> + Send + 'static {
        let mut graphics = self.clone();
        move || {
            let device_lost = unsafe { graphics.devices.device.GetDeviceRemovedReason() };
            if let Err(error) = device_lost {
                log::error!("DirectX device lost detected: {error:?}");
            } else if !graphics.invalidate_devices.swap(false, Ordering::Acquire) {
                return Ok(());
            }

            // Recreating the device too soon after loss can leave windows blank.
            std::thread::sleep(Duration::from_millis(350));
            graphics.devices = try_to_recover_from_device_lost(|| {
                DirectXDevices::new()
                    .context("Failed to recreate new DirectX devices after device lost")
            })?;
            graphics
                .text_system
                .handle_gpu_lost(&graphics.devices)
                .context("Recreating GPU state for DirectWrite")?;
            log::info!("DirectX devices successfully recreated.");

            on_recovered(&graphics);
            Ok(())
        }
    }
}

/// Renders GPUI scenes into a window.
pub struct Renderer(RendererBackend);

enum RendererBackend {
    D3D11(DirectXRenderer),
}

impl Renderer {
    pub fn resize(&mut self, new_size: Size<DevicePixels>) {
        match &mut self.0 {
            RendererBackend::D3D11(renderer) => renderer.resize(new_size),
        }
    }

    pub fn draw(
        &mut self,
        scene: &Scene,
        background_appearance: WindowBackgroundAppearance,
    ) -> Result<()> {
        match &mut self.0 {
            RendererBackend::D3D11(renderer) => renderer.draw(scene, background_appearance),
        }
    }

    #[cfg(feature = "test-support")]
    pub fn render_to_image(
        &mut self,
        scene: &Scene,
        background_appearance: WindowBackgroundAppearance,
    ) -> Result<image::RgbaImage> {
        match &mut self.0 {
            RendererBackend::D3D11(renderer) => {
                renderer.render_to_image(scene, background_appearance)
            }
        }
    }

    pub fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        match &self.0 {
            RendererBackend::D3D11(renderer) => renderer.sprite_atlas(),
        }
    }

    pub fn gpu_specs(&self) -> Result<GpuSpecs> {
        match &self.0 {
            RendererBackend::D3D11(renderer) => renderer.gpu_specs(),
        }
    }

    pub fn mark_drawable(&mut self) {
        match &mut self.0 {
            RendererBackend::D3D11(renderer) => renderer.mark_drawable(),
        }
    }
}
