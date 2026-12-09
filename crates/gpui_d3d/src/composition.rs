//! The DirectComposition tree that presents a swap chain inside a window.
//!
//! Both Direct3D backends present a composition swap chain the same way: a
//! DirectComposition device wraps the DXGI device, a visual carries the swap
//! chain, and a target rooted at the window's HWND carries the visual. Windows
//! that need a plain HWND swap chain (`DISABLE_DIRECT_COMPOSITION`) skip this
//! entirely.

use anyhow::{Context as _, Result};
use windows::Win32::{
    Foundation::HWND,
    Graphics::{
        DirectComposition::{
            DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
        },
        Dxgi::{IDXGIDevice, IDXGISwapChain1},
    },
};

pub(crate) struct DirectComposition {
    comp_device: IDCompositionDevice,
    comp_target: IDCompositionTarget,
    comp_visual: IDCompositionVisual,
}

impl DirectComposition {
    pub(crate) fn new(dxgi_device: &IDXGIDevice, hwnd: HWND) -> Result<Self> {
        // SAFETY: `DCompositionCreateDevice` returns a new interface reference
        // and only reads the DXGI device it is given, which outlives the call.
        let comp_device: IDCompositionDevice = unsafe { DCompositionCreateDevice(dxgi_device) }
            .context("Creating a composition device")?;
        // SAFETY: `hwnd` belongs to the window this renderer draws for, and both
        // calls return new references owned by the value below.
        let (comp_target, comp_visual) = unsafe {
            (
                comp_device
                    .CreateTargetForHwnd(hwnd, false)
                    .context("Creating a composition target")?,
                comp_device
                    .CreateVisual()
                    .context("Creating a composition visual")?,
            )
        };

        Ok(Self {
            comp_device,
            comp_target,
            comp_visual,
        })
    }

    pub(crate) fn set_swap_chain(&self, swap_chain: &IDXGISwapChain1) -> Result<()> {
        // SAFETY: every call only sets up the tree the fields above own, and the
        // swap chain outlives the visual because the renderer holds both.
        unsafe {
            self.comp_visual.SetContent(swap_chain)?;
            self.comp_target.SetRoot(&self.comp_visual)?;
            self.comp_device.Commit()?;
        }
        Ok(())
    }
}
