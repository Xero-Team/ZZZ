//! The per-frame command slot the Direct3D 12 renderer records into.
//!
//! Each slot owns the allocator its list records into, the upload buffer its
//! draws suballocate from, and the fence value of the submission that last used
//! them. A slot is reused only after that value has signalled, which is what
//! lets recording run without ever writing into memory the GPU still reads.

use anyhow::{Context as _, Result};
use gpui::{PrimitiveBatch, Scene};
use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMMAND_LIST_TYPE_DIRECT, ID3D12CommandAllocator, ID3D12Device,
    ID3D12GraphicsCommandList, ID3D12PipelineState,
};

use super::upload::{self, UploadBuffer};
use crate::instances::PathRasterizationSprite;

/// The size the per-frame upload buffer starts at.
///
/// A frame of a large window with a lot of glyphs needs a few hundred kilobytes,
/// so this covers the common case without a reallocation; a bigger scene grows
/// the buffer between frames, when the previous frame has already finished.
const INITIAL_UPLOAD_BYTES: u64 = 4 * 1024 * 1024;

pub(crate) struct Frame {
    pub(crate) allocator: ID3D12CommandAllocator,
    pub(crate) list: ID3D12GraphicsCommandList,
    pub(crate) upload: UploadBuffer,
    /// The fence value of the submission this slot is waiting on.
    pub(crate) pending: Option<u64>,
}

impl Frame {
    pub(crate) fn new(device: &ID3D12Device) -> Result<Self> {
        // SAFETY: the allocator outlives the list that records into it.
        let allocator: ID3D12CommandAllocator =
            unsafe { device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT) }
                .context("Creating a Direct3D 12 command allocator")?;
        // SAFETY: the allocator outlives the list, no pipeline state is
        // inherited, and the list is closed immediately so the first
        // `Reset` has a closed list to reuse.
        let list: ID3D12GraphicsCommandList = unsafe {
            device.CreateCommandList(
                0,
                D3D12_COMMAND_LIST_TYPE_DIRECT,
                &allocator,
                None::<&ID3D12PipelineState>,
            )
        }
        .context("Creating a Direct3D 12 command list")?;
        // SAFETY: the list was just created and is closed before its first
        // `Reset` in the frame loop.
        unsafe { list.Close() }.context("Closing a fresh Direct3D 12 command list")?;
        Ok(Self {
            allocator,
            list,
            upload: UploadBuffer::new(device, INITIAL_UPLOAD_BYTES)?,
            pending: None,
        })
    }

    pub(crate) fn ensure_upload_capacity(
        &mut self,
        device: &ID3D12Device,
        required: u64,
    ) -> Result<()> {
        if self.upload.capacity() >= required {
            return Ok(());
        }
        let capacity = required.next_power_of_two();
        log::debug!(
            "Growing the frame upload buffer from {} to {} bytes",
            self.upload.capacity(),
            capacity
        );
        // The previous submission for this slot has completed, so nothing still
        // reads the buffer that is replaced here.
        self.upload = UploadBuffer::new(device, capacity)?;
        Ok(())
    }
}

/// The number of bytes a frame needs for its constant buffer and instances.
pub(crate) fn required_upload_bytes(scene: &Scene) -> u64 {
    let mut total = upload::UPLOAD_ALIGNMENT;
    let mut add = |bytes: usize| {
        let bytes = bytes as u64;
        total += bytes.next_multiple_of(upload::UPLOAD_ALIGNMENT);
    };
    for batch in scene.batches() {
        match batch {
            PrimitiveBatch::Shadows(range)
            | PrimitiveBatch::Quads(range)
            | PrimitiveBatch::Underlines(range) => {
                add(std::mem::size_of_val(&scene.shadows[range]))
            }
            PrimitiveBatch::Paths(range) => {
                let vertices: usize = scene.paths[range]
                    .iter()
                    .map(|path| path.vertices.len())
                    .sum();
                add(vertices * std::mem::size_of::<PathRasterizationSprite>());
            }
            PrimitiveBatch::MonochromeSprites { range, .. } => {
                add(std::mem::size_of_val(&scene.monochrome_sprites[range]))
            }
            PrimitiveBatch::SubpixelSprites { range, .. } => {
                add(std::mem::size_of_val(&scene.subpixel_sprites[range]))
            }
            PrimitiveBatch::PolychromeSprites { range, .. } => {
                add(std::mem::size_of_val(&scene.polychrome_sprites[range]))
            }
            PrimitiveBatch::Surfaces(_) => {}
        }
    }
    total
}
