//! Settings that can be applied to a device, with validated value types.
//!
//! Values are checked once, when they are created ("parse, don't validate").
//! A [`Dpi`] that exists is always in range, so drivers never re-check it.

use std::fmt;

use crate::{Error, Result};

/// Mouse sensitivity in dots per inch, guaranteed to be within
/// [`Dpi::MIN`]..=[`Dpi::MAX`].
///
/// Individual devices may support a narrower range; their drivers reject
/// values they cannot use.
///
/// # Examples
///
/// ```
/// use omnigear_core::Dpi;
///
/// assert_eq!(Dpi::new(800)?.get(), 800);
/// assert!(Dpi::new(10).is_err());
/// # Ok::<(), omnigear_core::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Dpi(u32);

impl Dpi {
    /// The lowest DPI accepted.
    pub const MIN: u32 = 50;
    /// The highest DPI accepted.
    pub const MAX: u32 = 50_000;

    /// Creates a DPI value.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidValue`] if `value` is outside
    /// [`Dpi::MIN`]..=[`Dpi::MAX`].
    pub fn new(value: u32) -> Result<Self> {
        if (Self::MIN..=Self::MAX).contains(&value) {
            Ok(Self(value))
        } else {
            Err(Error::InvalidValue {
                setting: SettingKind::Dpi,
                reason: format!("{value} is outside {}..={}", Self::MIN, Self::MAX),
            })
        }
    }

    /// Returns the DPI as a plain number.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

impl fmt::Display for Dpi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} DPI", self.0)
    }
}

/// How often a device reports to the computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PollingRate {
    /// 125 Hz (8 ms).
    Hz125,
    /// 250 Hz (4 ms).
    Hz250,
    /// 500 Hz (2 ms).
    Hz500,
    /// 1000 Hz (1 ms).
    Hz1000,
    /// 2000 Hz (0.5 ms).
    Hz2000,
    /// 4000 Hz (0.25 ms).
    Hz4000,
    /// 8000 Hz (0.125 ms).
    Hz8000,
}

impl PollingRate {
    /// Every polling rate, from slowest to fastest.
    pub const ALL: [Self; 7] = [
        Self::Hz125,
        Self::Hz250,
        Self::Hz500,
        Self::Hz1000,
        Self::Hz2000,
        Self::Hz4000,
        Self::Hz8000,
    ];

    /// Parses a rate given in hertz.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidValue`] if `hz` is not one of the supported rates.
    pub fn from_hz(hz: u32) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|rate| rate.as_hz() == hz)
            .ok_or_else(|| Error::InvalidValue {
                setting: SettingKind::PollingRate,
                reason: format!("{hz} Hz is not a supported rate"),
            })
    }

    /// Returns the rate in hertz.
    #[must_use]
    pub const fn as_hz(self) -> u32 {
        match self {
            Self::Hz125 => 125,
            Self::Hz250 => 250,
            Self::Hz500 => 500,
            Self::Hz1000 => 1000,
            Self::Hz2000 => 2000,
            Self::Hz4000 => 4000,
            Self::Hz8000 => 8000,
        }
    }
}

impl fmt::Display for PollingRate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} Hz", self.as_hz())
    }
}

/// One change to apply to a device, together with its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    /// Mouse sensitivity.
    Dpi(Dpi),
    /// Report rate.
    PollingRate(PollingRate),
}

impl Setting {
    /// Returns the kind of this setting, without the value.
    #[must_use]
    pub const fn kind(&self) -> SettingKind {
        match self {
            Self::Dpi(_) => SettingKind::Dpi,
            Self::PollingRate(_) => SettingKind::PollingRate,
        }
    }
}

/// The kind of a [`Setting`], without a value. Used to describe what a device
/// supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingKind {
    /// See [`Setting::Dpi`].
    Dpi,
    /// See [`Setting::PollingRate`].
    PollingRate,
}

impl fmt::Display for SettingKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Dpi => "DPI",
            Self::PollingRate => "polling rate",
        };
        f.write_str(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpi_at_bounds_is_accepted() {
        let min = Dpi::new(Dpi::MIN).unwrap();
        let max = Dpi::new(Dpi::MAX).unwrap();

        assert_eq!(min.get(), Dpi::MIN);
        assert_eq!(max.get(), Dpi::MAX);
    }

    #[test]
    fn dpi_out_of_range_is_rejected() {
        for value in [0, Dpi::MIN - 1, Dpi::MAX + 1] {
            let err = Dpi::new(value).unwrap_err();

            assert!(
                matches!(
                    err,
                    Error::InvalidValue {
                        setting: SettingKind::Dpi,
                        ..
                    }
                ),
                "unexpected error for {value}: {err:?}"
            );
        }
    }

    #[test]
    fn dpi_display_includes_unit() {
        let dpi = Dpi::new(1600).unwrap();

        assert_eq!(dpi.to_string(), "1600 DPI");
    }

    #[test]
    fn polling_rate_converted_to_hz_and_back_is_unchanged() {
        for rate in PollingRate::ALL {
            let parsed = PollingRate::from_hz(rate.as_hz()).unwrap();

            assert_eq!(parsed, rate);
        }
    }

    #[test]
    fn polling_rate_with_unknown_hz_is_rejected() {
        let result = PollingRate::from_hz(300);

        assert!(matches!(
            result,
            Err(Error::InvalidValue {
                setting: SettingKind::PollingRate,
                ..
            })
        ));
    }

    #[test]
    fn polling_rate_display_includes_unit() {
        assert_eq!(PollingRate::Hz2000.to_string(), "2000 Hz");
    }

    #[test]
    fn setting_kind_matches_its_variant() {
        let setting = Setting::PollingRate(PollingRate::Hz1000);

        assert_eq!(setting.kind(), SettingKind::PollingRate);
    }
}
