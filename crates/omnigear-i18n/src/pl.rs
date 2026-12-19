//! Polish texts.

use crate::{Language, PluralCategory, Strings};

/// Every text in Polish.
pub(crate) const PL: Strings = Strings {
    version,
    devices: "Urządzenia",
    no_devices: "Nie znaleziono obsługiwanych urządzeń.",
    no_devices_hint: "Podłącz obsługiwaną mysz, klawiaturę lub słuchawki – pojawią się tutaj.",
    about: "O programie",
    about_description: "Jedna lekka aplikacja do ustawień myszy, klawiatury i słuchawek, \
                        bez względu na producenta. Otwarte oprogramowanie na licencji \
                        GPL-3.0-or-later.",
    language: "Język",

    check_for_updates: "Sprawdź aktualizacje",
    checking_for_updates: "Sprawdzanie aktualizacji...",
    check_again: "Sprawdź ponownie",
    asking_github: "Łączenie z GitHub Releases...",
    update_no_releases: "Nie opublikowano jeszcze żadnej wersji.",
    update_up_to_date: "Masz najnowszą wersję OmniGear.",
    update_available,
    update_failed,

    gallery_title: "Galeria komponentów",
    gallery_subtitle: "Wszystkie wspólne elementy omnigear-ui z przykładowymi wartościami",
    gallery_tabs: ["Przegląd", "Wydajność", "Podświetlenie", "Przyciski"],
    wired: "Przewodowo",
    sensitivity: "Czułość",
    unit_dpi: "DPI",
    dpi_stage,
    dpi_hint: "Niższe wartości dają precyzyjniejsze celowanie, wyższe – szybsze obroty.",
    polling_rate: "Częstotliwość raportowania",
    unit_hz: "Hz",
    report_interval,
    polling_rate_hint: "Wyższa częstotliwość to szybsza reakcja, ale i większe zużycie baterii.",
    battery: "Bateria",
    battery_time_left,
    discharging: "Rozładowuje się",
    headset: "Słuchawki",
    charging: "Ładowanie",
    charging_full_in,
    buttons: "Przyciski",
    apply: "Zastosuj",
    reset: "Przywróć",
    disabled: "Nieaktywny",
    show_all_settings: "Pokaż wszystkie ustawienia",
};

fn version(version: &str) -> String {
    format!("Wersja {version}")
}

fn update_available(version: &str) -> String {
    format!("Dostępna jest nowa wersja: OmniGear {version}.")
}

fn update_failed(reason: &str) -> String {
    format!("Nie udało się sprawdzić aktualizacji: {reason}")
}

fn dpi_stage(stage: usize, count: usize) -> String {
    format!("Poziom {stage} z {count}")
}

fn report_interval(ms: f64) -> String {
    // Polish writes a decimal comma: 0,5 ms.
    let ms = ms.to_string().replace('.', ",");
    format!("Raport co {ms} ms")
}

fn battery_time_left(hours: u32) -> String {
    format!("Wystarczy jeszcze na ok. {}", self::hours(hours))
}

fn charging_full_in(hours: u32) -> String {
    format!("Ładuje się, pełna za ok. {}", self::hours(hours))
}

/// Returns `count` followed by "godzinę", "godziny" or "godzin".
///
/// These are the accusative forms that follow "na" and "za" ("na 1
/// godzinę", "za 2 godziny", "za 5 godzin").
fn hours(count: u32) -> String {
    let unit = match Language::Polish.plural(count.into()) {
        PluralCategory::One => "godzinę",
        PluralCategory::Few => "godziny",
        PluralCategory::Many | PluralCategory::Other => "godzin",
    };
    format!("{count} {unit}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_picks_one_few_and_many_forms() {
        assert_eq!(hours(1), "1 godzinę");
        assert_eq!(hours(3), "3 godziny");
        assert_eq!(hours(5), "5 godzin");
        assert_eq!(hours(12), "12 godzin");
        assert_eq!(hours(22), "22 godziny");
    }

    #[test]
    fn report_interval_uses_decimal_comma() {
        let text = report_interval(0.5);

        assert_eq!(text, "Raport co 0,5 ms");
    }
}
