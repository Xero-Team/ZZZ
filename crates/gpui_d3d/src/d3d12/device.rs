//! The Direct3D 12 device, queue, and fence a graphics session shares.
//!
//! Unlike D3D11, D3D12 hands the caller command allocators, descriptor heaps,
//! and pacing, so the device set keeps the queue and the fence that every
//! renderer and the atlas signal against.

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use anyhow::{Context as _, Result};
use util::ResultExt as _;
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    Graphics::{
        Direct3D::D3D_FEATURE_LEVEL_11_0,
        Direct3D12::{
            D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_COMMAND_QUEUE_DESC,
            D3D12_COMMAND_QUEUE_FLAG_NONE, D3D12_COMMAND_QUEUE_PRIORITY_NORMAL,
            D3D12_FENCE_FLAG_NONE, D3D12_RESOURCE_BARRIER, D3D12_RESOURCE_BARRIER_0,
            D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, D3D12_RESOURCE_BARRIER_FLAG_NONE,
            D3D12_RESOURCE_BARRIER_TYPE_TRANSITION, D3D12_RESOURCE_STATES,
            D3D12_RESOURCE_TRANSITION_BARRIER, D3D12CreateDevice, ID3D12CommandQueue, ID3D12Device,
            ID3D12Fence, ID3D12Resource,
        },
        Dxgi::{IDXGIAdapter1, IDXGIFactory6},
    },
    System::Threading::{CreateEventW, INFINITE, WaitForSingleObject},
};
use windows::core::Interface as _;

use crate::dxgi;

/// A monotonic fence that every submission to one device signals.
pub(crate) struct Fence {
    fence: ID3D12Fence,
    event: HANDLE,
    next_value: AtomicU64,
}

impl Fence {
    fn new(device: &ID3D12Device) -> Result<Self> {
        // SAFETY: the call only creates a fence on this device, and the initial
        // value is the one the first `signal` hands out.
        let fence = unsafe { device.CreateFence::<ID3D12Fence>(0, D3D12_FENCE_FLAG_NONE) }
            .context("Creating Direct3D 12 fence")?;
        // SAFETY: an unnamed, initially unsignalled event belongs to this
        // process and is closed when the fence is dropped.
        let event = unsafe { CreateEventW(None, false, false, None) }
            .context("Creating Direct3D 12 fence event")?;
        Ok(Self {
            fence,
            event,
            next_value: AtomicU64::new(1),
        })
    }

    /// Signals a fresh value once the queue drains everything recorded so far.
    pub(crate) fn signal(&self, queue: &ID3D12CommandQueue) -> Result<u64> {
        let value = self.next_value.fetch_add(1, Ordering::AcqRel);
        // SAFETY: the fence belongs to this device set, and the value was just
        // reserved so no earlier submission can signal it.
        unsafe { queue.Signal(&self.fence, value) }.context("Signalling Direct3D 12 fence")?;
        Ok(value)
    }

    /// Blocks until the GPU has finished the submission `value` belongs to.
    pub(crate) fn wait(&self, value: u64) -> Result<()> {
        // SAFETY: reading the completed value only reads the fence this
        // structure owns.
        if unsafe { self.fence.GetCompletedValue() } >= value {
            return Ok(());
        }
        // SAFETY: the event handle is open for the lifetime of the fence, and
        // the value is one `signal` reserved.
        unsafe { self.fence.SetEventOnCompletion(value, self.event) }
            .context("Waiting on Direct3D 12 fence")?;
        // SAFETY: the event was created by `new` and is closed only in `drop`,
        // so the handle is valid for this wait.
        unsafe { WaitForSingleObject(self.event, INFINITE) };
        Ok(())
    }
}

impl Drop for Fence {
    fn drop(&mut self) {
        // SAFETY: `new` created the event, and `drop` runs once.
        unsafe { CloseHandle(self.event) }.log_err();
    }
}

// SAFETY: the only non-`Send` field is the event handle, which names a kernel
// object rather than any thread's state. The fence value is atomic and a fence
// is signalled and waited on from the thread that owns the submission.
unsafe impl Send for Fence {}
// SAFETY: `Arc<Fence>` is shared with every renderer of the device set, and the
// fence itself only exposes an atomic counter plus the wait above.
unsafe impl Sync for Fence {}

/// The Direct3D 12 objects a session creates once and every window shares.
#[derive(Clone)]
pub(crate) struct DirectX12Devices {
    pub(crate) adapter: IDXGIAdapter1,
    pub(crate) dxgi_factory: IDXGIFactory6,
    pub(crate) device: ID3D12Device,
    pub(crate) queue: ID3D12CommandQueue,
    pub(crate) fence: Arc<Fence>,
}

impl DirectX12Devices {
    pub(crate) fn new() -> Result<Self> {
        let debug_layer_available = dxgi::debug_layer_available();
        if debug_layer_available {
            enable_debug_layer();
        }
        let dxgi_factory =
            dxgi::create_factory(debug_layer_available).context("Creating DXGI factory")?;

        let mut adapter_index = 0;
        let (adapter, device) = loop {
            // SAFETY: `EnumAdapters` returns an owned reference to the next
            // adapter in the factory's list.
            let adapter: IDXGIAdapter1 = unsafe { dxgi_factory.EnumAdapters(adapter_index) }
                .context("No Direct3D 12 capable adapter")?
                .cast()
                .context("Casting DXGI adapter")?;
            dxgi::log_adapter(&adapter);
            adapter_index += 1;

            // Adapters that cannot host a Direct3D 12 device fail here, and the
            // next one in the list is tried.
            let mut device: Option<ID3D12Device> = None;
            // SAFETY: the adapter is alive for the call, and `D3D12CreateDevice`
            // only writes the device it created into the out parameter.
            let created =
                unsafe { D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device) }.is_ok();
            if created && let Some(device) = device {
                break (adapter, device);
            }
        };

        // SAFETY: the description is a plain aggregate, and the device outlives
        // the queue it is asked to create.
        let queue: ID3D12CommandQueue = unsafe {
            device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                Priority: D3D12_COMMAND_QUEUE_PRIORITY_NORMAL.0,
                Flags: D3D12_COMMAND_QUEUE_FLAG_NONE,
                NodeMask: 0,
            })
        }
        .context("Creating Direct3D 12 command queue")?;
        let fence = Arc::new(Fence::new(&device).context("Creating Direct3D 12 fence")?);

        Ok(Self {
            adapter,
            dxgi_factory,
            device,
            queue,
            fence,
        })
    }

    /// True once the driver has removed the device, which invalidates every
    /// resource created from it.
    pub(crate) fn is_device_lost(&self) -> bool {
        // SAFETY: `GetDeviceRemovedReason` only reports the reason the runtime
        // recorded for this device.
        let reason = unsafe { self.device.GetDeviceRemovedReason() };
        match reason {
            Ok(()) => false,
            Err(error) => {
                log::error!("Direct3D 12 device lost detected: {error:?}");
                true
            }
        }
    }
}

/// A transition barrier every backend needs when a resource changes role.
pub(crate) fn transition_barrier(
    resource: &ID3D12Resource,
    before: D3D12_RESOURCE_STATES,
    after: D3D12_RESOURCE_STATES,
) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                pResource: std::mem::ManuallyDrop::new(Some(resource.clone())),
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: before,
                StateAfter: after,
            }),
        },
    }
}

#[cfg(debug_assertions)]
fn enable_debug_layer() {
    use windows::Win32::Graphics::Direct3D12::{D3D12GetDebugInterface, ID3D12Debug};

    let mut debug: Option<ID3D12Debug> = None;
    // SAFETY: the debug interface is process-wide, and the call only writes the
    // interface it hands out into the out parameter.
    if unsafe { D3D12GetDebugInterface(&mut debug) }.is_ok()
        && let Some(debug) = debug
    {
        // SAFETY: the interface was just created and is used only until the end
        // of this function.
        unsafe { debug.EnableDebugLayer() };
    }
}

#[cfg(not(debug_assertions))]
fn enable_debug_layer() {}
