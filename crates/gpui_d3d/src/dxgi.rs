//! Adapter and factory selection shared by the Direct3D backends.
//!
//! Both backends walk the DXGI adapter list the same way and want the same
//! debug layer behaviour, so the choice of which GPU to use is made in one
//! place rather than once per feature level.

use anyhow::{Context as _, Result};
use gpui::GpuSpecs;
use windows::{
    Win32::Graphics::Dxgi::{
        CreateDXGIFactory2, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_CREATE_FACTORY_DEBUG,
        DXGI_CREATE_FACTORY_FLAGS, IDXGIAdapter1, IDXGIDevice,
    },
    core::Interface as _,
};

use util::ResultExt as _;

/// Whether the DXGI debug interface is reachable in this process.
#[inline]
pub(crate) fn debug_layer_available() -> bool {
    #[cfg(debug_assertions)]
    {
        use windows::Win32::Graphics::Dxgi::{DXGIGetDebugInterface1, IDXGIInfoQueue};

        // SAFETY: `DXGIGetDebugInterface1` takes no pointer arguments here and
        // returns a new interface reference, or an error when the layer is not
        // installed.
        unsafe { DXGIGetDebugInterface1::<IDXGIInfoQueue>(0) }
            .log_err()
            .is_some()
    }
    #[cfg(not(debug_assertions))]
    {
        false
    }
}

/// Creates the DXGI factory, asking for the debug layer when it is usable.
#[inline]
pub(crate) fn create_factory(
    debug_layer_available: bool,
) -> Result<windows::Win32::Graphics::Dxgi::IDXGIFactory6> {
    let factory_flag = if debug_layer_available {
        DXGI_CREATE_FACTORY_DEBUG
    } else {
        #[cfg(debug_assertions)]
        log::warn!(
            "Failed to get DXGI debug interface. DirectX debugging features will be disabled."
        );
        DXGI_CREATE_FACTORY_FLAGS::default()
    };
    // SAFETY: `CreateDXGIFactory2` returns a new factory reference and only
    // reads the flags value passed by copy.
    unsafe { Ok(CreateDXGIFactory2(factory_flag)?) }
}

/// Logs which GPU an adapter describes, so a driver bug report names the device.
#[inline]
pub(crate) fn log_adapter(adapter: &IDXGIAdapter1) {
    // SAFETY: `GetDesc1` writes a `DXGI_ADAPTER_DESC1` by value into the
    // returned struct and borrows nothing past the call.
    if let Ok(desc) = unsafe { adapter.GetDesc1() } {
        let gpu_name = String::from_utf16_lossy(&desc.Description)
            .trim_matches(char::from(0))
            .to_owned();
        log::info!("Using GPU: {}", gpu_name);
    }
}

/// Describes the adapter GPUI reports to extensions and crash reports.
pub(crate) fn gpu_specs(adapter: &IDXGIAdapter1) -> Result<GpuSpecs> {
    // SAFETY: `GetDesc1` writes an owned struct by value, and
    // `CheckInterfaceSupport` only reads the adapter and the interface id.
    let desc = unsafe { adapter.GetDesc1() }.context("Reading the DXGI adapter description")?;
    let is_software_emulated = (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0;
    let device_name = String::from_utf16_lossy(&desc.Description)
        .trim_matches(char::from(0))
        .to_owned();
    let driver_name = match desc.VendorId {
        0x10DE => "NVIDIA Corporation".to_owned(),
        0x1002 => "AMD Corporation".to_owned(),
        0x8086 => "Intel Corporation".to_owned(),
        id => format!("Unknown Vendor (ID: {:#X})", id),
    };
    // SAFETY: `CheckInterfaceSupport` only queries the adapter for the driver
    // version of the interface whose IID it is given.
    let driver_version = unsafe { adapter.CheckInterfaceSupport(&IDXGIDevice::IID) }
        .map(|version| {
            format!(
                "{}.{}.{}.{}",
                version >> 48,
                (version >> 32) & 0xFFFF,
                (version >> 16) & 0xFFFF,
                version & 0xFFFF
            )
        })
        .context("Failed to get gpu driver info")
        .log_err()
        .unwrap_or("Unknown Driver".to_owned());

    let mut specs = GpuSpecs::default();
    specs.is_software_emulated = is_software_emulated;
    specs.device_name = device_name;
    specs.driver_name = driver_name;
    specs.driver_info = driver_version;
    Ok(specs)
}
