//! The Direct3D 12 window renderer.
//!
//! The backend draws the same batches as the Direct3D 11 one and keeps its
//! output identical, but Direct3D 12 makes the caller assemble what Direct3D 11
//! tracked for it: a command list per frame, descriptor tables for every
//! binding, and a barrier for every resource state change. A frame is recorded
//! into one of [`BUFFER_COUNT`] slots, submitted once, and waited on before the
//! slot is reused, so the CPU never writes into a buffer the GPU still reads.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use anyhow::{Context as _, Result};
use gpui::{
    DevicePixels, GpuSpecs, PlatformAtlas, PrimitiveBatch, Scene, Size, WindowBackgroundAppearance,
};
use windows::Win32::{
    Foundation::HWND,
    Graphics::{
        Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
        Direct3D12::{D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, ID3D12CommandList},
        Dxgi::{DXGI_PRESENT, IDXGIDevice},
    },
};
use windows::core::Interface as _;

#[cfg(any(test, feature = "test-support"))]
use super::readback;
use super::{
    atlas::DirectX12Atlas,
    device::DirectX12Devices,
    frame::{Frame, required_upload_bytes},
    frame_context::FrameContext,
    pipelines::{DirectX12Pipelines, GlobalParams},
    resources::{BUFFER_COUNT, DirectX12Resources, RENDER_TARGET_FORMAT},
    upload, views,
};
use crate::{
    FontRenderingParams, composition::DirectComposition, descriptors::DescriptorHeap,
    device_lost::try_to_recover_from_device_lost,
};

pub(crate) struct DirectX12Renderer {
    hwnd: HWND,
    atlas: Arc<DirectX12Atlas>,
    state: Option<RendererState>,
    font_rendering_params: FontRenderingParams,
    invalidate_devices: Arc<AtomicBool>,
    width: u32,
    height: u32,

    /// Whether the next frame has to be skipped after a device-lost recovery.
    ///
    /// The atlas still holds tiles that refer to the destroyed device, so the
    /// first frame after recovery would draw stale texture identities; the
    /// caller rebuilds them with a forced re-render.
    skip_draws: bool,
}

/// The number of descriptors a frame starts out with.
///
/// The heap grows on the first frame that needs more; a scene's batch count is
/// the only thing that decides how many a frame actually uses.
const INITIAL_DESCRIPTOR_REGION: u32 = 8;

/// The descriptor slots one frame needs.
///
/// The region opens with the placeholder the path rasterization pass binds, and
/// every batch then spends one slot per instance view plus one per texture it
/// samples. Paths spend three, because a batch rasterizes into the multisampled
/// target and composites the resolved one, and surfaces spend none, because
/// `draw_surfaces` records nothing yet.
fn descriptor_region_for(scene: &Scene) -> u32 {
    scene
        .batches()
        .map(|batch| match batch {
            PrimitiveBatch::Paths(_) => 3,
            PrimitiveBatch::MonochromeSprites { .. }
            | PrimitiveBatch::SubpixelSprites { .. }
            | PrimitiveBatch::PolychromeSprites { .. } => 2,
            PrimitiveBatch::Shadows(_)
            | PrimitiveBatch::Quads(_)
            | PrimitiveBatch::Underlines(_) => 1,
            PrimitiveBatch::Surfaces(_) => 0,
        })
        .sum::<u32>()
        + 1
}

struct RendererState {
    devices: DirectX12Devices,
    composition: Option<DirectComposition>,
    resources: DirectX12Resources,
    pipelines: DirectX12Pipelines,
    /// The shader-visible heap the descriptor tables of a frame bind from.
    descriptors: DescriptorHeap,
    /// How many descriptors one frame slot owns.
    ///
    /// The heap is split into [`BUFFER_COUNT`] regions of this size, because the
    /// frames in flight record into it at the same time and a region may only be
    /// rewritten once the fence the slot recorded last has signalled.
    descriptor_region: u32,
    frames: Vec<Frame>,
}

impl DirectX12Renderer {
    pub(crate) fn new(
        hwnd: HWND,
        devices: &DirectX12Devices,
        disable_direct_composition: bool,
        font_rendering_params: FontRenderingParams,
        invalidate_devices: Arc<AtomicBool>,
    ) -> Result<Self> {
        if disable_direct_composition {
            log::info!("Direct Composition is disabled.");
        }
        let state = RendererState::new(devices, hwnd, 1, 1, disable_direct_composition)
            .context("Creating the Direct3D 12 renderer")?;
        let atlas = Arc::new(DirectX12Atlas::new(devices)?);

        Ok(Self {
            hwnd,
            atlas,
            state: Some(state),
            font_rendering_params,
            invalidate_devices,
            width: 1,
            height: 1,
            skip_draws: false,
        })
    }

    pub(crate) fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.atlas.clone()
    }

    pub(crate) fn handle_device_lost(&mut self, devices: &DirectX12Devices) -> Result<()> {
        try_to_recover_from_device_lost(|| {
            self.handle_device_lost_impl(devices)
                .context("DirectX12Renderer handling device lost")
        })
    }

    fn handle_device_lost_impl(&mut self, devices: &DirectX12Devices) -> Result<()> {
        let disable_direct_composition = self
            .state
            .as_ref()
            .is_none_or(|state| state.composition.is_none());
        // The fence of a removed device may never signal again, so the previous
        // frames are abandoned rather than waited for.
        self.state.take();
        self.atlas
            .handle_device_lost(devices)
            .context("Recreating the Direct3D 12 atlas")?;
        self.state = Some(
            RendererState::new(
                devices,
                self.hwnd,
                self.width,
                self.height,
                disable_direct_composition,
            )
            .context("Recreating the Direct3D 12 renderer state")?,
        );
        self.skip_draws = true;
        Ok(())
    }

    pub(crate) fn draw(
        &mut self,
        scene: &Scene,
        background_appearance: WindowBackgroundAppearance,
    ) -> Result<()> {
        if self.skip_draws {
            // skip drawing this frame, we just recovered from a device lost event
            // and so likely do not have the textures anymore that are required for drawing
            return Ok(());
        }
        self.render(scene, background_appearance)?;
        self.present()
    }

    /// Records and submits one frame without presenting it.
    ///
    /// Returns the back buffer index the frame went into, which
    /// [`render_to_image`](Self::render_to_image) reads back before the next
    /// `Present` rotates the chain.
    fn render(
        &mut self,
        scene: &Scene,
        background_appearance: WindowBackgroundAppearance,
    ) -> Result<usize> {
        // Every tile the scene samples has to be in its texture before the frame
        // is recorded, so the copies queued while the scene was built run first.
        self.atlas.flush()?;
        let state = self.state.as_mut().context("renderer state missing")?;
        state.ensure_descriptor_region(descriptor_region_for(scene))?;
        let required_upload = required_upload_bytes(scene);
        let back_buffer = state.begin_frame(required_upload)?;
        let slot_base = back_buffer as u32 * state.descriptor_region;
        let slot_end = slot_base + state.descriptor_region;

        let RendererState {
            devices,
            resources,
            pipelines,
            descriptors,
            frames,
            ..
        } = state;
        let frame = frames
            .get_mut(back_buffer)
            .context("the back buffer has no frame slot")?;
        let list = &frame.list;

        let descriptor_heaps = [Some(descriptors.heap().clone())];
        // The path rasterization pass binds a texture table it never samples, so
        // the first slot of the region describes the target it clears.
        views::create_texture_view(
            &devices.device,
            resources.path_target_resource(),
            RENDER_TARGET_FORMAT,
            descriptors.cpu(slot_base),
        );

        let params = GlobalParams {
            gamma_ratios: self.font_rendering_params.gamma_ratios,
            viewport_size: [resources.viewport().Width, resources.viewport().Height],
            grayscale_enhanced_contrast: self.font_rendering_params.grayscale_enhanced_contrast,
            subpixel_enhanced_contrast: self.font_rendering_params.subpixel_enhanced_contrast,
            is_bgr: self.font_rendering_params.is_bgr as u32,
            _pad: [0; 3],
        };
        let params_offset = frame
            .upload
            .write(upload::as_bytes(std::slice::from_ref(&params)))?;
        let params_va = frame.upload.gpu_va(params_offset);

        // Setting a descriptor heap invalidates the bound root signature, so the
        // signature is set after the heap every frame.
        // SAFETY: both calls only record state, and the heap and signature both
        // outlive the submitted command list because the renderer holds them.
        unsafe {
            list.SetDescriptorHeaps(&descriptor_heaps);
            list.SetGraphicsRootSignature(pipelines.root_signature());
        }

        let mut context = FrameContext {
            device: &devices.device,
            list,
            heap: descriptors,
            resources,
            upload: &mut frame.upload,
            params: params_va,
            back_buffer,
            slot_base,
            slot_end,
            next_slot: slot_base + 1,
        };
        context.begin_targets(match background_appearance {
            WindowBackgroundAppearance::Opaque => [1.0; 4],
            _ => [0.0; 4],
        });

        // Shadows, quads, and underlines sample no texture, so they bind the
        // slot that already describes the path resolve target.
        let placeholder = context.slot_base;
        for batch in scene.batches() {
            match batch {
                PrimitiveBatch::Shadows(range) => context.draw_instances(
                    pipelines.shadow(),
                    &scene.shadows[range],
                    placeholder,
                    4,
                    D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
                ),
                PrimitiveBatch::Quads(range) => context.draw_instances(
                    pipelines.quad(),
                    &scene.quads[range],
                    placeholder,
                    4,
                    D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
                ),
                PrimitiveBatch::Paths(range) => {
                    context.draw_paths(pipelines, &scene.paths[range])
                }
                PrimitiveBatch::Underlines(range) => context.draw_instances(
                    pipelines.underline(),
                    &scene.underlines[range],
                    placeholder,
                    4,
                    D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
                ),
                PrimitiveBatch::MonochromeSprites { texture_id, range } => context.draw_sprites(
                    pipelines.monochrome_sprites(),
                    &self.atlas,
                    texture_id,
                    &scene.monochrome_sprites[range],
                ),
                PrimitiveBatch::SubpixelSprites { texture_id, range } => context.draw_subpixels(
                    pipelines.subpixel_sprites(),
                    &self.atlas,
                    texture_id,
                    &scene.subpixel_sprites[range],
                ),
                PrimitiveBatch::PolychromeSprites { texture_id, range } => context.draw_sprites(
                    pipelines.polychrome_sprites(),
                    &self.atlas,
                    texture_id,
                    &scene.polychrome_sprites[range],
                ),
                PrimitiveBatch::Surfaces(range) => {
                    context.draw_surfaces(&scene.surfaces[range]);
                    Ok(())
                }
            }
            .with_context(|| {
                format!(
                    "scene too large:\
                    {} paths, {} shadows, {} quads, {} underlines, {} mono, {} subpixel, {} poly, {} surfaces",
                    scene.paths.len(),
                    scene.shadows.len(),
                    scene.quads.len(),
                    scene.underlines.len(),
                    scene.monochrome_sprites.len(),
                    scene.subpixel_sprites.len(),
                    scene.polychrome_sprites.len(),
                    scene.surfaces.len(),
                )
            })?;
        }
        context.end_targets();

        // SAFETY: every recorded draw refers to a resource the renderer still
        // owns, and closing a list that was opened by `begin_frame` is the
        // matching half of that call.
        unsafe { list.Close() }.context("Closing the Direct3D 12 command list")?;
        // SAFETY: the list was just closed, so it is ready to be submitted once.
        unsafe {
            devices
                .queue
                .ExecuteCommandLists(&[Some(list.cast::<ID3D12CommandList>()?)]);
        }
        frames[back_buffer].pending = Some(
            devices
                .fence
                .signal(&devices.queue)
                .context("Signalling the frame fence")?,
        );
        Ok(back_buffer)
    }

    fn present(&mut self) -> Result<()> {
        let state = self.state.as_ref().context("renderer state missing")?;
        // SAFETY: presenting only rotates the swap chain; the renderer keeps the
        // frame fence that orders the next write behind this submission.
        let result = unsafe { state.resources.swap_chain().Present(0, DXGI_PRESENT(0)) };
        result.ok().context("Presenting swap chain failed")
    }

    /// Renders `scene` into the back buffer, copies it into a readback buffer,
    /// and converts BGRA to RGBA.
    ///
    /// The macOS headless path goes through the Metal renderer; this is the
    /// Windows analogue, and like [`directx_renderer`](crate::d3d11) it never
    /// presents, so a window need not be visible.
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn render_to_image(
        &mut self,
        scene: &Scene,
        background_appearance: WindowBackgroundAppearance,
    ) -> Result<image::RgbaImage> {
        anyhow::ensure!(
            !self.skip_draws,
            "render_to_image unavailable while recovering from a lost device"
        );
        let back_buffer = self.render(scene, background_appearance)?;
        let state = self.state.as_mut().context("renderer state missing")?;
        let (width, height) = state.resources.size();
        let mut pixels = readback::read_back(
            &state.devices,
            state
                .frames
                .get_mut(back_buffer)
                .context("the back buffer has no frame slot")?,
            &mut state.resources,
            back_buffer,
            width,
            height,
        )?;
        // The back buffer is BGRA; image::RgbaImage expects RGBA.
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        image::RgbaImage::from_raw(width, height, pixels)
            .context("Failed to build RgbaImage from the readback buffer")
    }

    /// Resizes the render targets, requesting device recovery if the resize
    /// fails.
    pub(crate) fn resize(&mut self, new_size: Size<DevicePixels>) {
        if let Err(error) = self.try_resize(new_size) {
            log::error!("Failed to resize renderer, invalidating devices: {error}");
            // The vsync thread must recreate the devices because the window lost its render target.
            self.invalidate_devices.store(true, Ordering::Release);
        }
    }

    fn try_resize(&mut self, new_size: Size<DevicePixels>) -> Result<()> {
        let width = new_size.width.0.max(1) as u32;
        let height = new_size.height.0.max(1) as u32;
        if self.width == width && self.height == height {
            return Ok(());
        }

        let state = self.state.as_mut().context("renderer state missing")?;
        state.drain_frames()?;
        state
            .resources
            .recreate_after_resize(&state.devices, width, height)?;
        self.width = width;
        self.height = height;
        Ok(())
    }

    pub(crate) fn gpu_specs(&self) -> Result<GpuSpecs> {
        let state = self.state.as_ref().context("renderer state missing")?;
        crate::dxgi::gpu_specs(&state.devices.adapter)
    }

    pub(crate) fn mark_drawable(&mut self) {
        self.skip_draws = false;
    }
}

impl RendererState {
    fn new(
        devices: &DirectX12Devices,
        hwnd: HWND,
        width: u32,
        height: u32,
        disable_direct_composition: bool,
    ) -> Result<Self> {
        let resources =
            DirectX12Resources::new(devices, hwnd, width, height, disable_direct_composition)?;
        let pipelines = DirectX12Pipelines::new(&devices.device)?;
        let descriptor_region = INITIAL_DESCRIPTOR_REGION;
        let descriptors = DescriptorHeap::new(
            &devices.device,
            D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            descriptor_region * BUFFER_COUNT as u32,
            true,
        )
        .context("Creating the shader-visible descriptor heap")?;
        let frames = (0..BUFFER_COUNT)
            .map(|_| Frame::new(&devices.device))
            .collect::<Result<Vec<_>>>()?;
        let composition = if disable_direct_composition {
            None
        } else {
            let dxgi_device: IDXGIDevice = devices
                .device
                .cast()
                .context("Creating the DXGI device for DirectComposition")?;
            let composition =
                DirectComposition::new(&dxgi_device, hwnd).context("Creating DirectComposition")?;
            composition
                .set_swap_chain(resources.swap_chain())
                .context("Setting swap chain for DirectComposition")?;
            Some(composition)
        };

        Ok(Self {
            devices: devices.clone(),
            composition,
            resources,
            pipelines,
            descriptors,
            descriptor_region,
            frames,
        })
    }

    /// Waits until every submitted frame has finished on the GPU.
    fn drain_frames(&mut self) -> Result<()> {
        for frame in &mut self.frames {
            if let Some(pending) = frame.pending.take() {
                self.devices.fence.wait(pending)?;
            }
        }
        Ok(())
    }

    /// Grows the shader-visible heap until one frame's draws fit in a region.
    ///
    /// Replacing the heap is safe at this point: the frame whose region is about
    /// to be written has already had its fence waited on by `begin_frame`, and a
    /// command list keeps the heap it bound alive until it has finished, so the
    /// frames still in flight keep reading valid descriptors from the old one.
    fn ensure_descriptor_region(&mut self, region: u32) -> Result<()> {
        if region <= self.descriptor_region {
            return Ok(());
        }
        self.descriptors = DescriptorHeap::new(
            &self.devices.device,
            D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            region * BUFFER_COUNT as u32,
            true,
        )
        .context("Growing the shader-visible descriptor heap")?;
        self.descriptor_region = region;
        Ok(())
    }

    /// Waits for the frame that owns `back_buffer` and reopens its list.
    fn begin_frame(&mut self, required_upload: u64) -> Result<usize> {
        let back_buffer = self.resources.back_buffer_index().min(BUFFER_COUNT - 1);
        let fence = self.devices.fence.clone();
        let frame = self
            .frames
            .get_mut(back_buffer)
            .context("the back buffer has no frame slot")?;
        if let Some(pending) = frame.pending.take() {
            fence.wait(pending)?;
        }
        frame.ensure_upload_capacity(&self.devices.device, required_upload)?;
        frame.upload.reset();
        // SAFETY: the fence wait above proved the GPU finished reading
        // everything this allocator's previous submission recorded.
        unsafe { frame.allocator.Reset() }.context("Resetting the command allocator")?;
        // SAFETY: the allocator is free, and no pipeline state is inherited, so
        // the list starts from the default state.
        unsafe { frame.list.Reset(&frame.allocator, None) }
            .context("Resetting the command list")?;
        Ok(back_buffer)
    }
}
