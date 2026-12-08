//! Reads the machine's power state from sysfs.
//!
//! This sits beside [`super::platform`] rather than inside it because the scans
//! and their parsing are a self-contained operating-system probe: nothing here
//! touches the platform struct, and the platform only asks for the result once
//! per frame.

use gpui::PowerMode;
use util::ResultExt as _;

/// Where the kernel exports every battery and mains supply.
const POWER_SUPPLY_PATH: &str = "/sys/class/power_supply";

/// Maps the contents of the power supplies' `status` files to a [`PowerMode`].
///
/// Only `Discharging` means the machine is drawing from a battery. `Charging`,
/// `Full` and `Not charging` all mean external power is connected, and an empty
/// list means no battery is visible, so neither case may throttle the editor.
pub(crate) fn power_mode_from_statuses<'a>(
    statuses: impl IntoIterator<Item = &'a str>,
) -> PowerMode {
    if statuses
        .into_iter()
        .any(|status| status.trim() == "Discharging")
    {
        PowerMode::LowPower
    } else {
        PowerMode::Unknown
    }
}

/// Reads the power mode from sysfs.
///
/// There is no D-Bus route to `power-profiles-daemon` here, so a power-saver
/// profile selected while plugged in is indistinguishable from a normal one and
/// reports `Unknown`. The scan is a handful of in-memory sysfs reads and is
/// deliberately uncached, so unplugging a cable takes effect on the next frame.
pub(crate) fn read_power_mode() -> PowerMode {
    let entries = match std::fs::read_dir(POWER_SUPPLY_PATH) {
        Ok(entries) => entries,
        Err(error) => {
            // Desktops, VMs and containers often have no power supply class at
            // all; `Unknown` keeps them from being throttled on a guess.
            log::debug!("no power supply information: {error}");
            return PowerMode::Unknown;
        }
    };

    let statuses = entries
        .filter_map(|entry| entry.log_err())
        .filter_map(|entry| {
            let path = entry.path().join("status");
            match std::fs::read_to_string(&path) {
                Ok(status) => Some(status),
                // Mains supplies normally have no `status` file, so a missing
                // one carries no information rather than an error worth logging.
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => {
                    log::debug!("could not read {}: {error}", path.display());
                    None
                }
            }
        })
        .collect::<Vec<_>>();

    power_mode_from_statuses(statuses.iter().map(String::as_str))
}
