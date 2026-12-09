//! The swap chain and the render targets a Direct3D 12 window draws into.
//!
//! Direct3D 12 asks the caller to track every resource state change, so each
//! target here remembers the state it is in and records the barrier that moves
//! it. Path rendering also needs a multisampled target plus a resolved copy,
//! because only the resolve result may be sampled.

use anyhow::{Context as _, Result};
use windows::Win32::{
    Foundation::HWND,
    Graphics::{
        Direct3D12::{
            D3D12_CPU_DESCRIPTOR_HANDLE, D3D12_CPU_PAGE_PROPERTY_UNKNOWN,
            D3D12_DESCRIPTOR_HEAP_TYPE_RTV, D3D12_HEAP_FLAG_NONE, D3D12_HEAP_PROPERTIES,
            D3D12_HEAP_TYPE_DEFAULT, D3D12_MEMORY_POOL_UNKNOWN, D3D12_RESOURCE_DESC,
            D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_PRESENT,
            D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATES,
            D3D12_TEXTURE_LAYOUT_UNKNOWN, D3D12_VIEWPORT, ID3D12Device, ID3D12GraphicsCommandList,
            ID3D12Resource,
        },
        Dxgi::{
            Common::{
                DXGI_ALPHA_MODE_IGNORE, DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT,
                DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
            },
            DXGI_MWA_NO_ALT_ENTER, DXGI_SCALING_NONE, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
            DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT,
            IDXGISwapChain1, IDXGISwapChain3,
        },
    },
};
use windows::core::Interface as _;

use super::{
    device::{DirectX12Devices, transition_barrier},
    pipelines::PATH_TEXTURE_SLOT,
    views,
};
use crate::descriptors::DescriptorHeap;

/// The format of the swap chain and of the path intermediates.
///
/// DirectComposition only accepts premultiplied alpha, and DirectWrite's
/// grayscale and subpixel coverage blends correctly against it, so every target
/// keeps the layout the D3D11 backend presents.
pub(crate) const RENDER_TARGET_FORMAT: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;

/// The number of back buffers the swap chain rotates through.
///
/// A flip-model swap chain needs at least two buffers to present without
/// waiting for the previous frame to scan out, and three is the smallest count
/// that still lets one frame be recorded while another is presented.
pub(crate) const BUFFER_COUNT: usize = 3;

/// The sample count of the path rasterization target.
///
/// Direct3D 12 requires 4x multisampling for every render target format at
/// feature level 11, so this needs no capability query, and matching the D3D11
/// backend keeps path edges identical between the two.
pub(crate) const PATH_MULTISAMPLE_COUNT: u32 = 4;

/// The render target view heap slot the multisampled path target uses.
///
/// The back buffers take the first [`BUFFER_COUNT`] slots, so the path view is
/// the one after them.
const PATH_RTV_SLOT: u32 = BUFFER_COUNT as u32;

/// A resource paired with the state its recorded commands leave it in.
pub(crate) struct TrackedResource {
    resource: ID3D12Resource,
    state: D3D12_RESOURCE_STATES,
}

impl TrackedResource {
    pub(crate) fn new(resource: ID3D12Resource, state: D3D12_RESOURCE_STATES) -> Self {
        Self { resource, state }
    }

    pub(crate) fn resource(&self) -> &ID3D12Resource {
        &self.resource
    }

    /// Records the barrier that moves the resource into `after`.
    ///
    /// A transition to the state the resource already has is skipped rather
    /// than recorded, because the debug layer rejects a barrier whose two
    /// states match.
    pub(crate) fn transition(
        &mut self,
        list: &ID3D12GraphicsCommandList,
        after: D3D12_RESOURCE_STATES,
    ) {
        if self.state == after {
            return;
        }
        let barrier = transition_barrier(&self.resource, self.state, after);
        // SAFETY: the barrier names this resource with the state its recorded
        // commands left it in, and it is recorded on the list that owns them.
        unsafe { list.ResourceBarrier(&[barrier]) };
        self.state = after;
    }
}

pub(crate) struct DirectX12Resources {
    swap_chain: IDXGISwapChain1,
    render_targets: Vec<TrackedResource>,
    render_target_views: DescriptorHeap,
    path_target: TrackedResource,
    path_target_msaa: TrackedResource,
    viewport: D3D12_VIEWPORT,
    width: u32,
    height: u32,
}

impl DirectX12Resources {
    pub(crate) fn new(
        devices: &DirectX12Devices,
        hwnd: HWND,
        width: u32,
        height: u32,
        disable_direct_composition: bool,
    ) -> Result<Self> {
        let swap_chain =
            create_swap_chain(devices, hwnd, width, height, disable_direct_composition)?;
        // The back buffers plus the multisampled path target all need a render
        // target view, so the heap holds one slot more than the swap chain has
        // buffers.
        let render_target_views = DescriptorHeap::new(
            &devices.device,
            D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
            BUFFER_COUNT as u32 + 1,
            false,
        )
        .context("Creating the render target view heap")?;
        let render_targets =
            create_render_targets(&devices.device, &swap_chain, &render_target_views)?;
        let (path_target, path_target_msaa) = create_path_targets(&devices.device, width, height)?;
        // SAFETY: the descriptors are written into the slot reserved for the
        // multisampled path target, and the resources outlive the views.
        unsafe {
            devices.device.CreateRenderTargetView(
                path_target_msaa.resource(),
                None,
                path_view(&render_target_views),
            );
        }

        Ok(Self {
            swap_chain,
            render_targets,
            render_target_views,
            path_target,
            path_target_msaa,
            viewport: viewport(width, height),
            width,
            height,
        })
    }

    pub(crate) fn swap_chain(&self) -> &IDXGISwapChain1 {
        &self.swap_chain
    }

    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub(crate) fn viewport(&self) -> D3D12_VIEWPORT {
        self.viewport
    }

    /// The index of the buffer `Present` will show next.
    ///
    /// The D3D11 backend keeps one render target for the life of the window,
    /// but a flip-model swap chain rotates its buffers, so a Direct3D 12 frame
    /// has to ask which one it owns.
    pub(crate) fn back_buffer_index(&self) -> usize {
        // The index accessor arrived with the first interface that implemented
        // flip-model presentation, so it is reached through that one.
        let swap_chain: IDXGISwapChain3 = self
            .swap_chain
            .cast()
            .expect("a flip-model swap chain supports IDXGISwapChain3");
        // SAFETY: `GetCurrentBackBufferIndex` only reads the swap chain's
        // current position.
        unsafe { swap_chain.GetCurrentBackBufferIndex() as usize }
    }

    pub(crate) fn render_target(&mut self, index: usize) -> Option<&mut TrackedResource> {
        self.render_targets.get_mut(index)
    }

    pub(crate) fn render_target_view(&self, index: usize) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        self.render_target_views.cpu(index as u32)
    }

    /// The render target view the multisampled path pass draws into.
    pub(crate) fn path_target_view(&self) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        path_view(&self.render_target_views)
    }

    pub(crate) fn path_target(&mut self) -> &mut TrackedResource {
        &mut self.path_target
    }

    pub(crate) fn path_target_msaa(&mut self) -> &mut TrackedResource {
        &mut self.path_target_msaa
    }

    /// The resolved path target the sprite pass samples.
    pub(crate) fn path_target_resource(&self) -> &ID3D12Resource {
        self.path_target.resource()
    }

    /// The multisampled path target the rasterization pass draws into.
    pub(crate) fn path_target_msaa_resource(&self) -> &ID3D12Resource {
        self.path_target_msaa.resource()
    }

    /// Writes the descriptor the path sprite shader samples.
    ///
    /// The shader-visible heap outlives the target it describes, so the entry is
    /// rewritten whenever the resolve target is recreated rather than once.
    pub(crate) fn write_path_target_view(&self, device: &ID3D12Device, heap: &DescriptorHeap) {
        views::create_texture_view(
            device,
            self.path_target.resource(),
            RENDER_TARGET_FORMAT,
            heap.cpu(PATH_TEXTURE_SLOT),
        );
    }

    /// Replaces the back buffers and the path intermediates after a resize.
    ///
    /// Every reference to a swap chain buffer has to be released before
    /// `ResizeBuffers`, which is why the old ones are dropped here.
    pub(crate) fn recreate_after_resize(
        &mut self,
        devices: &DirectX12Devices,
        width: u32,
        height: u32,
    ) -> Result<()> {
        self.render_targets.clear();
        // SAFETY: no render target view, resource reference, or in-flight frame
        // still reaches the old buffers because the caller drained the queue.
        unsafe {
            self.swap_chain.ResizeBuffers(
                BUFFER_COUNT as u32,
                width,
                height,
                RENDER_TARGET_FORMAT,
                DXGI_SWAP_CHAIN_FLAG(0),
            )
        }
        .context("Resizing the Direct3D 12 swap chain")?;
        self.render_targets =
            create_render_targets(&devices.device, &self.swap_chain, &self.render_target_views)?;
        let (path_target, path_target_msaa) = create_path_targets(&devices.device, width, height)?;
        self.path_target = path_target;
        self.path_target_msaa = path_target_msaa;
        // SAFETY: the multisampled target is recreated above, and its view is
        // rewritten into the same reserved slot.
        unsafe {
            devices.device.CreateRenderTargetView(
                self.path_target_msaa.resource(),
                None,
                path_view(&self.render_target_views),
            );
        }
        self.viewport = viewport(width, height);
        self.width = width;
        self.height = height;
        Ok(())
    }
}

fn path_view(views: &DescriptorHeap) -> D3D12_CPU_DESCRIPTOR_HANDLE {
    views.cpu(PATH_RTV_SLOT)
}

fn create_swap_chain(
    devices: &DirectX12Devices,
    hwnd: HWND,
    width: u32,
    height: u32,
    disable_direct_composition: bool,
) -> Result<IDXGISwapChain1> {
    let description = DXGI_SWAP_CHAIN_DESC1 {
        Width: width,
        Height: height,
        Format: RENDER_TARGET_FORMAT,
        Stereo: false.into(),
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: BUFFER_COUNT as u32,
        // Composition swap chains only accept stretch scaling and a
        // premultiplied alpha mode; a plain HWND swap chain ignores alpha.
        Scaling: if disable_direct_composition {
            DXGI_SCALING_NONE
        } else {
            DXGI_SCALING_STRETCH
        },
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
        AlphaMode: if disable_direct_composition {
            DXGI_ALPHA_MODE_IGNORE
        } else {
            DXGI_ALPHA_MODE_PREMULTIPLIED
        },
        Flags: 0,
    };

    // SAFETY: Direct3D 12 takes the command queue where Direct3D 11 takes the
    // device, both constructors return a new swap chain reference, and neither
    // keeps the description pointer past the call.
    let swap_chain = unsafe {
        if disable_direct_composition {
            devices.dxgi_factory.CreateSwapChainForHwnd(
                &devices.queue,
                hwnd,
                &description,
                None,
                None,
            )
        } else {
            devices
                .dxgi_factory
                .CreateSwapChainForComposition(&devices.queue, &description, None)
        }
    }
    .context("Creating the Direct3D 12 swap chain")?;
    if disable_direct_composition {
        // SAFETY: the association only affects presentation for this window.
        unsafe {
            devices
                .dxgi_factory
                .MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER)
        }
        .context("Associating the swap chain with the window")?;
    }
    Ok(swap_chain)
}

fn create_render_targets(
    device: &ID3D12Device,
    swap_chain: &IDXGISwapChain1,
    views: &DescriptorHeap,
) -> Result<Vec<TrackedResource>> {
    let mut targets = Vec::with_capacity(BUFFER_COUNT);
    for index in 0..BUFFER_COUNT {
        // SAFETY: `index` is inside the buffer count the swap chain was created
        // with, so `GetBuffer` returns a new reference to one of its buffers.
        let buffer: ID3D12Resource = unsafe { swap_chain.GetBuffer(index as u32) }
            .context("Reading a Direct3D 12 swap chain buffer")?;
        // SAFETY: the descriptor lands in the slot reserved for this buffer, and
        // a null description asks for a view over the whole resource.
        unsafe { device.CreateRenderTargetView(&buffer, None, views.cpu(index as u32)) };
        targets.push(TrackedResource::new(buffer, D3D12_RESOURCE_STATE_PRESENT));
    }
    Ok(targets)
}

fn create_path_targets(
    device: &ID3D12Device,
    width: u32,
    height: u32,
) -> Result<(TrackedResource, TrackedResource)> {
    let resolved = create_texture(
        device,
        width,
        height,
        1,
        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
    )
    .context("Creating the path resolve target")?;
    let msaa = create_texture(
        device,
        width,
        height,
        PATH_MULTISAMPLE_COUNT,
        D3D12_RESOURCE_STATE_RENDER_TARGET,
    )
    .context("Creating the multisampled path target")?;
    Ok((
        TrackedResource::new(resolved, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE),
        TrackedResource::new(msaa, D3D12_RESOURCE_STATE_RENDER_TARGET),
    ))
}

/// Creates a render target texture the path pipeline blends into.
fn create_texture(
    device: &ID3D12Device,
    width: u32,
    height: u32,
    sample_count: u32,
    initial_state: D3D12_RESOURCE_STATES,
) -> Result<ID3D12Resource> {
    let description = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Alignment: 0,
        Width: u64::from(width.max(1)),
        Height: height.max(1),
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: RENDER_TARGET_FORMAT,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: sample_count,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
    };
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT,
        CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_UNKNOWN,
        MemoryPoolPreference: D3D12_MEMORY_POOL_UNKNOWN,
        CreationNodeMask: 0,
        VisibleNodeMask: 0,
    };
    // SAFETY: the caller passes the state its first recorded commands expect,
    // and no clear value is supplied because every target is cleared explicitly.
    let mut created = None;
    unsafe {
        device.CreateCommittedResource(
            &heap,
            D3D12_HEAP_FLAG_NONE,
            &description,
            initial_state,
            None,
            &mut created,
        )
    }
    .context("Creating a Direct3D 12 path target")?;
    created.context("Direct3D returned no path target")
}

fn viewport(width: u32, height: u32) -> D3D12_VIEWPORT {
    D3D12_VIEWPORT {
        TopLeftX: 0.0,
        TopLeftY: 0.0,
        Width: width.max(1) as f32,
        Height: height.max(1) as f32,
        MinDepth: 0.0,
        MaxDepth: 1.0,
    }
}
