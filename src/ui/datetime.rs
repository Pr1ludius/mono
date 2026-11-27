//! Date and time fields written the way the rest of Mono writes them: in its language and on
//! its 12 / 24-hour clock. (A native `<input type=date|time>` follows the browser's or the
//! system's own language instead: a Russian Mono on an English Mac showed "11/18/2026" and
//! "02:30 PM" beside "14:30 – 15:30".)

use chrono::{Datelike, NaiveDate, NaiveTime, Timelike};
use dioxus::prelude::*;

use crate::cal::{add_months, first_of_month, month_grid, weekdays};
use crate::i18n::{fmt_day_short, month_name, wd_narrow};
use crate::model::Lang;
use crate::state::use_app;
use crate::ui::icons::{Icon, I};

/// A time as a field shows it: "14:30" / "2:30 PM".
pub fn time_text(t: NaiveTime, h24: bool) -> String {
    if h24 {
        format!("{:02}:{:02}", t.hour(), t.minute())
    } else {
        let (pm, h) = t.hour12();
        format!("{h}:{:02} {}", t.minute(), if pm { "PM" } else { "AM" })
    }
}

/// What was typed into a time field, on either clock whatever the setting: "14:30", "1430",
/// "14.30", "14h30", "9", "930", "2:30 pm", "2pm", "12 a.m.". None if it isn't a time.
pub fn parse_time_text(s: &str) -> Option<NaiveTime> {
    let mut s: String = s.trim().to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    let mut half = None;
    for (suffix, pm) in [("a.m.", false), ("p.m.", true), ("am", false), ("pm", true), ("a", false), ("p", true)] {
        if let Some(rest) = s.strip_suffix(suffix) {
            s = rest.to_string();
            half = Some(pm);
            break;
        }
    }
    let digits = |x: &str| !x.is_empty() && x.len() <= 2 && x.chars().all(|c| c.is_ascii_digit());
    let (h, m): (u32, u32) = match s.find([':', '.', 'h']) {
        Some(i) => {
            let (a, b) = (&s[..i], &s[i + 1..]);
            if !digits(a) || !(b.is_empty() || (b.len() == 2 && digits(b))) {
                return None;
            }
            (a.parse().ok()?, if b.is_empty() { 0 } else { b.parse().ok()? })
        }
        None => {
            if s.is_empty() || !s.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            match s.len() {
                1 | 2 => (s.parse().ok()?, 0),
                3 => (s[..1].parse().ok()?, s[1..].parse().ok()?),
                4 => (s[..2].parse().ok()?, s[2..].parse().ok()?),
                _ => return None,
            }
        }
    };
    let h = match half {
        None => h,
        Some(_) if !(1..=12).contains(&h) => return None,
        Some(pm) => h % 12 + if pm { 12 } else { 0 },
    };
    NaiveTime::from_hms_opt(h, m, 0)
}

/// Round 32 — a time typed on a phone's number pad (a touch screen: the field asks for it, see
/// [`TimeField`]). The pad has digits and the decimal separator only: its comma ("14,30") is read
/// as the colon too, and on the 12-hour clock, where "pm" can't be typed there, a time written
/// without its half of the day keeps the one the field had ("315" in a field showing "2:30 PM":
/// 3:15 PM). 12 stays noon; "0:30", "1430" or an "a" / "p" typed with a keyboard read as always.
pub fn parse_time_touch(s: &str, was: NaiveTime, h24: bool) -> Option<NaiveTime> {
    let s = s.replace(',', ":");
    let t = parse_time_text(&s)?;
    let low = s.to_lowercase();
    let typed_h = low.trim().trim_start_matches('0');
    if h24 || low.contains('a') || low.contains('p') || !(1..=11).contains(&t.hour()) || typed_h.is_empty() {
        return Some(t);
    }
    // (Only an hour written 1-11: "13", "0" or "00:30" are the 24-hour clock's own.)
    if s.trim().starts_with('0') {
        return Some(t);
    }
    Some(if was.hour() >= 12 { t + chrono::Duration::hours(12) } else { t })
}

/// ↑ / ↓ in a time field: on to the next / back to the previous five minutes, within the day.
pub fn step_time(t: NaiveTime, up: bool) -> NaiveTime {
    let m = (t.hour() * 60 + t.minute()) as i64;
    let n = if up { (m / 5 + 1) * 5 } else { (m + 4) / 5 * 5 - 5 };
    if !(0..24 * 60).contains(&n) {
        return t;
    }
    NaiveTime::from_hms_opt((n / 60) as u32, (n % 60) as u32, 0).unwrap_or(t)
}

/// A date as a field shows it: "Ср, 18 ноя"; with the year when it isn't this year's.
pub fn date_text(lang: Lang, d: NaiveDate, today: NaiveDate) -> String {
    let s = fmt_day_short(lang, d);
    if d.year() == today.year() {
        s
    } else {
        format!("{s} {}", d.year())
    }
}

/// A time typed as text on Mono's clock. It commits on Enter or blur only, so re-renders
/// never fight the typing; ↑ / ↓ step five minutes; Esc puts back what was there; anything
/// that isn't a time is put back too.
#[component]
pub fn TimeField(value: NaiveTime, on_commit: EventHandler<NaiveTime>, #[props(default)] class: String, on_focus: Option<EventHandler<()>>) -> Element {
    let h24 = use_app().h24();
    // Round 32 — a touch screen: the number pad (with its decimal separator), and what it can type
    // read as a time (parse_time_touch). Elsewhere a text field, as before.
    let touch = crate::platform::touch_only();
    let parse = move |s: &str| if touch { parse_time_touch(s, value, h24) } else { parse_time_text(s) };
    let text = time_text(value, h24);
    let mut draft = use_signal(|| text.clone());
    let mut focused = use_signal(|| false);
    // Follow outside changes while the field isn't being edited.
    let mut last = use_signal(|| text.clone());
    if *last.peek() != text {
        last.set(text.clone());
        if !*focused.peek() {
            draft.set(text.clone());
        }
    }
    let same = move |t: NaiveTime| (t.hour(), t.minute()) == (value.hour(), value.minute());
    let commit = move || {
        let typed = parse(&draft.peek());
        if let Some(t) = typed.filter(|t| !same(*t)) {
            on_commit.call(t);
        }
        typed
    };
    rsx! {
        input {
            class: "time-field {class}",
            class: if !h24 { "h12" },
            r#type: "text",
            inputmode: if touch { Some("decimal") } else { None },
            autocomplete: "off",
            spellcheck: "false",
            value: "{draft}",
            onfocus: move |_| {
                focused.set(true);
                if let Some(f) = on_focus {
                    f.call(());
                }
            },
            oninput: move |e| draft.set(e.value()),
            onblur: move |_| {
                focused.set(false);
                commit();
                let v = last.peek().clone();
                draft.set(v);
            },
            onkeydown: move |e: KeyboardEvent| match e.key() {
                Key::Enter => {
                    // Written out the usual way ("930" → "09:30"), or back to what it was.
                    let shown = commit().map(|t| time_text(t, h24)).unwrap_or_else(|| last.peek().clone());
                    draft.set(shown);
                }
                Key::ArrowUp | Key::ArrowDown => {
                    e.prevent_default();
                    let from = parse(&draft.peek()).unwrap_or(value);
                    draft.set(time_text(step_time(from, e.key() == Key::ArrowUp), h24));
                }
                Key::Escape => {
                    let v = last.peek().clone();
                    draft.set(v);
                }
                _ => {}
            },
        }
    }
}

/// A date in Mono's words; a click opens (or closes) Mono's own month, [`DatePicker`], which
/// the caller shows under the row. `empty`: what it says without a date.
#[component]
pub fn DateField(value: Option<NaiveDate>, open: bool, on_toggle: EventHandler<()>, #[props(default)] empty: String) -> Element {
    let app = use_app();
    let text = value.map(|d| date_text(app.lang(), d, app.today())).unwrap_or(empty);
    rsx! {
        button {
            class: "date-field",
            class: if open { "open" },
            class: if value.is_none() { "empty" },
            "aria-expanded": "{open}",
            onclick: move |_| on_toggle.call(()),
            "{text}"
        }
    }
}

/// Mono's month for picking a date: the chosen day filled, today ringed, days before `min`
/// unavailable. Opens on the chosen day's month (else today's, or `min`'s if that is later).
#[component]
pub fn DatePicker(value: Option<NaiveDate>, #[props(default)] min: Option<NaiveDate>, on_pick: EventHandler<NaiveDate>) -> Element {
    let app = use_app();
    let lang = app.lang();
    let monday = app.monday();
    let today = app.today();
    let mut shown = use_signal(|| first_of_month(value.unwrap_or_else(|| min.map_or(today, |m| m.max(today)))));
    let base = shown();
    let first_ok = min.map(first_of_month);
    rsx! {
        div { class: "date-pick",
            div { class: "mini-head",
                span { class: "mini-title", "{month_name(lang, base.month())} " span { class: "mini-year", "{base.year()}" } }
                div { class: "mini-nav",
                    button {
                        class: "icon-btn sm",
                        disabled: first_ok.is_some_and(|f| base <= f),
                        onclick: move |_| shown.set(add_months(base, -1)),
                        Icon { i: I::ChevronLeft, size: 14.0 }
                    }
                    button { class: "icon-btn sm", onclick: move |_| shown.set(add_months(base, 1)), Icon { i: I::ChevronRight, size: 14.0 } }
                }
            }
            div { class: "mini-grid",
                for wd in weekdays(monday) { span { class: "mini-wd", "{wd_narrow(lang, wd)}" } }
                for d in month_grid(base, monday) {
                    button {
                        key: "{d}",
                        class: "mini-day",
                        class: if d.month() != base.month() { "out" },
                        class: if d == today { "now" },
                        class: if Some(d) == value { "sel" },
                        disabled: min.is_some_and(|m| d < m),
                        onclick: move |_| on_pick.call(d),
                        "{d.day()}"
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn times_read_as_mono_writes_them() {
        assert_eq!(time_text(t(14, 30), true), "14:30");
        assert_eq!(time_text(t(9, 5), true), "09:05");
        assert_eq!(time_text(t(14, 30), false), "2:30 PM");
        assert_eq!(time_text(t(0, 0), false), "12:00 AM");
        assert_eq!(time_text(t(12, 15), false), "12:15 PM");
        // What a field shows reads back as the same time, on both clocks.
        for (h, m) in [(0, 0), (0, 5), (9, 30), (11, 59), (12, 0), (12, 45), (13, 0), (23, 55)] {
            assert_eq!(parse_time_text(&time_text(t(h, m), true)), Some(t(h, m)));
            assert_eq!(parse_time_text(&time_text(t(h, m), false)), Some(t(h, m)));
        }
    }

    #[test]
    fn typed_times_on_either_clock() {
        assert_eq!(parse_time_text("14:30"), Some(t(14, 30)));
        assert_eq!(parse_time_text(" 1430 "), Some(t(14, 30)));
        assert_eq!(parse_time_text("14.30"), Some(t(14, 30)));
        assert_eq!(parse_time_text("14h30"), Some(t(14, 30)));
        assert_eq!(parse_time_text("14h"), Some(t(14, 0)));
        assert_eq!(parse_time_text("9"), Some(t(9, 0)));
        assert_eq!(parse_time_text("930"), Some(t(9, 30)));
        assert_eq!(parse_time_text("0:00"), Some(t(0, 0)));
        assert_eq!(parse_time_text("2:30 pm"), Some(t(14, 30)));
        assert_eq!(parse_time_text("2:30PM"), Some(t(14, 30)));
        assert_eq!(parse_time_text("2pm"), Some(t(14, 0)));
        assert_eq!(parse_time_text("2 p.m."), Some(t(14, 0)));
        assert_eq!(parse_time_text("9a"), Some(t(9, 0)));
        assert_eq!(parse_time_text("12 am"), Some(t(0, 0)));
        assert_eq!(parse_time_text("12:30 a.m."), Some(t(0, 30)));
        assert_eq!(parse_time_text("12pm"), Some(t(12, 0)));
        for bad in ["", "  ", "24:00", "12:60", "13pm", "0am", "14:5", "14:300", "12345", "abc", "+9", "9:-5", "1:2:3", "14::30"] {
            assert_eq!(parse_time_text(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn typed_on_a_phones_number_pad() {
        // The decimal comma as the colon, on either clock.
        assert_eq!(parse_time_touch("14,30", t(9, 0), true), Some(t(14, 30)));
        assert_eq!(parse_time_touch("9,05", t(9, 0), false), Some(t(9, 5)));
        assert_eq!(parse_time_touch("930", t(14, 0), true), Some(t(9, 30)));
        // 12-hour clock: no "pm" on the pad, so the half of the day the field had.
        assert_eq!(parse_time_touch("315", t(14, 30), false), Some(t(15, 15)));
        assert_eq!(parse_time_touch("3", t(14, 30), false), Some(t(15, 0)));
        assert_eq!(parse_time_touch("3,15", t(9, 0), false), Some(t(3, 15)));
        assert_eq!(parse_time_touch("1130", t(23, 0), false), Some(t(23, 30)));
        // As shown, edited: its "PM" kept; typed with a keyboard: as always.
        assert_eq!(parse_time_touch("3:15 PM", t(9, 0), false), Some(t(15, 15)));
        assert_eq!(parse_time_touch("3:15 am", t(14, 0), false), Some(t(3, 15)));
        // Noon stays noon; the 24-hour clock's own hours are read as they are.
        assert_eq!(parse_time_touch("12,30", t(9, 0), false), Some(t(12, 30)));
        assert_eq!(parse_time_touch("1430", t(9, 0), false), Some(t(14, 30)));
        assert_eq!(parse_time_touch("0,30", t(14, 0), false), Some(t(0, 30)));
        assert_eq!(parse_time_touch("0930", t(14, 0), false), Some(t(9, 30)));
        for bad in ["", "abc", "24,00", "14,,30"] {
            assert_eq!(parse_time_touch(bad, t(9, 0), false), None, "{bad:?}");
        }
    }

    #[test]
    fn arrows_step_five_minutes_within_the_day() {
        assert_eq!(step_time(t(14, 30), true), t(14, 35));
        assert_eq!(step_time(t(14, 30), false), t(14, 25));
        // Off the five-minute marks: to the nearest one in that direction.
        assert_eq!(step_time(t(14, 32), true), t(14, 35));
        assert_eq!(step_time(t(14, 32), false), t(14, 30));
        assert_eq!(step_time(t(9, 58), true), t(10, 0));
        // Never round the clock into another day.
        assert_eq!(step_time(t(23, 55), true), t(23, 55));
        assert_eq!(step_time(t(23, 58), true), t(23, 58));
        assert_eq!(step_time(t(0, 0), false), t(0, 0));
        assert_eq!(step_time(t(0, 3), false), t(0, 0));
    }

    #[test]
    fn dates_in_mono_words_with_the_year_when_not_this_one() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 18).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 11, 18).unwrap();
        assert_eq!(date_text(Lang::Ru, d, today), "Ср, 18 ноя");
        assert_eq!(date_text(Lang::En, d, today), "Wed 18 Nov");
        let next = NaiveDate::from_ymd_opt(2027, 1, 4).unwrap();
        assert_eq!(date_text(Lang::Ru, next, today), "Пн, 4 янв 2027");
    }
}
