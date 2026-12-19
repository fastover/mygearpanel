//! English texts, the source of every translation.

use crate::{Language, PluralCategory, Strings};

/// Every text in English.
pub(crate) const EN: Strings = Strings {
    version,
    devices: "Devices",
    no_devices: "No supported devices found.",
    no_devices_hint: "Plug in a supported mouse, keyboard or headset; it shows up here.",
    about: "About",
    about_description: "One lightweight app for the settings of your mouse, keyboard and \
                        headset, whatever the brand. Open source under GPL-3.0-or-later.",
    language: "Language",

    check_for_updates: "Check for updates",
    checking_for_updates: "Checking for updates...",
    check_again: "Check again",
    asking_github: "Asking GitHub Releases...",
    update_no_releases: "No releases have been published yet.",
    update_up_to_date: "OmniGear is up to date.",
    update_available,
    update_failed,

    gallery_title: "Component gallery",
    gallery_subtitle: "Every reusable element of omnigear-ui, with sample values",
    gallery_tabs: ["Overview", "Performance", "Lighting", "Buttons"],
    wired: "Wired",
    sensitivity: "Sensitivity",
    unit_dpi: "DPI",
    dpi_stage,
    dpi_hint: "Lower values give finer aim, higher values faster turns.",
    polling_rate: "Polling rate",
    unit_hz: "Hz",
    report_interval,
    polling_rate_hint: "Higher rates react sooner and use more battery.",
    battery: "Battery",
    battery_time_left,
    discharging: "Discharging",
    headset: "Headset",
    charging: "Charging",
    charging_full_in,
    buttons: "Buttons",
    apply: "Apply",
    reset: "Reset",
    disabled: "Disabled",
    show_all_settings: "Show all settings",
};

fn version(version: &str) -> String {
    format!("Version {version}")
}

fn update_available(version: &str) -> String {
    format!("OmniGear {version} is available.")
}

fn update_failed(reason: &str) -> String {
    format!("Could not check for updates: {reason}")
}

fn dpi_stage(stage: usize, count: usize) -> String {
    format!("Stage {stage} of {count}")
}

fn report_interval(ms: f64) -> String {
    format!("A report every {ms} ms")
}

fn battery_time_left(hours: u32) -> String {
    format!("About {} left", self::hours(hours))
}

fn charging_full_in(hours: u32) -> String {
    format!("Charging, full in about {}", self::hours(hours))
}

/// Returns `count` followed by "hour" or "hours".
fn hours(count: u32) -> String {
    let unit = match Language::English.plural(count.into()) {
        PluralCategory::One => "hour",
        PluralCategory::Few | PluralCategory::Many | PluralCategory::Other => "hours",
    };
    format!("{count} {unit}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_picks_singular_only_for_one() {
        assert_eq!(hours(1), "1 hour");
        assert_eq!(hours(2), "2 hours");
        assert_eq!(hours(0), "0 hours");
    }

    #[test]
    fn report_interval_keeps_decimal_point() {
        let text = report_interval(0.5);

        assert_eq!(text, "A report every 0.5 ms");
    }
}
