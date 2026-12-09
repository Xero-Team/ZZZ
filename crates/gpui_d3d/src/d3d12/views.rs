//! The shader-resource views the Direct3D 12 renderer writes.
//!
//! The renderer describes two shapes of resource — a 2D texture and a slice of
//! the structured upload buffer — and every descriptor it creates goes into a
//! slot of the shader-visible heap bound for the frame being recorded.

use windows::Win32::Graphics::{
    Direct3D12::{
        D3D12_BUFFER_SRV, D3D12_BUFFER_SRV_FLAG_NONE, D3D12_CPU_DESCRIPTOR_HANDLE,
        D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING, D3D12_SHADER_RESOURCE_VIEW_DESC,
        D3D12_SHADER_RESOURCE_VIEW_DESC_0, D3D12_SRV_DIMENSION_BUFFER,
        D3D12_SRV_DIMENSION_TEXTURE2D, D3D12_TEX2D_SRV, ID3D12Device, ID3D12Resource,
    },
    Dxgi::Common::{DXGI_FORMAT, DXGI_FORMAT_UNKNOWN},
};

/// Writes a view that samples the whole of a single-mip 2D texture.
pub(crate) fn create_texture_view(
    device: &ID3D12Device,
    resource: &ID3D12Resource,
    format: DXGI_FORMAT,
    destination: D3D12_CPU_DESCRIPTOR_HANDLE,
) {
    let description = D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: format,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_SRV {
                MostDetailedMip: 0,
                MipLevels: 1,
                PlaneSlice: 0,
                ResourceMinLODClamp: 0.0,
            },
        },
    };
    // SAFETY: the description matches the resource's dimension and format, and
    // `destination` is a writable slot in a heap that outlives the view.
    unsafe { device.CreateShaderResourceView(resource, Some(&description), destination) };
}

/// Writes a view over `element_count` instances of `stride` bytes that start
/// `offset` bytes into a structured upload buffer.
///
/// The offset has to be a whole number of elements because a structured buffer
/// view addresses its first element rather than a byte position, and the upload
/// allocator keeps every slice alignment-driven, so this only fails to divide
/// when a caller passes a hand-built offset.
pub(crate) fn create_structured_buffer_view(
    device: &ID3D12Device,
    resource: &ID3D12Resource,
    offset: u64,
    element_count: u32,
    stride: u32,
    destination: D3D12_CPU_DESCRIPTOR_HANDLE,
) {
    debug_assert!(
        stride != 0 && offset % u64::from(stride) == 0,
        "a structured buffer view must start on an element boundary",
    );
    let description = D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: DXGI_FORMAT_UNKNOWN,
        ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Buffer: D3D12_BUFFER_SRV {
                FirstElement: offset / u64::from(stride.max(1)),
                NumElements: element_count,
                StructureByteStride: stride,
                Flags: D3D12_BUFFER_SRV_FLAG_NONE,
            },
        },
    };
    // SAFETY: the description matches the resource's `STRUCTURED_BUFFER`
    // dimension and element layout, and `destination` is a writable heap slot.
    unsafe { device.CreateShaderResourceView(resource, Some(&description), destination) };
}
