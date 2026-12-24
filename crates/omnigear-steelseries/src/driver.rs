//! [`SteelSeriesKeyboard`]: the [`Device`] driver for SteelSeries Apex keyboards.

use std::time::Duration;

use omnigear_core::{
    Battery, Capabilities, Connection, Device, DeviceEvent, DeviceInfo, Error, Result, Setting,
    SettingKind, Transport, WaitHandle,
};

use crate::models::Model;
use crate::protocol::{OLED_PIXELS_LEN, encode_oled_frame};

/// A connected SteelSeries Apex keyboard.
#[derive(Debug)]
pub struct SteelSeriesKeyboard<T: Transport> {
    transport: T,
    info: DeviceInfo,
    capabilities: Capabilities,
}

impl<T: Transport> SteelSeriesKeyboard<T> {
    /// Wraps an already opened transport for a known SteelSeries `model`.
    #[must_use]
    pub fn new(transport: T, model: &Model) -> Self {
        Self {
            transport,
            info: DeviceInfo {
                vendor_id: crate::VENDOR_ID,
                product_id: model.product_id,
                name: model.name.to_owned(),
                kind: model.kind,
            },
            capabilities: Capabilities {
                dpi: None,
                polling_rates: Vec::new(),
                lift_off: false,
                dpi_xy: false,
                battery: false,
                oled: model.oled,
                lighting: None,
            },
        }
    }
}

impl<T: Transport> Device for SteelSeriesKeyboard<T> {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn supported_settings(&self) -> &[SettingKind] {
        &[]
    }

    fn apply(&mut self, setting: Setting) -> Result<()> {
        Err(Error::UnsupportedSetting(setting.kind()))
    }

    fn connection(&self) -> Connection {
        Connection::Wired
    }

    fn capabilities(&mut self) -> Result<Capabilities> {
        Ok(self.capabilities.clone())
    }

    fn read(&mut self, kind: SettingKind) -> Result<Option<Setting>> {
        Err(Error::UnsupportedSetting(kind))
    }

    fn battery(&mut self) -> Result<Option<Battery>> {
        Ok(None)
    }

    fn poll_event(&mut self, timeout: Duration) -> Result<Option<DeviceEvent>> {
        let mut buf = [0_u8; 65];
        match self.transport.read(&mut buf, timeout) {
            Ok(_) | Err(Error::Timeout) => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn write_oled(&mut self, pixels: &[u8]) -> Result<()> {
        if self.capabilities.oled.is_none() {
            return Err(Error::Transport {
                message: "OLED display is not supported by this device".to_owned(),
            });
        }
        let report = encode_oled_frame(pixels)?;
        self.transport.write_feature(&report)
    }

    fn clear_oled(&mut self) -> Result<()> {
        self.write_oled(&[0_u8; OLED_PIXELS_LEN])
    }

    fn wait_handles(&self) -> Vec<WaitHandle> {
        self.transport.wait_handles()
    }
}
