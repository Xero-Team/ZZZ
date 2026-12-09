use std::cell::RefCell;
use std::rc::Rc;

use crate::WgpuContext;
use gpui::{DevicePixels, Size};
use log::warn;

use super::WgpuRenderer;

pub struct WgpuSurfaceConfig {
    pub size: Size<DevicePixels>,
    pub transparent: bool,
    /// Preferred presentation mode. When `Some`, the renderer will use this
    /// mode if supported by the surface, falling back to `Fifo`.
    /// When `None`, defaults to `Fifo` (VSync).
    ///
    /// Mobile platforms may prefer `Mailbox` (triple-buffering) to avoid
    /// blocking in `get_current_texture()` during lifecycle transitions.
    pub preferred_present_mode: Option<wgpu::PresentMode>,
}

/// Shared GPU context reference, used to coordinate device recovery across multiple windows.
pub type GpuContext = Rc<RefCell<Option<WgpuContext>>>;

impl WgpuRenderer {
    /// Returns the surface configuration for `config`, along with the transparent and
    /// opaque alpha modes that the surface supports.
    ///
    /// `surface` is `None` for headless rendering, where the render-target format comes
    /// from the adapter rather than from a presentation surface.
    pub(crate) fn surface_configuration(
        surface: Option<&wgpu::Surface<'_>>,
        adapter: &wgpu::Adapter,
        device: &wgpu::Device,
        config: &WgpuSurfaceConfig,
    ) -> anyhow::Result<(
        wgpu::SurfaceConfiguration,
        wgpu::CompositeAlphaMode,
        wgpu::CompositeAlphaMode,
    )> {
        let surface_caps = surface.map(|surface| surface.get_capabilities(adapter));
        let preferred_formats = [
            wgpu::TextureFormat::Bgra8Unorm,
            wgpu::TextureFormat::Rgba8Unorm,
        ];
        let surface_format = if let Some(surface_caps) = &surface_caps {
            preferred_formats
                .iter()
                .find(|format| surface_caps.formats.contains(format))
                .copied()
                .or_else(|| {
                    // wgpu 31 removed `TextureFormat::is_srgb`. A format is
                    // sRGB exactly when stripping its sRGB suffix changes it.
                    surface_caps
                        .formats
                        .iter()
                        .find(|format| **format == format.remove_srgb_suffix())
                        .copied()
                })
                .or_else(|| surface_caps.formats.first().copied())
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "Surface reports no supported texture formats for adapter {:?}",
                        adapter.get_info().name
                    )
                })?
        } else {
            preferred_formats
                .into_iter()
                .find(|format| {
                    adapter
                        .get_texture_format_features(*format)
                        .allowed_usages
                        .contains(
                            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                        )
                })
                .ok_or_else(|| anyhow::anyhow!("No headless render-target format is supported"))?
        };

        let pick_alpha_mode =
            |preferences: &[wgpu::CompositeAlphaMode]| -> anyhow::Result<wgpu::CompositeAlphaMode> {
                let Some(surface_caps) = &surface_caps else {
                    return Ok(wgpu::CompositeAlphaMode::Opaque);
                };
                preferences
                    .iter()
                    .find(|mode| surface_caps.alpha_modes.contains(mode))
                    .copied()
                    .or_else(|| surface_caps.alpha_modes.first().copied())
                    .ok_or_else(|| {
                        anyhow::anyhow!(
                            "Surface reports no supported alpha modes for adapter {:?}",
                            adapter.get_info().name
                        )
                    })
            };

        let transparent_alpha_mode = pick_alpha_mode(&[
            wgpu::CompositeAlphaMode::PreMultiplied,
            wgpu::CompositeAlphaMode::Inherit,
        ])?;

        let opaque_alpha_mode = pick_alpha_mode(&[
            wgpu::CompositeAlphaMode::Opaque,
            wgpu::CompositeAlphaMode::Inherit,
        ])?;

        let alpha_mode = if config.transparent {
            transparent_alpha_mode
        } else {
            opaque_alpha_mode
        };

        let max_texture_size = device.limits().max_texture_dimension_2d;

        let requested_width = config.size.width.0 as u32;
        let requested_height = config.size.height.0 as u32;
        let clamped_width = requested_width.min(max_texture_size);
        let clamped_height = requested_height.min(max_texture_size);

        if clamped_width != requested_width || clamped_height != requested_height {
            warn!(
                "Requested surface size ({}, {}) exceeds maximum texture dimension {}. \
                 Clamping to ({}, {}). Window content may not fill the entire window.",
                requested_width, requested_height, max_texture_size, clamped_width, clamped_height
            );
        }

        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: clamped_width.max(1),
            height: clamped_height.max(1),
            present_mode: config
                .preferred_present_mode
                .filter(|mode| {
                    surface_caps
                        .as_ref()
                        .is_some_and(|caps| caps.present_modes.contains(mode))
                })
                .unwrap_or(wgpu::PresentMode::Fifo),
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: vec![],
        };
        Ok((surface_config, transparent_alpha_mode, opaque_alpha_mode))
    }
}
