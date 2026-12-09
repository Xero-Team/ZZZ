//! The mapped upload-heap buffer the Direct3D 12 backend suballocates from.
//!
//! Direct3D 12 has no dynamic buffer: structured and constant data has to sit
//! in memory the GPU reads, and the cheapest place for data that changes every
//! frame is a permanently mapped UPLOAD-heap buffer. Nothing is ever read back
//! from it, so it needs no state transitions, only the fence the frame already
//! waits on before the buffer is written again.

use std::ptr::NonNull;

use anyhow::{Context as _, Result};
use windows::Win32::Graphics::{
    Direct3D12::{
        D3D12_CPU_PAGE_PROPERTY_UNKNOWN, D3D12_HEAP_FLAG_NONE, D3D12_HEAP_PROPERTIES,
        D3D12_HEAP_TYPE_UPLOAD, D3D12_MEMORY_POOL_UNKNOWN, D3D12_RESOURCE_DESC,
        D3D12_RESOURCE_DIMENSION_BUFFER, D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_GENERIC_READ, D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ID3D12Device,
        ID3D12Resource,
    },
    Dxgi::Common::{DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC},
};

/// The alignment every slice of an upload buffer starts at.
///
/// Constant buffers must start on a 256-byte boundary, and applying the same
/// rule to structured data keeps one offset rule instead of two.
pub(crate) const UPLOAD_ALIGNMENT: u64 = 256;

/// The slice of a packed record as the upload buffer sees it.
///
/// The renderer writes constants and instance arrays into an upload buffer, so
/// it needs the plain bytes of a `#[repr(C)]` value.
pub(crate) fn as_bytes<T>(values: &[T]) -> &[u8] {
    // SAFETY: the bytes of a `#[repr(C)]` value are its memory, and the slice is
    // derived from the slice it names.
    unsafe {
        std::slice::from_raw_parts(values.as_ptr().cast::<u8>(), std::mem::size_of_val(values))
    }
}

pub(crate) struct UploadBuffer {
    resource: ID3D12Resource,
    mapped: NonNull<u8>,
    capacity: u64,
    offset: u64,
}

impl UploadBuffer {
    pub(crate) fn new(device: &ID3D12Device, capacity: u64) -> Result<Self> {
        let (resource, mapped) = create_upload_buffer(device, capacity)?;
        Ok(Self {
            resource,
            mapped,
            capacity,
            offset: 0,
        })
    }

    /// Rewinds the allocation cursor once the frame that wrote into the buffer
    /// has finished on the GPU.
    pub(crate) fn reset(&mut self) {
        self.offset = 0;
    }

    pub(crate) fn capacity(&self) -> u64 {
        self.capacity
    }

    pub(crate) fn resource(&self) -> &ID3D12Resource {
        &self.resource
    }

    /// Claims `size` bytes starting at an `alignment` boundary.
    ///
    /// Fails when the slice does not fit; the caller either retries after a
    /// flush or grows the buffer, so a scene that outgrows its budget costs one
    /// reallocation rather than a truncated draw.
    pub(crate) fn reserve(&mut self, size: u64, alignment: u64) -> Result<u64> {
        let offset = self.offset.next_multiple_of(alignment);
        let end = offset + size;
        anyhow::ensure!(
            end <= self.capacity,
            "an upload buffer slice of {size} bytes does not fit in the {} bytes left",
            self.capacity.saturating_sub(offset),
        );
        self.offset = end;
        Ok(offset)
    }

    /// The mapping of `size` bytes at `offset`, which [`reserve`] returned.
    ///
    /// The bytes stay valid until the frame that records them has been waited
    /// on, which is what the caller's fence does before the next `reset`.
    pub(crate) fn region(&mut self, offset: u64, size: u64) -> &mut [u8] {
        // SAFETY: the mapping covers `capacity` bytes for as long as the
        // resource lives, and `reserve` checked that `offset + size` is inside
        // it. `&mut self` proves no other slice of this buffer is handed out.
        unsafe {
            std::slice::from_raw_parts_mut(self.mapped.as_ptr().add(offset as usize), size as usize)
        }
    }

    /// Copies `bytes` into the buffer and returns the offset it landed at.
    pub(crate) fn write(&mut self, bytes: &[u8]) -> Result<u64> {
        self.write_aligned(bytes, UPLOAD_ALIGNMENT)
    }

    /// Copies `bytes` into the buffer at an `alignment` boundary.
    ///
    /// A structured buffer view addresses its first *element*, so instance data
    /// has to start on an element boundary rather than the constant-buffer one.
    pub(crate) fn write_aligned(&mut self, bytes: &[u8], alignment: u64) -> Result<u64> {
        let size = bytes.len() as u64;
        let offset = self.reserve(size, alignment)?;
        self.region(offset, size).copy_from_slice(bytes);
        Ok(offset)
    }

    /// The GPU address of `offset` bytes into the buffer.
    pub(crate) fn gpu_va(&self, offset: u64) -> u64 {
        // SAFETY: `GetGPUVirtualAddress` only reports the address the runtime
        // assigned to the resource, which is valid for its lifetime.
        let base = unsafe { self.resource.GetGPUVirtualAddress() };
        base + offset
    }
}

// SAFETY: the only non-`Send` field is the mapping, which is an address inside
// GPU memory owned by `resource`. Moving the buffer to another thread moves no
// data the resource does not own, and the mapping is only ever read or written
// through `&mut self`.
unsafe impl Send for UploadBuffer {}

impl Drop for UploadBuffer {
    fn drop(&mut self) {
        // SAFETY: the buffer was mapped once in `create_upload_buffer` and is
        // unmapped once here; `None` records that the whole buffer is written,
        // which lets the driver release the mapping without a read-back.
        unsafe { self.resource.Unmap(0, None) };
    }
}

/// Creates an UPLOAD-heap buffer and keeps it mapped for its whole lifetime.
pub(crate) fn create_upload_buffer(
    device: &ID3D12Device,
    size: u64,
) -> Result<(ID3D12Resource, NonNull<u8>)> {
    let mut created: Option<ID3D12Resource> = None;
    // SAFETY: the descriptor is a plain aggregate describing a byte buffer, and
    // an UPLOAD-heap resource is created in the GENERIC_READ state every shader
    // can read without a barrier.
    unsafe {
        device.CreateCommittedResource(
            &upload_heap_properties(),
            D3D12_HEAP_FLAG_NONE,
            &buffer_description(size),
            D3D12_RESOURCE_STATE_GENERIC_READ,
            None,
            &mut created,
        )
    }
    .context("Creating a Direct3D 12 upload buffer")?;
    let resource = created.context("Direct3D returned no upload buffer")?;

    let mut mapped = std::ptr::null_mut();
    // SAFETY: the resource was created on an UPLOAD heap, which the runtime
    // requires to be mappable for its whole size, and no range is requested,
    // which asks for the entire buffer.
    unsafe { resource.Map(0, None, Some(&mut mapped)) }
        .context("Mapping a Direct3D 12 upload buffer")?;
    let mapped = NonNull::new(mapped.cast::<u8>())
        .context("Direct3D 12 returned an empty upload mapping")?;

    Ok((resource, mapped))
}

pub(crate) fn upload_heap_properties() -> D3D12_HEAP_PROPERTIES {
    D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_UPLOAD,
        CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_UNKNOWN,
        MemoryPoolPreference: D3D12_MEMORY_POOL_UNKNOWN,
        CreationNodeMask: 0,
        VisibleNodeMask: 0,
    }
}

pub(crate) fn buffer_description(size: u64) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Alignment: 0,
        Width: size,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_UNKNOWN,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_NONE,
    }
}
