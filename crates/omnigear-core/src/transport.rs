//! The [`Transport`] trait: the only way drivers talk to hardware.
//!
//! Drivers never open devices themselves. They get a `Transport` and only
//! write and read raw reports. In production that is a HID handle (a future
//! `omnigear-hid` crate); in tests it is `MockTransport` (enabled by the
//! `testing` feature), which lets us check the exact bytes a driver sends
//! without any device plugged in.

use std::time::Duration;

use crate::Result;

#[cfg(any(test, feature = "testing"))]
mod mock;

#[cfg(any(test, feature = "testing"))]
pub use mock::MockTransport;

/// A bidirectional channel of raw reports to and from one device.
pub trait Transport {
    /// Sends one report to the device.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Transport`](crate::Error::Transport) if the report
    /// could not be sent.
    fn write(&mut self, report: &[u8]) -> Result<()>;

    /// Waits up to `timeout` for one report and copies it into `buf`.
    ///
    /// Returns the number of bytes written into `buf`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Transport`](crate::Error::Transport) on timeout or if
    /// reading fails.
    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize>;
}
