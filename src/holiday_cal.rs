//! The "Holidays" calendar: public holidays of a country (computed offline by
//! [`crate::holidays`]) kept as a read-only calendar under "Other calendars".
//!
//! The calendar is regenerated (never through undo history) when the country, the language
//! or the year changes; its `source` remembers what it was made from.

use chrono::{Datelike, Duration, NaiveDate};

use crate::model::{CalIcon, Calendar, Data, Event, HolidayPref, Id, Lang, Priority, Repeat};

/// Prefix of the holidays calendar's `source`.
const SOURCE: &str = "holidays:";

/// Is this the holidays calendar?
pub fn is_holidays(c: &Calendar) -> bool {
    c.source.as_deref().is_some_and(|s| s.starts_with(SOURCE))
}

/// The country for a time zone (supported countries only) — the best hint in a browser.
pub fn country_from_zone(zone: &str) -> Option<&'static str> {
    let z = zone.trim();
    let exact: &[(&str, &str)] = &[
        ("Europe/Brussels", "BE"),
        ("Europe/Amsterdam", "NL"),
        ("Europe/Luxembourg", "LU"),
        ("Europe/Berlin", "DE"),
        ("Europe/Busingen", "DE"),
        ("Europe/Vienna", "AT"),
        ("Europe/Zurich", "CH"),
        ("Europe/Paris", "FR"),
        ("Europe/Madrid", "ES"),
        ("Africa/Ceuta", "ES"),
        ("Atlantic/Canary", "ES"),
        ("Europe/Rome", "IT"),
        ("Europe/Lisbon", "PT"),
        ("Atlantic/Madeira", "PT"),
        ("Atlantic/Azores", "PT"),
        ("Europe/Warsaw", "PL"),
        ("Europe/Dublin", "IE"),
        ("Europe/London", "GB"),
        ("Europe/Kyiv", "UA"),
        ("Europe/Kiev", "UA"),
        ("Europe/Uzhgorod", "UA"),
        ("Europe/Zaporozhye", "UA"),
        ("Europe/Moscow", "RU"),
        ("Europe/Kaliningrad", "RU"),
        ("Europe/Samara", "RU"),
        ("Europe/Volgograd", "RU"),
        ("Europe/Saratov", "RU"),
        ("Europe/Ulyanovsk", "RU"),
        ("Europe/Astrakhan", "RU"),
        ("Europe/Kirov", "RU"),
        ("America/Toronto", "CA"),
        ("America/Vancouver", "CA"),
        ("America/Edmonton", "CA"),
        ("America/Winnipeg", "CA"),
        ("America/Halifax", "CA"),
        ("America/St_Johns", "CA"),
        ("America/Regina", "CA"),
        ("America/Montreal", "CA"),
        ("America/Moncton", "CA"),
        ("America/Whitehorse", "CA"),
        ("America/Yellowknife", "CA"),
        ("America/Iqaluit", "CA"),
        ("America/Glace_Bay", "CA"),
        ("America/Goose_Bay", "CA"),
        ("America/Dawson_Creek", "CA"),
        ("America/Swift_Current", "CA"),
        ("Pacific/Honolulu", "US"),
        ("America/Anchorage", "US"),
        ("America/Phoenix", "US"),
        ("America/Puerto_Rico", "US"),
    ];
    if let Some((_, c)) = exact.iter().find(|(name, _)| *name == z) {
        return Some(c);
    }
    let russian_asia = [
        "Asia/Yekaterinburg", "Asia/Omsk", "Asia/Novosibirsk", "Asia/Barnaul", "Asia/Tomsk", "Asia/Novokuznetsk",
        "Asia/Krasnoyarsk", "Asia/Irkutsk", "Asia/Chita", "Asia/Yakutsk", "Asia/Khandyga", "Asia/Vladivostok",
        "Asia/Ust-Nera", "Asia/Magadan", "Asia/Sakhalin", "Asia/Srednekolymsk", "Asia/Kamchatka", "Asia/Anadyr",
    ];
    if russian_asia.contains(&z) {
        return Some("RU");
    }
    let kz = ["Asia/Almaty", "Asia/Qostanay", "Asia/Aqtobe", "Asia/Aqtau", "Asia/Atyrau", "Asia/Oral", "Asia/Qyzylorda"];
    if kz.contains(&z) {
        return Some("KZ");
    }
    // The remaining US zones (New_York, Chicago, Denver, Los_Angeles, Detroit, Indiana/…).
    let us = ["America/New_York", "America/Chicago", "America/Denver", "America/Los_Angeles", "America/Detroit", "America/Boise", "America/Juneau", "America/Sitka", "America/Nome", "America/Adak", "America/Menominee"];
    if us.contains(&z) || z.starts_with("America/Indiana/") || z.starts_with("America/Kentucky/") || z.starts_with("America/North_Dakota/") {
        return Some("US");
    }
    None
}

/// The country of this device: the system's region (macOS / Windows "Region" setting, browser
/// locale), else its time zone. Cached — it doesn't change while running.
pub fn system_country() -> Option<&'static str> {
    use std::sync::OnceLock;
    static C: OnceLock<Option<&'static str>> = OnceLock::new();
    *C.get_or_init(|| {
        // macOS: "en_US@rg=bezzzz" → BE (the Region setting wins over the language's country).
        #[cfg(target_os = "macos")]
        {
            let id = objc2_foundation::NSLocale::currentLocale().localeIdentifier().to_string();
            if let Some(c) = crate::holidays::country_from_locale(&id) {
                return Some(c);
            }
        }
        #[cfg(target_os = "macos")]
        {
            if let Ok(out) = std::process::Command::new("defaults").args(["read", "-g", "AppleLocale"]).output() {
                let tag = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if let Some(c) = crate::holidays::country_from_locale(&tag) {
                    return Some(c);
                }
            }
        }
        // Windows: Settings → Time & language → Region → "Country or region".
        #[cfg(windows)]
        {
            // A bare region code ("BE"): give it an undetermined language to read as a locale.
            if let Some(c) = crate::win::system_country().and_then(|r| crate::holidays::country_from_locale(&format!("und-{r}"))) {
                return Some(c);
            }
        }
        // In a browser the language often names the wrong country ("en-US" in Belgium):
        // the time zone is the better hint there.
        if let Some(c) = crate::platform::system_time_zone().as_deref().and_then(country_from_zone) {
            return Some(c);
        }
        crate::platform::system_lang().as_deref().and_then(crate::holidays::country_from_locale)
    })
}

/// The country whose holidays to show for these settings (None = off / unknown).
pub fn chosen_country(pref: &HolidayPref) -> Option<String> {
    match pref {
        HolidayPref::Off => None,
        HolidayPref::Country(c) => Some(c.clone()),
        HolidayPref::Auto => system_country().map(str::to_string),
    }
}

/// What the calendar should have been made from: "holidays:BE:ru:2026".
fn signature(country: &str, lang: Lang, year: i32) -> String {
    format!("{SOURCE}{country}:{}:{year}", lang.code())
}

/// The calendar's name, e.g. "Holidays · Belgium".
pub fn calendar_title(lang: Lang, country: &str) -> String {
    crate::i18n::tr(lang).holidays_in.replace("{c}", crate::holidays::country_name(country, lang.code()))
}

/// Bring the holidays calendar in line with `country` (None removes it). Returns whether
/// anything changed. Holidays of last year, this year and the next two are kept.
pub fn sync(d: &mut Data, country: Option<&str>, lang: Lang, today: NaiveDate) -> bool {
    let year = today.year();
    let existing = d.calendars.iter().position(is_holidays);
    let Some(country) = country.filter(|c| crate::holidays::COUNTRIES.contains(c)) else {
        // Off: drop the calendar and its days.
        let Some(i) = existing else { return false };
        let id = d.calendars[i].id;
        d.calendars.remove(i);
        d.events.retain(|e| e.calendar != id);
        d.settings.hidden_calendars.retain(|h| *h != id);
        if d.settings.focus_calendar == Some(id) {
            d.settings.focus_calendar = None;
        }
        return true;
    };
    let sig = signature(country, lang, year);
    if let Some(i) = existing {
        let c = &d.calendars[i];
        if c.source.as_deref() == Some(sig.as_str()) && c.read_only && c.other {
            return false;
        }
    }
    let title = calendar_title(lang, country);
    let id: Id = match existing {
        Some(i) => {
            let c = &mut d.calendars[i];
            c.name = title;
            c.source = Some(sig);
            // Always Mono's own, read-only list (it is regenerated: nothing typed into it would last).
            c.read_only = true;
            c.other = true;
            c.id
        }
        None => {
            let id = d.new_id();
            let color = d.free_color();
            d.calendars.push(Calendar {
                id,
                name: title,
                kind: None,
                color,
                icon: CalIcon::Star,
                other: true,
                read_only: true,
                source: Some(sig),
                ..Default::default()
            });
            id
        }
    };
    d.events.retain(|e| e.calendar != id);
    let t = crate::i18n::tr(lang);
    for y in (year - 1)..=(year + 2) {
        for h in crate::holidays::holidays(country, y) {
            let start = h.date.and_hms_opt(0, 0, 0).unwrap_or_default();
            let eid = d.new_id();
            d.events.push(Event {
                id: eid,
                title: crate::holidays::name(h.key, lang.code()).to_string(),
                notes: if h.day_off { t.holiday_day_off.to_string() } else { String::new() },
                location: String::new(),
                start,
                end: start + Duration::days(1),
                all_day: true,
                calendar: id,
                repeat: Repeat::None,
                repeat_until: None,
                exdates: vec![],
                task: None,
                priority: Priority::None,
                reminder: None,
                more_reminders: vec![],
                day_reminders: vec![],
            });
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zones_to_countries() {
        assert_eq!(country_from_zone("Europe/Brussels"), Some("BE"));
        assert_eq!(country_from_zone("America/Toronto"), Some("CA"));
        assert_eq!(country_from_zone("America/New_York"), Some("US"));
        assert_eq!(country_from_zone("America/Indiana/Indianapolis"), Some("US"));
        assert_eq!(country_from_zone("Asia/Vladivostok"), Some("RU"));
        assert_eq!(country_from_zone("Asia/Tokyo"), None);
    }

    #[test]
    fn sync_adds_updates_and_removes() {
        let mut d = Data::default();
        d.migrate(&Default::default());
        let today = NaiveDate::from_ymd_opt(2026, 11, 16).unwrap();
        assert!(sync(&mut d, Some("BE"), Lang::En, today));
        let cal = d.calendars.iter().find(|c| is_holidays(c)).cloned().unwrap();
        assert!(cal.read_only && cal.other);
        let n = d.events.iter().filter(|e| e.calendar == cal.id).count();
        assert!(n >= 4 * 10, "four years of Belgian holidays, got {n}");
        let christmas = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
        assert!(d.events.iter().any(|e| e.calendar == cal.id && e.start.date() == christmas && e.all_day));
        // Nothing to do the second time.
        assert!(!sync(&mut d, Some("BE"), Lang::En, today));
        // Another language: same calendar, new names.
        assert!(sync(&mut d, Some("BE"), Lang::Ru, today));
        assert_eq!(d.calendars.iter().filter(|c| is_holidays(c)).count(), 1);
        assert_eq!(d.calendars.iter().find(|c| is_holidays(c)).unwrap().id, cal.id);
        // Off: gone, with its days.
        assert!(sync(&mut d, None, Lang::Ru, today));
        assert!(!d.calendars.iter().any(is_holidays));
        assert!(!d.events.iter().any(|e| e.calendar == cal.id));
        // Unknown country = off.
        assert!(!sync(&mut d, Some("ZZ"), Lang::En, today));
    }
}
