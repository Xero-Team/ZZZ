//! Reading a drawn frame back into CPU memory.
//!
//! Only the headless Windows path needs this, and Direct3D 12 has no update or
//! read-back shortcut: the back buffer is copied into a readback-heap buffer
//! with a texture copy, and the copy is waited on before the mapping is read.

use anyhow::{Context as _, Result};
use windows::Win32::Graphics::Direct3D12::{
    D3D12_BOX, D3D12_CPU_PAGE_PROPERTY_UNKNOWN, D3D12_HEAP_FLAG_NONE, D3D12_HEAP_PROPERTIES,
    D3D12_HEAP_TYPE_READBACK, D3D12_MEMORY_POOL_UNKNOWN, D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    D3D12_RANGE, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE,
    D3D12_RESOURCE_STATE_PRESENT, D3D12_TEXTURE_COPY_LOCATION, D3D12_TEXTURE_COPY_LOCATION_0,
    D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT, D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
    ID3D12CommandList, ID3D12Resource,
};
use windows::core::Interface as _;

use super::{device::DirectX12Devices, frame::Frame, resources::DirectX12Resources, upload};

/// Copies the drawn back buffer into a readback buffer and returns its tightly
/// packed rows.
pub(crate) fn read_back(
    devices: &DirectX12Devices,
    frame: &mut Frame,
    resources: &mut DirectX12Resources,
    back_buffer: usize,
    width: u32,
    height: u32,
) -> Result<Vec<u8>> {
    if let Some(pending) = frame.pending.take() {
        devices.fence.wait(pending)?;
    }
    // The frame that drew into this slot has finished, so its allocator is free
    // and the list can be reopened for the copy.
    // SAFETY: the fence wait above proved the GPU finished reading everything
    // the previous submission of this allocator recorded.
    unsafe { frame.allocator.Reset() }.context("Resetting the readback command allocator")?;
    // SAFETY: the allocator is free and no pipeline state is inherited.
    unsafe { frame.list.Reset(&frame.allocator, None) }.context("Resetting the readback list")?;

    let target = resources
        .render_target(back_buffer)
        .context("missing render target")?;
    // SAFETY: `GetDesc` only copies the resource's description into the value
    // it returns.
    let description = unsafe { target.resource().GetDesc() };
    let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
    let mut row_count = 0;
    let mut row_size = 0;
    let mut total_bytes = 0;
    // SAFETY: `GetCopyableFootprints` writes the layout of the single
    // subresource described by `description` into the out parameters.
    unsafe {
        devices.device.GetCopyableFootprints(
            &description,
            0,
            1,
            0,
            Some(&mut footprint),
            Some(&mut row_count),
            Some(&mut row_size),
            Some(&mut total_bytes),
        );
    }

    let readback = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_READBACK,
        CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_UNKNOWN,
        MemoryPoolPreference: D3D12_MEMORY_POOL_UNKNOWN,
        CreationNodeMask: 0,
        VisibleNodeMask: 0,
    };
    let buffer_description = upload::buffer_description(total_bytes);
    let mut created = None;
    // SAFETY: a readback buffer is created in the COPY_DEST state, which is
    // where the copy below leaves it.
    unsafe {
        devices.device.CreateCommittedResource(
            &readback,
            D3D12_HEAP_FLAG_NONE,
            &buffer_description,
            D3D12_RESOURCE_STATE_COPY_DEST,
            None,
            &mut created,
        )
    }
    .context("Creating the readback buffer")?;
    let buffer: ID3D12Resource = created.context("Direct3D returned no readback buffer")?;

    target.transition(&frame.list, D3D12_RESOURCE_STATE_COPY_SOURCE);
    // SAFETY: the source box covers the whole subresource, the destination
    // footprint was sized for exactly that subresource, and both refer to
    // resources that stay alive until the copy completes.
    unsafe {
        let destination = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(buffer.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: footprint,
            },
        };
        let source = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(target.resource().clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: 0,
            },
        };
        frame.list.CopyTextureRegion(
            &destination,
            0,
            0,
            0,
            &source,
            Some(&D3D12_BOX {
                left: 0,
                top: 0,
                front: 0,
                right: width,
                bottom: height,
                back: 1,
            }),
        );
    }
    target.transition(&frame.list, D3D12_RESOURCE_STATE_PRESENT);
    // SAFETY: the list was reopened above and the copy is the only work in it.
    unsafe { frame.list.Close() }.context("Closing the readback command list")?;
    // SAFETY: the list was just closed and is submitted once.
    unsafe {
        devices
            .queue
            .ExecuteCommandLists(&[Some(frame.list.cast::<ID3D12CommandList>()?)]);
    }
    let value = devices.fence.signal(&devices.queue)?;
    devices.fence.wait(value)?;

    let mut mapped = std::ptr::null_mut();
    // SAFETY: the fence wait above proved the copy finished, and a readback
    // buffer may be mapped at any offset.
    unsafe {
        buffer.Map(
            0,
            Some(&D3D12_RANGE { Begin: 0, End: 0 }),
            Some(&mut mapped),
        )
    }
    .context("Mapping the readback buffer")?;
    let row_bytes = width as usize * 4;
    let mut pixels = vec![0u8; row_bytes * height as usize];
    let pitch = footprint.Footprint.RowPitch as usize;
    // SAFETY: the mapping covers `total_bytes`, which is at least `pitch * rows`
    // for the copied subresource, and `row_bytes` never exceeds the pitch
    // because it is the tight width of the same rows. `pixels` is a fresh
    // allocation, so the two ranges cannot overlap.
    unsafe {
        let source = mapped.cast::<u8>();
        for row in 0..row_count as usize {
            std::ptr::copy_nonoverlapping(
                source.add(row * pitch),
                pixels.as_mut_ptr().add(row * row_bytes),
                row_bytes.min(row_size as usize),
            );
        }
        buffer.Unmap(0, None);
    }
    Ok(pixels)
}
