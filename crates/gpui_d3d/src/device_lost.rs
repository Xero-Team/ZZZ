//! Retrying device creation after a graphics device is removed.
//!
//! Both Direct3D backends recreate everything they own when the driver reports
//! a removed device, and both hit the same failure mode: the replacement device
//! is refused for a short while after the loss, because the system has not
//! finished tearing the old one down.

use anyhow::{Context as _, Result};
use itertools::Itertools as _;

pub(crate) fn try_to_recover_from_device_lost<T>(mut f: impl FnMut() -> Result<T>) -> Result<T> {
    (0..5)
        .map(|i| {
            if i > 0 {
                // Add a small delay before retrying
                std::thread::sleep(std::time::Duration::from_millis(100 + i * 10));
            }
            f()
        })
        .find_or_last(Result::is_ok)
        .ok_or_else(|| anyhow::anyhow!("retry loop should always produce a result"))?
        .context("DirectXRenderer failed to recover from lost device after multiple attempts")
}
