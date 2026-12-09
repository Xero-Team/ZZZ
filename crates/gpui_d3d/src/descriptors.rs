//! A descriptor heap and the handles the Direct3D 12 backend binds from.
//!
//! Direct3D 12 keeps two kinds of handle for the same descriptor: a CPU handle
//! used to create and copy it, and a GPU handle a shader-visible heap hands to a
//! root descriptor table. Both are computed from the heap start with a stride
//! the driver chooses, so the backend passes slot indices around and lets this
//! wrapper do the pointer arithmetic once.

use anyhow::{Context as _, Result};
use windows::Win32::Graphics::Direct3D12::{
    D3D12_CPU_DESCRIPTOR_HANDLE, D3D12_DESCRIPTOR_HEAP_DESC, D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
    D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, D3D12_DESCRIPTOR_HEAP_FLAGS,
    D3D12_DESCRIPTOR_HEAP_TYPE, D3D12_GPU_DESCRIPTOR_HANDLE, ID3D12DescriptorHeap, ID3D12Device,
};

pub(crate) struct DescriptorHeap {
    heap: ID3D12DescriptorHeap,
    cpu_start: D3D12_CPU_DESCRIPTOR_HANDLE,
    gpu_start: D3D12_GPU_DESCRIPTOR_HANDLE,
    stride: u32,
}

impl DescriptorHeap {
    /// Creates a heap of `descriptor_count` slots.
    ///
    /// Only one shader-visible heap of each type may be bound to a command
    /// list at a time, so the renderer keeps a single one and hands out slots
    /// from it instead of creating a heap per resource.
    pub(crate) fn new(
        device: &ID3D12Device,
        heap_type: D3D12_DESCRIPTOR_HEAP_TYPE,
        descriptor_count: u32,
        shader_visible: bool,
    ) -> Result<Self> {
        let flags: D3D12_DESCRIPTOR_HEAP_FLAGS = if shader_visible {
            D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE
        } else {
            D3D12_DESCRIPTOR_HEAP_FLAG_NONE
        };
        // SAFETY: the description is a plain aggregate, and the device outlives
        // the heap it is asked to create.
        let heap: ID3D12DescriptorHeap = unsafe {
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: heap_type,
                NumDescriptors: descriptor_count,
                Flags: flags,
                NodeMask: 0,
            })
        }
        .context("Creating a Direct3D 12 descriptor heap")?;

        // SAFETY: `heap` is a live descriptor heap, so both start-handle
        // getters just report where its storage begins, and
        // `GetDescriptorHandleIncrementSize` reads a device constant for the
        // requested heap type.
        let (cpu_start, gpu_start, stride) = unsafe {
            (
                heap.GetCPUDescriptorHandleForHeapStart(),
                heap.GetGPUDescriptorHandleForHeapStart(),
                device.GetDescriptorHandleIncrementSize(heap_type),
            )
        };

        Ok(Self {
            heap,
            cpu_start,
            gpu_start,
            stride,
        })
    }

    /// The handle used when creating or copying the descriptor in `slot`.
    pub(crate) fn cpu(&self, slot: u32) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: self.cpu_start.ptr + self.stride as usize * slot as usize,
        }
    }

    /// The handle a root descriptor table binds for the descriptor in `slot`.
    pub(crate) fn gpu(&self, slot: u32) -> D3D12_GPU_DESCRIPTOR_HANDLE {
        D3D12_GPU_DESCRIPTOR_HANDLE {
            ptr: self.gpu_start.ptr + u64::from(self.stride) * u64::from(slot),
        }
    }

    pub(crate) fn heap(&self) -> &ID3D12DescriptorHeap {
        &self.heap
    }
}
