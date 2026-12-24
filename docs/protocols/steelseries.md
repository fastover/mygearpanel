# SteelSeries Apex HID protocol

> For: driver authors. Contains: the facts about the OLED display, direct RGB lighting and firmware query of SteelSeries Apex keyboards, with sources, and open questions.

The USB HID protocol used by wired SteelSeries Apex keyboards with a 128×40
monochrome OLED display (starting with the Apex Pro, `1038:1610`). Our
knowledge currently covers the volatile OLED framebuffer update, volatile
direct per-key RGB lighting, returning to onboard lighting, and reading the
firmware version, confirmed both against public reverse-engineering notes and
by our own capture on real hardware.

## Device IDs

| Device | Connection | Vendor ID | Product ID | Interface / usage page |
| ------ | ---------- | --------- | ---------- | ---------------------- |
| Apex Pro | wired USB | `0x1038` | `0x1610` | `MI_01`, usage page `0xFFC0`, usage `0x0001` (feature length 643 bytes) |

Vendor application process names observed on Windows (`SteelSeries GG`):
`SteelSeriesGG.exe`, `SteelSeriesEngine.exe`, `SteelSeriesGGClient.exe`,
`SteelSeriesPrism.exe`.

## Report format

Windows HID collection `MI_01` (`0xFFC0:0x0001`) declares unnumbered reports
(`report ID 0x00`), so Windows prefixes every report buffer with a leading
`0x00` report ID byte (`input=65`, `output=65`, `feature=643`).

### OLED feature report (`643` bytes on Windows)

| Offset | Size | Meaning |
| ------ | ---- | ------- |
| `0` | 1 | Windows HID report ID (`0x00`) |
| `1` | 1 | Command byte `0x61` (draw OLED bitmap) |
| `2..642` | 640 | 128×40 monochrome pixel bitmap (1 bit per pixel, `1` = lit) |
| `642` | 1 | Trailing zero byte (`0x00`) |

### Direct RGB feature report (`643` bytes on Windows)

| Offset | Size | Meaning |
| ------ | ---- | ------- |
| `0` | 1 | Windows HID report ID (`0x00`) |
| `1` | 1 | Command byte `0x3A` (set per-key RGB colors directly) |
| `2` | 1 | Key count (`1..=112`; `0x70` = 112 for all Apex Pro Gen 1 keys) |
| `3..3+4*n` | `4*n` | `n` tuples of `[key_id, R, G, B]` |
| `3+4*n..643` | padding | Zero bytes (`0x00`) |

### Output reports (`65` bytes on Windows)

| Offset | Size | Meaning |
| ------ | ---- | ------- |
| `0` | 1 | Windows HID report ID (`0x00`) |
| `1` | 1 | Command byte (`0x3B`, `0x90`, ...) |
| `2..65` | 63 | Command payload, zero-padded |

## Commands

### OLED frame update (`0x61`)

- Request (Feature Report via `HidD_SetFeature`, 643 bytes):
  `00 61 <640 pixel bytes> 00`
- Response: none (HID `SET_REPORT` control transfer status only)
- Notes:
  - The display is `128 × 40` pixels (`5120` bits = `640` bytes).
  - **Pixel layout on `1038:1610` is row-major:** 40 rows of 16 bytes each
    (`row * 16 + (x / 8)`), MSB-first (`0x80 >> (x % 8)`). Sending `0xFF` in
    the first 32 pixel bytes lit a 2-pixel-tall horizontal line across the
    entire 128-pixel top edge of the physical display (ruling out SSD1306
    page-major column packing on this model). Note that in `apex-tux` [S1],
    page-major packing is used only for **Gen 3** keyboards; adding a Gen 3
    model later therefore needs its own encoder, not only a new row in the
    model table.
  - The update is volatile (RAM framebuffer only); it does not write to
    onboard flash or persistent device memory.
  - Sending all-zero pixel bytes (`00 61 00 ... 00`) clears the OLED screen
    to black. On `1038:1610` the keyboard does not automatically restore its
    boot logo or a stored onboard picture after a blank frame; the screen stays
    black until another frame is sent or the keyboard is unplugged and
    reconnected (verified on real hardware).
- Source: [S1], [S2]

### Direct per-key RGB lighting (`0x3A`)

- Request (Feature Report via `HidD_SetFeature`, 643 bytes):
  `00 3A <count> <key_id R G B>... 00...`
- Response: none (HID `SET_REPORT` control transfer status only)
- Notes:
  - Volatile: overrides only the listed keys in RAM without touching onboard
    profiles or flash memory. Unlisted keys keep their previous color or
    onboard effect.
  - Verified 112 key IDs on `1038:1610` (`count = 0x70`, 451 bytes used,
    zero-padded to 643), in ascending ranges:
    `0x04..=0x64` (97 keys), `0x87..=0x8B` (5 international keys),
    `0xE0..=0xE7` (8 modifiers), `0xF0` (SteelSeries key) and `0xFB`
    (media/logo LED). Because every 4-byte entry carries its own key ID, entry
    order in the packet does not matter.
  - Takes absolute RGB values (`0..=255` per channel). The keyboard does not
    report its current direct color or brightness back, so lighting and
    brightness are write-only on `1038:1610`.
  - Brightness scaling on `1038:1610` is applied in software by scaling the
    `R`, `G` and `B` channels before sending `0x3A` (see `0xA3` / `0x23`
    below).
- Source: [S2], [S3]

### Return to onboard lighting (`0x3B`)

- Request (Output Report, 65 bytes): `00 3B 00...`
- Response: none
- Notes:
  - Volatile: clears the direct RGB override and restores the keyboard's active
    onboard lighting profile immediately.
- Source: [S2], [S3]

### Firmware version (`0x90`)

- Request (Output Report, 65 bytes): `00 90 00...`
- Response (Input Report, 65 bytes): `00 <ASCII version string> 00...`
  (observed `4.16.8` on `1038:1610`).
- Source: [S2], [S3]

### Hardware brightness query and set (`0xA3` / `0x23`) — not supported on Gen 1 `1038:1610`

- Request tested on `1038:1610` (`MI_01`, FW `4.16.8`):
  - `00 A3 00...` (get brightness): no reply within 500 ms.
  - `00 23 02 00...` and `00 23 00 00...` (set brightness): ignored; onboard
    backlight stayed unchanged.
- Notes:
  - Matches OpenRGB [S3], which only exposes hardware brightness (`0x23`) on
    models that answer `0xA3`, and notes that direct per-key mode (`0x3A`)
    ignores hardware brightness anyway. On Gen 1 `1038:1610` we therefore do
    not send `0xA3` or `0x23`, and scale static-color RGB values in software
    instead.
- Source: [S2], [S3]

## Open questions

- OmniPoint actuation depth commands on `1038:1610` (tracked in `#42`;
  public notes mostly cover newer TKL/Gen 3 models, so a real USB capture is
  needed before sending any setter).
- Interface `MI_04` (`0xFFC1:0x0001`, `input=65`, `output=0`, `feature=0`):
  observed during enumeration; unused.

## Sources

Knowledge, not code: we cite where a fact comes from; we never copy code
from it.

- [S1] Community Apex OLED protocol notes:
  `apex-tux`, <https://github.com/not-jan/apex-tux>, and
  `ss-oled`, <https://github.com/immortal1sm/ss-oled>
  (VID `0x1038`, PID `0x1610`, interface `MI_01` / usage page `0xFFC0`, feature
  report command `0x61`, 640-byte 128×40 bitmap + trailing `0x00`); confirmed
  with our own capture (`confirmed: captures/steelseries-apex-pro.md`). In
  `apex-tux`, SSD1306 page-major packing applies only to Gen 3 keyboards, while
  our capture on `1038:1610` confirmed **row-major** packing.
- [S2] Own hardware captures on wired SteelSeries Apex Pro (`1038:1610`),
  2026-12-21 and 2026-12-22: [captures/steelseries-apex-pro.md](captures/steelseries-apex-pro.md).
- [S3] OpenRGB, <https://gitlab.com/CalcProgrammer1/OpenRGB>,
  `Controllers/SteelSeriesController/SteelSeriesApexBaseController.h` and
  `Controllers/SteelSeriesController/SteelSeriesApexController/SteelSeriesApexController.cpp`
  (read 2026-12-22; direct RGB feature command `0x3A`, onboard restore output
  command `0x3B`, firmware version query `0x90`, key ID list for Gen 1 Apex
  Pro, and `0xA3`/`0x23` brightness support check); confirmed with our own
  capture (`confirmed: captures/steelseries-apex-pro.md`).
