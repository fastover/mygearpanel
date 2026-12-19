//! Device description and the [`Device`] trait every driver implements.

use crate::{Result, Setting, SettingKind};

/// What sort of peripheral a device is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeviceKind {
    /// A mouse.
    Mouse,
    /// A keyboard.
    Keyboard,
    /// A headset.
    Headset,
}

/// Static information that identifies a device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    /// USB vendor ID, e.g. `0x046d` for Logitech.
    pub vendor_id: u16,
    /// USB product ID.
    pub product_id: u16,
    /// Human readable name, e.g. "PRO X SUPERLIGHT 2".
    pub name: String,
    /// What sort of peripheral this is.
    pub kind: DeviceKind,
}

/// A driver for one connected device.
///
/// A driver translates high level [`Setting`]s into the vendor's byte
/// protocol and sends them through a [`Transport`](crate::Transport).
pub trait Device {
    /// Returns the identification of the device this driver controls.
    fn info(&self) -> &DeviceInfo;

    /// Returns the kinds of settings this device can change.
    fn supported_settings(&self) -> &[SettingKind];

    /// Applies one setting to the device.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnsupportedSetting`](crate::Error::UnsupportedSetting)
    /// if the device cannot change this setting, or a transport/protocol error
    /// if talking to the device fails.
    fn apply(&mut self, setting: Setting) -> Result<()>;
}
