//! Driver for SteelSeries Apex keyboards with an OLED display.
//!
//! The protocol facts it relies on are written down, with sources, in
//! `docs/protocols/steelseries.md`.

#![forbid(unsafe_code)]

mod discovery;
mod driver;
mod models;
mod protocol;

pub use discovery::{find_keyboards, find_keyboards_except, find_keyboards_noting};
pub use driver::SteelSeriesKeyboard;
pub use models::{
    MODELS, Model, OLED_USAGE, OLED_USAGE_PAGE, VENDOR_APP_PROCESSES, VENDOR_ID,
    is_oled_collection, model_for,
};
pub use protocol::{
    OLED_COMMAND, OLED_PIXELS_LEN, OLED_REPORT_ID, OLED_REPORT_LEN, encode_oled_frame,
};
