//! Finding the supported devices that are plugged in.
//!
//! Every frontend asks this module for devices, so all of them show the same
//! list. When the first driver crate exists, discovery moves to a crate that
//! depends on the drivers (core cannot depend on them).

use crate::Device;

/// Returns all supported devices that are plugged in.
///
/// This is a placeholder: no drivers exist yet, so the list is always empty.
/// Later it will ask every driver crate to find its devices.
#[must_use]
pub fn connected_devices() -> Vec<Box<dyn Device>> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connected_devices_without_drivers_is_empty() {
        let devices = connected_devices();

        assert!(devices.is_empty());
    }
}
