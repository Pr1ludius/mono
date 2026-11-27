//! Printing (and "Save as PDF"): a sheet to choose what to print, and a clean paper layout
//! that only exists for the printer (`@media print`).

use chrono::{Datelike, Duration, NaiveDate};
use dioxus::prelude::*;

use crate::cal::{all_occurrences, Occ};
use crate::i18n::{calendar_name, fmt_day_long, fmt_day_short, fmt_dt_time, month_name, wd_short};
use crate::model::{Data, Id, Lang, View};
use crate::state::{use_app, App};
use crate::ui::icons::{Icon, I};

/// What a printout shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PrintKind {
    Day,
    Week,
    Month,
    /// A list of events, day by day, for any range.
    List,
}

/// Everything the printer layout needs.
#[derive(Clone, PartialEq, Debug)]
pub struct PrintJob {
    pub kind: PrintKind,
    pub from: NaiveDate,
    /// Exclusive.
    pub to: NaiveDate,
    pub cals: Vec<Id>,
    pub color: bool,
    pub details: bool,
}

/// The days a printout of `kind` around `anchor` covers ([from, to)).
pub fn range(kind: PrintKind, anchor: NaiveDate, monday: bool) -> (NaiveDate, NaiveDate) {
    let week_start = |d: NaiveDate| {
        let off = if monday { d.weekday().num_days_from_monday() } else { d.weekday().num_days_from_sunday() };
        d - Duration::days(off as i64)
    };
    match kind {
        PrintKind::Day => (anchor, anchor + Duration::days(1)),
        PrintKind::Week | PrintKind::List => {
            let s = week_start(anchor);
            (s, s + Duration::days(7))
        }
        PrintKind::Month => {
            let first = anchor.with_day(1).unwrap_or(anchor);
            let next = if first.month() == 12 {
                NaiveDate::from_ymd_opt(first.year() + 1, 1, 1)
            } else {
                NaiveDate::from_ymd_opt(first.year(), first.month() + 1, 1)
            }
            .unwrap_or(first + Duration::days(31));
            (first, next)
        }
    }
}

/// "16 November 2026", "16 – 22 November", "November 2026".
fn range_title(lang: Lang, kind: PrintKind, from: NaiveDate, to: NaiveDate) -> String {
    let last = to - Duration::days(1);
    match kind {
        PrintKind::Day => fmt_day_long(lang, from),
        PrintKind::Month => format!("{} {}", month_name(lang, from.month()), from.year()),
        _ if from == last => fmt_day_long(lang, from),
        // Across New Year both dates carry their year, so the range never reads backwards.
        _ if from.year() != last.year() => format!("{} {} – {} {}", fmt_day_short(lang, from), from.year(), fmt_day_short(lang, last), last.year()),
        _ => format!("{} – {} {}", fmt_day_short(lang, from), fmt_day_short(lang, last), last.year()),
    }
}

/// Occurrences of the chosen calendars in [from, to), sorted (all-day first each day).
fn occs_for(d: &Data, job: &PrintJob) -> Vec<Occ> {
    let mut v: Vec<Occ> = all_occurrences(d, job.from, job.to)
        .into_iter()
        .filter(|o| d.event(o.id).is_some_and(|e| job.cals.contains(&e.calendar)))
        .collect();
    v.sort_by_key(|o| (o.start.date(), !o.all_day, o.start));
    v
}

/// Open the system print dialog for the current page (the print layout is all it shows).
#[cfg_attr(feature = "desktop", allow(unused_variables))]
fn run_print(app: App, kind: PrintKind) {
    // Week and month read best across the page.
    let page = match kind {
        PrintKind::Week | PrintKind::Month => "@page { size: landscape; margin: 10mm; }",
        _ => "@page { size: portrait; margin: 12mm; }",
    };
    let js = format!(
        "let s = document.getElementById('print-page'); if (!s) {{ s = document.createElement('style'); s.id = 'print-page'; document.head.appendChild(s); }} s.textContent = '{page}';"
    );
    document::eval(&js);
    spawn(async move {
        // Let the print layout render first.
        crate::platform::sleep_ms(160).await;
        #[cfg(all(feature = "desktop", target_os = "macos"))]
        {
            use dioxus::desktop::wry::{PrintMargin, PrintOptions, WebViewExtDarwin};
            // Points: about 12 mm on every side.
            let m = 34.0;
            let opts = PrintOptions { margins: PrintMargin { top: m, right: m, bottom: m, left: m } };
            let _ = dioxus::desktop::window().webview.print_with_options(&opts);
        }
        // Windows: the web view's own print preview; the margins come from the @page rule above.
        #[cfg(all(feature = "desktop", not(target_os = "macos")))]
        dioxus::desktop::window().print();
        // The browser's print window blocks until it is closed; then the job is done.
        #[cfg(not(feature = "desktop"))]
        {
            let _ = document::eval("window.print(); return true;").join::<bool>().await;
            close(app);
        }
    });
}

#[component]
pub fn PrintSheet() -> Element {
    let app = use_app();
    let open = app.ui.read().print;
    rsx! {
        div {
            class: if open { "modal-wrap open" } else { "modal-wrap" },
            onclick: move |_| close(app),
            if open { PrintBody {} }
        }
    }
}

#[component]
fn PrintBody() -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let monday = app.data.read().settings.week_starts_monday;
    // Start from what is on screen.
    let mut kind = use_signal(|| match app.ui.peek().view {
        View::Day => PrintKind::Day,
        View::Month | View::Year => PrintKind::Month,
        _ => PrintKind::Week,
    });
    let mut anchor = use_signal(|| app.ui.peek().anchor);
    let mut list_from = use_signal(|| range(PrintKind::Week, app.ui.peek().anchor, monday).0);
    let mut list_to = use_signal(|| range(PrintKind::Week, app.ui.peek().anchor, monday).1 - Duration::days(1));
    // Calendars shown on screen are ticked.
    let mut cals = use_signal(|| {
        let d = app.data.peek();
        d.calendars.iter().filter(|c| !d.is_hidden(c.id)).map(|c| c.id).collect::<Vec<Id>>()
    });
    let mut color = use_signal(|| true);
    let mut details = use_signal(|| true);
    let k = kind();
    let (from, to) = if k == PrintKind::List {
        let a = list_from();
        let b = list_to().max(a);
        // At most a year of list.
        (a, (b + Duration::days(1)).min(a + Duration::days(366)))
    } else {
        range(k, anchor(), monday)
    };
    let title = range_title(lang, k, from, to);
    let all_cals: Vec<(Id, String, String)> = {
        let d = app.data.read();
        d.calendars.iter().map(|c| (c.id, calendar_name(lang, c), c.class())).collect()
    };
    let count = {
        let job = PrintJob { kind: k, from, to, cals: cals(), color: color(), details: details() };
        occs_for(&app.data.read(), &job).len()
    };
    let count_text = format!("{count} {}", crate::i18n::events_word(lang, count));
    let kinds = [(PrintKind::Day, t.day), (PrintKind::Week, t.week), (PrintKind::Month, t.month), (PrintKind::List, t.print_list)];
    let ki = kinds.iter().position(|(x, _)| *x == k).unwrap_or(1);
    let mut shift = move |dir: i64| {
        let a = *anchor.peek();
        let n = match *kind.peek() {
            PrintKind::Day => a + Duration::days(dir),
            PrintKind::Week | PrintKind::List => a + Duration::days(7 * dir),
            PrintKind::Month => {
                let (y, m) = (a.year(), a.month() as i32 - 1 + dir as i32);
                NaiveDate::from_ymd_opt(y + m.div_euclid(12), m.rem_euclid(12) as u32 + 1, 1).unwrap_or(a)
            }
        };
        anchor.set(n);
    };
    let from_val = list_from().format("%Y-%m-%d").to_string();
    let to_val = list_to().format("%Y-%m-%d").to_string();
    rsx! {
        div { class: "print-sheet glass", onclick: move |e: MouseEvent| e.stop_propagation(),
            div { class: "imp-head",
                span { class: "imp-head-ic", Icon { i: I::Printer, size: 18.0 } }
                div { class: "imp-head-text",
                    h2 { "{t.print_title}" }
                    span { "{t.print_desc}" }
                }
                button { class: "icon-btn", onclick: move |_| close(app), Icon { i: I::Close, size: 16.0 } }
            }
            div { class: "import-body",
                div { class: "segmented print-kinds", style: "--n: 4; --i: {ki};",
                    div { class: "seg-pill" }
                    for (kk, label) in kinds {
                        button { class: if kk == k { "seg active" } else { "seg" }, onclick: move |_| kind.set(kk), "{label}" }
                    }
                }
                if k == PrintKind::List {
                    div { class: "print-range",
                        input { class: "time-input", r#type: "date", value: "{from_val}",
                            onchange: move |e| if let Ok(d) = NaiveDate::parse_from_str(&e.value(), "%Y-%m-%d") { list_from.set(d) } }
                        span { "–" }
                        input { class: "time-input", r#type: "date", value: "{to_val}",
                            onchange: move |e| if let Ok(d) = NaiveDate::parse_from_str(&e.value(), "%Y-%m-%d") { list_to.set(d) } }
                    }
                } else {
                    div { class: "print-range",
                        button { class: "icon-btn", onclick: move |_| shift(-1), Icon { i: I::ChevronLeft, size: 15.0 } }
                        span { class: "print-range-title", "{title}" }
                        button { class: "icon-btn", onclick: move |_| shift(1), Icon { i: I::ChevronRight, size: 15.0 } }
                    }
                }
                div { class: "set-section-title", "{t.categories}" }
                div { class: "print-cals",
                    for (id, name, cls) in all_cals {
                        label { key: "{id}", class: "print-cal {cls}",
                            input {
                                r#type: "checkbox",
                                checked: cals().contains(&id),
                                onchange: move |e| {
                                    let on = e.checked();
                                    cals.with_mut(|v| {
                                        v.retain(|x| *x != id);
                                        if on { v.push(id); }
                                    });
                                },
                            }
                            span { class: "un-dot" }
                            span { class: "print-cal-name", "{name}" }
                        }
                    }
                }
                div { class: "print-opts",
                    label { class: "share-check",
                        input { r#type: "checkbox", checked: color(), onchange: move |e| color.set(e.checked()) }
                        "{t.print_color}"
                    }
                    label { class: "share-check",
                        input { r#type: "checkbox", checked: details(), onchange: move |e| details.set(e.checked()) }
                        "{t.print_details}"
                    }
                }
            }
            div { class: "import-foot",
                span { class: "import-sum", "{count_text}" }
                button { class: "ghost-btn", onclick: move |_| close(app), "{t.cancel}" }
                button {
                    class: "primary-btn",
                    disabled: cals().is_empty(),
                    onclick: move |_| {
                        let job = PrintJob { kind: k, from, to, cals: cals(), color: color(), details: details() };
                        app.with_ui(|u| u.print_job = Some(job));
                        run_print(app, k);
                    },
                    Icon { i: I::Printer, size: 15.0 }
                    "{t.print_btn}"
                }
            }
        }
    }
}

/// The paper layout. Invisible on screen; the only thing the printer sees.
#[component]
pub fn PrintView() -> Element {
    let app = use_app();
    let Some(job) = app.ui.read().print_job.clone() else { return rsx! {} };
    let lang = app.lang();
    let t = app.t();
    let d = app.data.read();
    let h24 = d.settings.use_24h;
    let monday = d.settings.week_starts_monday;
    let occs = occs_for(&d, &job);
    let title = range_title(lang, job.kind, job.from, job.to);
    let cal_names: Vec<(String, String)> = d.calendars.iter().filter(|c| job.cals.contains(&c.id)).map(|c| (calendar_name(lang, c), c.class())).collect();
    // One printed line per occurrence.
    let line = |o: &Occ| -> PrintLine {
        let e = d.event(o.id);
        let title = e.map(|e| e.title.clone()).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| t.new_event.to_string());
        let time = if o.all_day { t.all_day.to_string() } else { format!("{} – {}", fmt_dt_time(o.start, h24), fmt_dt_time(o.end, h24)) };
        let short_time = if o.all_day { String::new() } else { fmt_dt_time(o.start, h24) };
        let meta = if job.details {
            e.map(|e| {
                let mut parts = vec![];
                if !e.location.trim().is_empty() {
                    parts.push(e.location.trim().to_string());
                }
                if !e.notes.trim().is_empty() {
                    let n: String = e.notes.trim().chars().take(220).collect();
                    parts.push(n.replace('\n', " "));
                }
                parts.join(" · ")
            })
            .unwrap_or_default()
        } else {
            String::new()
        };
        PrintLine { key: format!("{}-{}", o.id, o.date), title, time, short_time, meta, class: e.map(|e| d.cal_class(e.calendar)).unwrap_or_default(), day: o.start.date() }
    };
    // An event that spans several days (a trip, a night flight) is printed on every printed
    // day it touches; on the following days its start time is not repeated.
    let lines: Vec<PrintLine> = occs
        .iter()
        .flat_map(|o| {
            let first = line(o);
            let start = o.start.date();
            print_days(o, job.from, job.to).into_iter().map(move |day| {
                let mut l = first.clone();
                if day != start {
                    l.key = format!("{}-{}", l.key, day);
                    l.short_time = String::new();
                }
                l.day = day;
                l
            })
        })
        .collect();
    let days: Vec<NaiveDate> = (0..(job.to - job.from).num_days()).map(|i| job.from + Duration::days(i)).collect();
    let made = crate::i18n::fmt_day_month(lang, app.today());
    let cls = if job.color { "print-root color" } else { "print-root bw" };
    rsx! {
        div { class: "{cls}",
            div { class: "pr-head",
                h1 { "{title}" }
                div { class: "pr-cals",
                    for (n, c) in cal_names {
                        span { class: "pr-cal {c}", span { class: "un-dot" } "{n}" }
                    }
                }
            }
            match job.kind {
                PrintKind::Day | PrintKind::List => rsx! {
                    div { class: "pr-list",
                        for day in days.clone() {
                            {
                                let todays: Vec<PrintLine> = lines.iter().filter(|l| l.day == day).cloned().collect();
                                let show = !todays.is_empty() || job.kind == PrintKind::Day;
                                rsx! {
                                    if show {
                                        section { key: "{day}", class: "pr-day",
                                            // One day: the page title already is its date.
                                            if job.kind != PrintKind::Day { h2 { "{fmt_day_long(lang, day)}" } }
                                            if todays.is_empty() { p { class: "pr-empty", "{t.free_day}" } }
                                            for l in todays {
                                                div { key: "{l.key}", class: "pr-ev {l.class}",
                                                    span { class: "pr-time", "{l.time}" }
                                                    div { class: "pr-body",
                                                        span { class: "pr-title", "{l.title}" }
                                                        if !l.meta.is_empty() { span { class: "pr-meta", "{l.meta}" } }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                },
                PrintKind::Week => rsx! {
                    div { class: "pr-week",
                        for day in days.clone() {
                            div { key: "{day}", class: "pr-col",
                                div { class: "pr-col-head", span { "{wd_short(lang, day.weekday())}" } b { "{day.day()}" } }
                                for l in lines.iter().filter(|l| l.day == day).cloned() {
                                    div { key: "{l.key}", class: "pr-ev compact {l.class}",
                                        if !l.short_time.is_empty() { span { class: "pr-time", "{l.short_time}" } }
                                        span { class: "pr-title", "{l.title}" }
                                        if !l.meta.is_empty() { span { class: "pr-meta", "{l.meta}" } }
                                    }
                                }
                            }
                        }
                    }
                },
                PrintKind::Month => {
                    // Whole weeks around the month.
                    let first = job.from;
                    let off = if monday { first.weekday().num_days_from_monday() } else { first.weekday().num_days_from_sunday() };
                    let start = first - Duration::days(off as i64);
                    let weeks = ((job.to - start).num_days() + 6) / 7;
                    let cells: Vec<NaiveDate> = (0..weeks * 7).map(|i| start + Duration::days(i)).collect();
                    let heads: Vec<NaiveDate> = cells.iter().take(7).copied().collect();
                    rsx! {
                        div { class: "pr-month", style: "--weeks: {weeks};",
                            for h in heads { div { key: "h{h}", class: "pr-mhead", "{wd_short(lang, h.weekday())}" } }
                            for c in cells {
                                {
                                    let todays: Vec<PrintLine> = lines.iter().filter(|l| l.day == c).cloned().collect();
                                    let more = todays.len().saturating_sub(6);
                                    let out = c < job.from || c >= job.to;
                                    rsx! {
                                        div { key: "{c}", class: if out { "pr-cell out" } else { "pr-cell" },
                                            span { class: "pr-num", "{c.day()}" }
                                            for l in todays.into_iter().take(6) {
                                                div { key: "{l.key}", class: "pr-chip {l.class}",
                                                    if !l.short_time.is_empty() { span { class: "pr-time", "{l.short_time}" } }
                                                    span { class: "pr-title", "{l.title}" }
                                                }
                                            }
                                            if more > 0 { span { class: "pr-more", "+{more}" } }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "pr-foot", "Mono · {made}" }
        }
    }
}

/// The printed days [from, to) an occurrence touches (a trip, a night flight: several).
fn print_days(o: &Occ, from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
    let last = (o.end - Duration::seconds(1)).date().max(o.start.date());
    let (a, b) = (o.start.date().max(from), last.min(to - Duration::days(1)));
    let n = (b - a).num_days();
    (0..=n).map(|i| a + Duration::days(i)).collect()
}

#[derive(Clone, PartialEq, Debug)]
struct PrintLine {
    key: String,
    title: String,
    time: String,
    short_time: String,
    meta: String,
    class: String,
    day: NaiveDate,
}

/// Open the print sheet (⌘P / menu).
pub fn open(app: App) {
    app.with_ui(|u| u.print = true);
}

/// Close the sheet; the paper layout goes with it (nothing hidden keeps re-rendering).
pub fn close(app: App) {
    app.with_ui(|u| {
        u.print = false;
        u.print_job = None;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn ranges() {
        // Wednesday 18 November 2026.
        let a = d(2026, 11, 18);
        assert_eq!(range(PrintKind::Day, a, true), (a, d(2026, 11, 19)));
        assert_eq!(range(PrintKind::Week, a, true), (d(2026, 11, 16), d(2026, 11, 23)));
        assert_eq!(range(PrintKind::Week, a, false), (d(2026, 11, 15), d(2026, 11, 22)));
        assert_eq!(range(PrintKind::Month, a, true), (d(2026, 11, 1), d(2026, 12, 1)));
        assert_eq!(range(PrintKind::Month, d(2026, 12, 31), true), (d(2026, 12, 1), d(2027, 1, 1)));
        assert_eq!(range_title(Lang::En, PrintKind::Month, d(2026, 11, 1), d(2026, 12, 1)), "November 2026");
        assert!(range_title(Lang::En, PrintKind::List, d(2026, 12, 28), d(2027, 1, 4)).contains("2026"));
    }

    #[test]
    fn multi_day_events_print_on_each_day() {
        let occ = |s: NaiveDate, e: NaiveDate| Occ { id: 1, start: s.and_hms_opt(0, 0, 0).unwrap(), end: e.and_hms_opt(0, 0, 0).unwrap(), date: s, all_day: true, recurring: false };
        // A trip Sun 15 – Wed 18 (end exclusive Thu 19) printed for the week Mon 16 – Sun 22.
        let days = print_days(&occ(d(2026, 11, 15), d(2026, 11, 19)), d(2026, 11, 16), d(2026, 11, 23));
        assert_eq!(days, vec![d(2026, 11, 16), d(2026, 11, 17), d(2026, 11, 18)]);
        // A night flight 22:00 – 06:00 shows on both days.
        let night = Occ { id: 2, start: d(2026, 11, 16).and_hms_opt(22, 0, 0).unwrap(), end: d(2026, 11, 17).and_hms_opt(6, 0, 0).unwrap(), date: d(2026, 11, 16), all_day: false, recurring: false };
        assert_eq!(print_days(&night, d(2026, 11, 16), d(2026, 11, 23)).len(), 2);
        // A plain one-day event.
        assert_eq!(print_days(&occ(d(2026, 11, 20), d(2026, 11, 21)), d(2026, 11, 16), d(2026, 11, 23)), vec![d(2026, 11, 20)]);
    }
}
