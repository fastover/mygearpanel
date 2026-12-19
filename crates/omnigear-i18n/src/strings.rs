//! The list of every text of the user interface.
//!
//! The doc comment of each field is written for translators: it says where
//! the text appears and gives the English original.

/// Every text of the user interface in one language.
///
/// Get the texts of a language with [`Language::strings`](crate::Language::strings).
/// A new text is a new field here, filled in every language in the same
/// change (CONTRIBUTING.md, "Translations").
#[derive(Debug)]
pub struct Strings {
    // Main page.
    /// Caption at the top right of the main page, with the app version:
    /// "Version 0.1.0".
    pub version: fn(&str) -> String,
    /// Caption above the list of connected devices: "Devices".
    pub devices: &'static str,
    /// First line of the card shown when no device is connected: "No
    /// supported devices found."
    pub no_devices: &'static str,
    /// Second line of that card, telling the user what to do: "Plug in a
    /// supported mouse, keyboard or headset; it shows up here."
    pub no_devices_hint: &'static str,
    /// Title of the card with app information: "About".
    pub about: &'static str,
    /// What the app is, in the "About" card: "One lightweight app for the
    /// settings of your mouse, keyboard and headset, whatever the brand. Open
    /// source under GPL-3.0-or-later."
    pub about_description: &'static str,
    /// Label next to the language picker: "Language".
    pub language: &'static str,

    // Update check.
    /// Button that starts the update check: "Check for updates".
    pub check_for_updates: &'static str,
    /// The same button, disabled while the check runs: "Checking for
    /// updates...".
    pub checking_for_updates: &'static str,
    /// The same button after a check, to run it again: "Check again".
    pub check_again: &'static str,
    /// Status next to the button while the check runs: "Asking GitHub
    /// Releases..." (GitHub Releases is a product name).
    pub asking_github: &'static str,
    /// Result of the check when nothing was ever released: "No releases have
    /// been published yet."
    pub update_no_releases: &'static str,
    /// Result of the check when the running version is the newest: "OmniGear
    /// is up to date."
    pub update_up_to_date: &'static str,
    /// Result of the check when a newer version exists, with that version:
    /// "OmniGear 0.2.0 is available."
    pub update_available: fn(&str) -> String,
    /// Result of the check when it failed, with the technical reason (in
    /// English): "Could not check for updates: no internet connection".
    pub update_failed: fn(&str) -> String,

    // Gallery page (sample values for developers, still translated so the
    // longest texts of every language can be checked there).
    /// Title of the gallery page: "Component gallery".
    pub gallery_title: &'static str,
    /// Caption next to the gallery title: "Every reusable element of
    /// omnigear-ui, with sample values" (omnigear-ui is a crate name).
    pub gallery_subtitle: &'static str,
    /// Tabs of a sample device page: "Overview", "Performance", "Lighting",
    /// "Buttons".
    pub gallery_tabs: [&'static str; 4],
    /// Detail of a device connected with a cable: "Wired".
    pub wired: &'static str,
    /// Mouse sensitivity, as a tile caption and a card title: "Sensitivity".
    pub sensitivity: &'static str,
    /// Unit of mouse sensitivity: "DPI".
    pub unit_dpi: &'static str,
    /// Which DPI step is active, e.g. "Stage 3 of 4".
    pub dpi_stage: fn(usize, usize) -> String,
    /// Note under the DPI choices: "Lower values give finer aim, higher
    /// values faster turns."
    pub dpi_hint: &'static str,
    /// How often the mouse reports, as a tile caption and a card title:
    /// "Polling rate".
    pub polling_rate: &'static str,
    /// Unit of the polling rate: "Hz".
    pub unit_hz: &'static str,
    /// Time between two reports in milliseconds, e.g. "A report every 0.5
    /// ms" (use the decimal separator of the language).
    pub report_interval: fn(f64) -> String,
    /// Note under the polling rate choices: "Higher rates react sooner and
    /// use more battery."
    pub polling_rate_hint: &'static str,
    /// Battery, as a tile caption and a card title: "Battery".
    pub battery: &'static str,
    /// How long the battery lasts, in hours: "About 70 hours left".
    pub battery_time_left: fn(u32) -> String,
    /// A battery that is in use and not charging: "Discharging".
    pub discharging: &'static str,
    /// The kind of device "headset": "Headset".
    pub headset: &'static str,
    /// Title of the card about charging: "Charging".
    pub charging: &'static str,
    /// A charging battery with the hours until full: "Charging, full in
    /// about 1 hour".
    pub charging_full_in: fn(u32) -> String,
    /// Title of the card with sample buttons: "Buttons".
    pub buttons: &'static str,
    /// Button that saves changed settings: "Apply".
    pub apply: &'static str,
    /// Button that undoes changed settings: "Reset".
    pub reset: &'static str,
    /// Sample of a button that cannot be clicked: "Disabled".
    pub disabled: &'static str,
    /// Link to every setting of a device: "Show all settings".
    pub show_all_settings: &'static str,
}
