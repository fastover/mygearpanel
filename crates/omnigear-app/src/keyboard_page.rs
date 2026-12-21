//! The settings of the selected keyboard on the main page.
//!
//! Composes `omnigear_ui` widgets only; every text comes from `Strings`.
//! When the keyboard is not connected, controls stay visible and disabled.

use omnigear_i18n::Strings;
use omnigear_ui::widget::{Card, Label, SegmentedControl, Switch};
use omnigear_ui::{Align, Element, Length, Space, TextRole};

use crate::app::Msg;
use crate::devices::DeviceView;
use crate::oled::{MAX_ACTIVE_METRICS, OledConfig, OledInterval, OledMetric};

/// Returns the settings cards of the keyboard `view`.
pub(crate) fn settings(view: &DeviceView, config: &OledConfig, strings: &Strings) -> Element<Msg> {
    let enabled = view.connection.is_some();
    let mut cards = Vec::new();
    if view.capabilities.oled.is_some() {
        cards.push(oled_card(view, config, enabled, strings).width(Length::Fill));
    }
    let row = Element::row(cards).spacing(Space::Xl).align(Align::Start);
    if enabled {
        return row;
    }
    Element::column(vec![
        Label::new(strings.not_connected_hint)
            .role(TextRole::Muted)
            .into(),
        row,
    ])
    .spacing(Space::M)
}

/// Returns the OLED live display card: master on/off switch, refresh interval
/// picker and metric toggles (up to [`MAX_ACTIVE_METRICS`]).
fn oled_card(
    view: &DeviceView,
    config: &OledConfig,
    enabled: bool,
    strings: &Strings,
) -> Element<Msg> {
    let key = view.key;
    let master = Switch::new(strings.oled_live_stats, config.enabled);
    let master = if enabled {
        master.on_toggle(Msg::SetOledEnabled(key, !config.enabled))
    } else {
        master
    };

    let selected_interval = OledInterval::ALL
        .iter()
        .position(|&interval| interval == config.interval)
        .unwrap_or(0);
    let interval_picker = SegmentedControl::new(
        OledInterval::ALL
            .into_iter()
            .map(|interval| (interval.to_string(), Msg::SetOledInterval(key, interval))),
        selected_interval,
    )
    .enabled(enabled && config.enabled);

    let full = config.metrics().len() >= MAX_ACTIVE_METRICS;
    let mut metrics_column = vec![
        Label::new(strings.oled_metrics)
            .role(TextRole::Caption)
            .into(),
    ];
    for metric in OledMetric::ALL {
        let on = config.contains(metric);
        let switch = Switch::new(metric_label(metric, strings), on);
        let can_toggle = enabled && config.enabled && (on || !full);
        metrics_column.push(
            if can_toggle {
                switch.on_toggle(Msg::ToggleOledMetric(key, metric))
            } else {
                switch
            }
            .into(),
        );
    }

    Card::new()
        .title(strings.oled_display)
        .child(master)
        .child(
            Element::column(vec![
                Label::new(strings.oled_refresh_interval)
                    .role(TextRole::Caption)
                    .into(),
                interval_picker.into(),
            ])
            .spacing(Space::S),
        )
        .child(Element::column(metrics_column).spacing(Space::S))
        .child(Label::new(strings.oled_stay_light_hint).role(TextRole::Muted))
        .into()
}

/// Returns the translated label for `metric`.
fn metric_label(metric: OledMetric, strings: &Strings) -> &'static str {
    match metric {
        OledMetric::Clock => strings.oled_metric_clock,
        OledMetric::DeviceBattery => strings.oled_metric_battery,
        OledMetric::CpuLoad => strings.oled_metric_cpu_load,
        OledMetric::RamUsage => strings.oled_metric_ram,
        OledMetric::GpuTemp => strings.oled_metric_gpu_temp,
    }
}
