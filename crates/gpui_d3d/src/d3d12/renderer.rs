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
    AtlasTextureId, DevicePixels, GpuSpecs, PaintSurface, Path, PlatformAtlas, PrimitiveBatch,
    ScaledPixels, Scene, Size, WindowBackgroundAppearance,
};
use windows::Win32::{
    Foundation::HWND,
    Graphics::{
        Direct3D::{
            D3D_PRIMITIVE_TOPOLOGY, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
            D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
        },
        Direct3D12::{
            D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_RENDER_TARGET,
            D3D12_RESOURCE_STATE_RESOLVE_DEST, D3D12_RESOURCE_STATE_RESOLVE_SOURCE,
            ID3D12CommandList, ID3D12DescriptorHeap, ID3D12Device, ID3D12GraphicsCommandList,
        },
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
    pipelines::{
        ATLAS_TEXTURE_SLOT, DESCRIPTOR_SLOT_COUNT, DirectX12Pipelines, GLOBAL_PARAMS_PARAMETER,
        GlobalParams, INSTANCE_PARAMETER, PATH_TEXTURE_SLOT, PipelineState, TEXTURE_PARAMETER,
    },
    resources::{BUFFER_COUNT, DirectX12Resources, RENDER_TARGET_FORMAT},
    upload::{self, UploadBuffer},
    views,
};
use crate::{
    FontRenderingParams,
    composition::DirectComposition,
    descriptors::DescriptorHeap,
    device_lost::try_to_recover_from_device_lost,
    instances::{PathRasterizationSprite, PathSprite},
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

struct RendererState {
    devices: DirectX12Devices,
    composition: Option<DirectComposition>,
    resources: DirectX12Resources,
    pipelines: DirectX12Pipelines,
    descriptors: DescriptorHeap,
    descriptor_heaps: [Option<ID3D12DescriptorHeap>; 1],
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
        let required_upload = required_upload_bytes(scene);
        let back_buffer = state.begin_frame(required_upload)?;

        let RendererState {
            devices,
            resources,
            pipelines,
            descriptors,
            descriptor_heaps,
            frames,
            ..
        } = state;
        let frame = frames
            .get_mut(back_buffer)
            .context("the back buffer has no frame slot")?;
        let list = &frame.list;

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
            list.SetDescriptorHeaps(descriptor_heaps);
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
        };
        context.begin_targets(match background_appearance {
            WindowBackgroundAppearance::Opaque => [1.0; 4],
            _ => [0.0; 4],
        });

        for batch in scene.batches() {
            match batch {
                PrimitiveBatch::Shadows(range) => context.draw_instances(
                    pipelines.shadow(),
                    &scene.shadows[range],
                    ATLAS_TEXTURE_SLOT,
                    4,
                    D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
                ),
                PrimitiveBatch::Quads(range) => context.draw_instances(
                    pipelines.quad(),
                    &scene.quads[range],
                    ATLAS_TEXTURE_SLOT,
                    4,
                    D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
                ),
                PrimitiveBatch::Paths(range) => {
                    context.draw_paths(pipelines, &scene.paths[range])
                }
                PrimitiveBatch::Underlines(range) => context.draw_instances(
                    pipelines.underline(),
                    &scene.underlines[range],
                    ATLAS_TEXTURE_SLOT,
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
        state
            .resources
            .write_path_target_view(&state.devices.device, &state.descriptors);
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
        let descriptors = DescriptorHeap::new(
            &devices.device,
            D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            DESCRIPTOR_SLOT_COUNT,
            true,
        )
        .context("Creating the shader-visible descriptor heap")?;
        // The atlas slot starts out describing the path resolve target so that a
        // batch which never samples a texture still binds a valid descriptor.
        views::create_texture_view(
            &devices.device,
            resources.path_target_resource(),
            RENDER_TARGET_FORMAT,
            descriptors.cpu(ATLAS_TEXTURE_SLOT),
        );
        resources.write_path_target_view(&devices.device, &descriptors);
        let descriptor_heaps = [Some(descriptors.heap().clone())];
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
            descriptor_heaps,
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

/// The recording state of one frame, borrowed from the renderer for its duration.
struct FrameContext<'a> {
    device: &'a ID3D12Device,
    list: &'a ID3D12GraphicsCommandList,
    heap: &'a DescriptorHeap,
    resources: &'a mut DirectX12Resources,
    upload: &'a mut UploadBuffer,
    params: u64,
    back_buffer: usize,
}

impl FrameContext<'_> {
    /// Binds the back buffer, clears it, and sets the viewport.
    fn begin_targets(&mut self, clear_color: [f32; 4]) {
        let view = self.resources.render_target_view(self.back_buffer);
        if let Some(target) = self.resources.render_target(self.back_buffer) {
            target.transition(self.list, D3D12_RESOURCE_STATE_RENDER_TARGET);
        }
        // SAFETY: the view belongs to the back buffer bound just above, the
        // clear rect is omitted to mean the whole target, and the viewport
        // matches the target size.
        unsafe {
            self.list.ClearRenderTargetView(view, &clear_color, None);
            self.list.OMSetRenderTargets(1, Some(&view), false, None);
            self.list.RSSetViewports(&[self.resources.viewport()]);
        }
    }

    /// Moves the back buffer back into the state `Present` expects.
    fn end_targets(&mut self) {
        if let Some(target) = self.resources.render_target(self.back_buffer) {
            target.transition(self.list, D3D12_RESOURCE_STATE_PRESENT);
        }
    }

    fn bind_back_buffer(&mut self) {
        let view = self.resources.render_target_view(self.back_buffer);
        // SAFETY: the view belongs to the back buffer, which the frame keeps in
        // the render target state until `end_targets`.
        unsafe { self.list.OMSetRenderTargets(1, Some(&view), false, None) };
    }

    fn draw_instances<T>(
        &mut self,
        pipeline: &PipelineState<T>,
        instances: &[T],
        texture_slot: u32,
        vertex_count: u32,
        topology: D3D_PRIMITIVE_TOPOLOGY,
    ) -> Result<()> {
        if instances.is_empty() {
            return Ok(());
        }
        let offset = self
            .upload
            .write_aligned(upload::as_bytes(instances), u64::from(pipeline.stride()))
            .with_context(|| format!("uploading the {} batch", pipeline.label()))?;
        views::create_structured_buffer_view(
            self.device,
            self.upload.resource(),
            offset,
            instances.len() as u32,
            pipeline.stride(),
            self.heap.cpu(pipeline.slot()),
        );
        self.draw_with_view(
            pipeline,
            texture_slot,
            instances.len() as u32,
            vertex_count,
            topology,
        );
        Ok(())
    }

    fn draw_with_view<T>(
        &mut self,
        pipeline: &PipelineState<T>,
        texture_slot: u32,
        instance_count: u32,
        vertex_count: u32,
        topology: D3D_PRIMITIVE_TOPOLOGY,
    ) {
        // SAFETY: every descriptor table names a slot of the shader-visible heap
        // bound for this frame, and `params` points into the frame's upload
        // buffer, which stays alive until the frame has been submitted.
        unsafe {
            self.list.SetPipelineState(pipeline.pipeline_state());
            self.list
                .SetGraphicsRootConstantBufferView(GLOBAL_PARAMS_PARAMETER, self.params);
            self.list
                .SetGraphicsRootDescriptorTable(TEXTURE_PARAMETER, self.heap.gpu(texture_slot));
            self.list
                .SetGraphicsRootDescriptorTable(INSTANCE_PARAMETER, self.heap.gpu(pipeline.slot()));
            self.list.IASetPrimitiveTopology(topology);
            self.list.RSSetViewports(&[self.resources.viewport()]);
            self.list.DrawInstanced(vertex_count, instance_count, 0, 0);
        }
    }

    /// Rasterizes every path of one batch into the multisampled target, resolves
    /// it, and composites the result onto the back buffer.
    ///
    /// The two passes exist because path coverage has to be accumulated before
    /// it is blended: a batch of overlapping paths in the same draw order may
    /// not be composited one by one.
    fn draw_paths(
        &mut self,
        pipelines: &DirectX12Pipelines,
        paths: &[Path<ScaledPixels>],
    ) -> Result<()> {
        let Some(first_path) = paths.first() else {
            return Ok(());
        };
        let vertices = paths
            .iter()
            .flat_map(|path| {
                path.vertices
                    .iter()
                    .map(move |vertex| PathRasterizationSprite {
                        xy_position: vertex.xy_position,
                        st_position: vertex.st_position,
                        color: path.color,
                        bounds: path.clipped_bounds(),
                    })
            })
            .collect::<Vec<_>>();

        let view = self.resources.path_target_view();
        self.resources
            .path_target_msaa()
            .transition(self.list, D3D12_RESOURCE_STATE_RENDER_TARGET);
        // SAFETY: the multisampled target is in the render target state and its
        // view was created with the matching sample count.
        unsafe {
            self.list.ClearRenderTargetView(view, &[0.0; 4], None);
            self.list.OMSetRenderTargets(1, Some(&view), false, None);
        }
        self.draw_instances(
            pipelines.path_rasterization(),
            &vertices,
            ATLAS_TEXTURE_SLOT,
            1,
            D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
        )?;

        self.resources
            .path_target_msaa()
            .transition(self.list, D3D12_RESOURCE_STATE_RESOLVE_SOURCE);
        self.resources
            .path_target()
            .transition(self.list, D3D12_RESOURCE_STATE_RESOLVE_DEST);
        // SAFETY: both targets came from the same description, which is the
        // requirement for a resolve, and the states above match the barrier
        // contract for it.
        unsafe {
            self.list.ResolveSubresource(
                self.resources.path_target_resource(),
                0,
                self.resources.path_target_msaa_resource(),
                0,
                RENDER_TARGET_FORMAT,
            );
        }
        self.resources
            .path_target_msaa()
            .transition(self.list, D3D12_RESOURCE_STATE_RENDER_TARGET);
        self.resources
            .path_target()
            .transition(self.list, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);

        self.bind_back_buffer();
        // When copying paths from the resolve target to the drawable, each pixel
        // must only be copied once in case of transparent paths. Paths with the
        // same draw order have disjoint bounds, so each bounds is copied on its
        // own; a batch that mixes draw orders uses one spanning rect.
        let sprites = if paths
            .last()
            .is_some_and(|path| path.order == first_path.order)
        {
            paths
                .iter()
                .map(|path| PathSprite {
                    bounds: path.clipped_bounds(),
                })
                .collect::<Vec<_>>()
        } else {
            let mut bounds = first_path.clipped_bounds();
            for path in paths.iter().skip(1) {
                bounds = bounds.union(&path.clipped_bounds());
            }
            vec![PathSprite { bounds }]
        };
        self.draw_instances(
            pipelines.path_sprite(),
            &sprites,
            PATH_TEXTURE_SLOT,
            4,
            D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
        )
    }

    fn draw_sprites<T>(
        &mut self,
        pipeline: &PipelineState<T>,
        atlas: &DirectX12Atlas,
        texture_id: AtlasTextureId,
        sprites: &[T],
    ) -> Result<()> {
        if sprites.is_empty() {
            return Ok(());
        }
        let Some((texture, format)) = atlas.get_texture(texture_id) else {
            // A cached view can still replay a paint whose image is gone, and a
            // scene that references it must be skipped rather than drawn.
            return Ok(());
        };
        views::create_texture_view(
            self.device,
            &texture,
            format,
            self.heap.cpu(ATLAS_TEXTURE_SLOT),
        );
        self.bind_back_buffer();
        self.draw_instances(
            pipeline,
            sprites,
            ATLAS_TEXTURE_SLOT,
            4,
            D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
        )
    }

    fn draw_subpixels<T>(
        &mut self,
        pipeline: &PipelineState<T>,
        atlas: &DirectX12Atlas,
        texture_id: AtlasTextureId,
        sprites: &[T],
    ) -> Result<()> {
        if sprites.is_empty() {
            return Ok(());
        }
        let Some((texture, format)) = atlas.get_texture(texture_id) else {
            return Ok(());
        };
        views::create_texture_view(
            self.device,
            &texture,
            format,
            self.heap.cpu(ATLAS_TEXTURE_SLOT),
        );
        // ClearType glyphs read their per-channel coverage from `SV_Target1`,
        // which a dual-source blend takes as a second blend input rather than as
        // a second render target, so only the back buffer is bound here.
        self.bind_back_buffer();
        self.draw_instances(
            pipeline,
            sprites,
            ATLAS_TEXTURE_SLOT,
            4,
            D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
        )
    }

    fn draw_surfaces(&mut self, _surfaces: &[PaintSurface]) {}
}
