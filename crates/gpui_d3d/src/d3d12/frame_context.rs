//! The recording half of the Direct3D 12 renderer.
//!
//! A frame is recorded in one pass that binds the back buffer, uploads each
//! batch's instances, and records the draws that read them. Direct3D 12 resolves
//! descriptor tables and resource states when the command list runs rather than
//! when it is recorded, so the slot a descriptor lands in and the state each
//! target is left in are both decided here.

use anyhow::{Context as _, Result};
use gpui::{AtlasTextureId, PaintSurface, Path, ScaledPixels};
use windows::Win32::Graphics::{
    Direct3D::{
        D3D_PRIMITIVE_TOPOLOGY, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
        D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
    },
    Direct3D12::{
        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_PRESENT,
        D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_RESOLVE_DEST,
        D3D12_RESOURCE_STATE_RESOLVE_SOURCE, ID3D12Device, ID3D12GraphicsCommandList,
    },
};

use super::{
    atlas::DirectX12Atlas,
    pipelines::{
        DirectX12Pipelines, GLOBAL_PARAMS_PARAMETER, INSTANCE_PARAMETER, PipelineState,
        TEXTURE_PARAMETER,
    },
    resources::{DirectX12Resources, RENDER_TARGET_FORMAT},
    upload::{self, UploadBuffer},
    views,
};
use crate::{
    descriptors::DescriptorHeap,
    instances::{PathRasterizationSprite, PathSprite},
};

/// The recording state of one frame, borrowed from the renderer for its duration.
pub(super) struct FrameContext<'a> {
    pub(super) device: &'a ID3D12Device,
    pub(super) list: &'a ID3D12GraphicsCommandList,
    pub(super) heap: &'a DescriptorHeap,
    pub(super) resources: &'a mut DirectX12Resources,
    pub(super) upload: &'a mut UploadBuffer,
    pub(super) params: u64,
    pub(super) back_buffer: usize,
    /// The first descriptor slot this frame owns; it holds the placeholder the
    /// path rasterization pass binds.
    pub(super) slot_base: u32,
    /// One past the last slot this frame owns.
    pub(super) slot_end: u32,
    /// The first slot this frame has not written yet.
    pub(super) next_slot: u32,
}

impl FrameContext<'_> {
    /// Reserves `count` descriptors this frame has not written yet.
    ///
    /// A root descriptor table names heap memory rather than the descriptor that
    /// was there when the draw was recorded, so the GPU reads whatever the slot
    /// holds once the whole list runs: a slot therefore belongs to one draw, and
    /// reusing it would leave every earlier draw reading the later descriptor.
    fn allocate(&mut self, count: u32) -> Result<u32> {
        let start = self.next_slot;
        let end = start + count;
        anyhow::ensure!(
            end <= self.slot_end,
            "the frame needs more descriptors than the {} its region holds",
            self.slot_end - self.slot_base,
        );
        self.next_slot = end;
        Ok(start)
    }

    /// Binds the back buffer, clears it, and sets the viewport.
    pub(super) fn begin_targets(&mut self, clear_color: [f32; 4]) {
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
    pub(super) fn end_targets(&mut self) {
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

    pub(super) fn draw_instances<T>(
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
        let instance_slot = self.allocate(1)?;
        views::create_structured_buffer_view(
            self.device,
            self.upload.resource(),
            offset,
            instances.len() as u32,
            pipeline.stride(),
            self.heap.cpu(instance_slot),
        );
        self.draw_with_view(
            pipeline,
            texture_slot,
            instance_slot,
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
        instance_slot: u32,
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
                .SetGraphicsRootDescriptorTable(INSTANCE_PARAMETER, self.heap.gpu(instance_slot));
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
    pub(super) fn draw_paths(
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
            self.slot_base,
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
        let texture_slot = self.allocate(1)?;
        views::create_texture_view(
            self.device,
            self.resources.path_target_resource(),
            RENDER_TARGET_FORMAT,
            self.heap.cpu(texture_slot),
        );
        self.draw_instances(
            pipelines.path_sprite(),
            &sprites,
            texture_slot,
            4,
            D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
        )
    }

    pub(super) fn draw_sprites<T>(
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
        let texture_slot = self.allocate(1)?;
        views::create_texture_view(self.device, &texture, format, self.heap.cpu(texture_slot));
        self.bind_back_buffer();
        self.draw_instances(
            pipeline,
            sprites,
            texture_slot,
            4,
            D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
        )
    }

    pub(super) fn draw_subpixels<T>(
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
        let texture_slot = self.allocate(1)?;
        views::create_texture_view(self.device, &texture, format, self.heap.cpu(texture_slot));
        // ClearType glyphs read their per-channel coverage from `SV_Target1`,
        // which a dual-source blend takes as a second blend input rather than as
        // a second render target, so only the back buffer is bound here.
        self.bind_back_buffer();
        self.draw_instances(
            pipeline,
            sprites,
            texture_slot,
            4,
            D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
        )
    }

    pub(super) fn draw_surfaces(&mut self, _surfaces: &[PaintSurface]) {}
}
