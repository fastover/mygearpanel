//! Pure functions that build SteelSeries Apex HID reports.

use omnigear_core::{Error, Result};

/// Windows HID report ID for unnumbered feature reports on `MI_01`.
pub const OLED_REPORT_ID: u8 = 0x00;

/// Command byte for updating the 128×40 monochrome OLED framebuffer.
pub const OLED_COMMAND: u8 = 0x61;

/// Length of a 128×40 1-bit monochrome OLED bitmap, in bytes.
pub const OLED_PIXELS_LEN: usize = 640;

/// Total length of the Windows HID feature report (`report ID + 0x61 + 640 + 0x00`).
pub const OLED_REPORT_LEN: usize = 643;

/// Builds the 643-byte HID feature report that draws `pixels` on the OLED display.
///
/// # Errors
///
/// Returns [`Error::Protocol`] if `pixels.len()` is not [`OLED_PIXELS_LEN`].
// [0] report id 0x00  [1] command 0x61  [2..642] 128x40 row-major bitmap  [642] trailing 0x00
pub fn encode_oled_frame(pixels: &[u8]) -> Result<[u8; OLED_REPORT_LEN]> {
    if pixels.len() != OLED_PIXELS_LEN {
        return Err(Error::Protocol {
            message: format!(
                "OLED bitmap must be {OLED_PIXELS_LEN} bytes, got {}",
                pixels.len()
            ),
        });
    }
    let mut report = [0_u8; OLED_REPORT_LEN];
    report[0] = OLED_REPORT_ID;
    report[1] = OLED_COMMAND;
    report[2..2 + OLED_PIXELS_LEN].copy_from_slice(pixels);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_oled_frame_matches_captured_test_pattern() {
        // capture: docs/protocols/captures/steelseries-apex-pro.md, OLED frame update (0x61), Top two rows lit
        let mut pixels = [0_u8; OLED_PIXELS_LEN];
        pixels[..32].fill(0xFF);

        let report = encode_oled_frame(&pixels).unwrap();

        assert_eq!(report[0], 0x00);
        assert_eq!(report[1], 0x61);
        assert_eq!(&report[2..34], &[0xFF; 32]);
        assert!(report[34..].iter().all(|&byte| byte == 0x00));
        assert_eq!(report.len(), OLED_REPORT_LEN);
    }

    #[test]
    fn encode_oled_frame_all_zeros_matches_captured_clear() {
        // capture: docs/protocols/captures/steelseries-apex-pro.md, OLED frame update (0x61), Clear OLED
        let report = encode_oled_frame(&[0_u8; OLED_PIXELS_LEN]).unwrap();

        assert_eq!(report[0], 0x00);
        assert_eq!(report[1], 0x61);
        assert!(report[2..].iter().all(|&byte| byte == 0x00));
    }

    #[test]
    fn encode_oled_frame_rejects_wrong_length() {
        for bad_len in [0, OLED_PIXELS_LEN - 1, OLED_PIXELS_LEN + 1] {
            let err = encode_oled_frame(&vec![0_u8; bad_len]).unwrap_err();

            assert!(
                matches!(err, Error::Protocol { .. }),
                "unexpected error for len {bad_len}: {err:?}"
            );
        }
    }
}
