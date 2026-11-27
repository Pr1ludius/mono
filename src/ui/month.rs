//! Month grid.

use chrono::{Datelike, Duration, NaiveDate, Weekday};
use dioxus::prelude::*;

use crate::cal::{self, iso_week, occurrences, on_day, weekdays, Occ};
use crate::i18n::{fmt_dt_time, wd_short};
use crate::model::{Event, View};
use crate::state::{use_app, DragKind, Preview};

const MAX_CHIPS: usize = 3;

/// Round 19 — how many chips a day cell holds, from its size (style.css, "screens: month"):
/// `all` when every chip of the day fits, `with_more` beside the "+N more" line. A small cell
/// (a phone, a short window) takes the compact form: thin coloured bars, no text.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ChipFit {
    pub all: usize,
    pub with_more: usize,
    pub compact: bool,
}

impl ChipFit {
    /// Before the grid has been measured: as before Round 19 (3 chips and "more", or 4).
    const DEFAULT: ChipFit = ChipFit { all: MAX_CHIPS + 1, with_more: MAX_CHIPS, compact: false };

    pub fn of(cell_w: f64, cell_h: f64) -> ChipFit {
        if !(cell_w > 0.0 && cell_h > 0.0) {
            return Self::DEFAULT;
        }
        let floor = |v: f64| if v > 0.0 { v.floor() as usize } else { 0 };
        if cell_w < 64.0 || cell_h < 80.0 {
            // Padding 3 + 2, the day number 22, a 2 px gap; bars 5 px apart by 2. The "+N" sits
            // on the last bar's line, at its end (Round 19 — final): a busy day shows as many
            // bars as a quieter one, never fewer.
            let avail = cell_h - 29.0;
            let all = floor((avail + 2.0) / 7.0).min(4);
            ChipFit { all, with_more: all, compact: true }
        } else {
            // Padding 6 + 4, the day number 26, a 3 px gap; chips 21 px (18 at the least) 2 apart;
            // "+N more" 13 px.
            let avail = cell_h - 39.0;
            ChipFit { all: floor((avail + 2.0) / 23.0).max(1), with_more: floor((avail - 13.0) / 20.0).max(1), compact: false }
        }
    }

    /// How many of `total` chips to show.
    pub fn shown(&self, total: usize) -> usize {
        if total <= self.all { total } else { self.with_more.min(total) }
    }
}

thread_local! {
    /// The last measured fit: a new page of months (a new MonthView) starts from it.
    static LAST_FIT: std::cell::Cell<Option<ChipFit>> = const { std::cell::Cell::new(None) };
}

#[component]
pub fn MonthView(anim: String) -> Element {
    let app = use_app();
    let days = app.visible_days();
    if days.len() < 42 {
        return rsx! {};
    }
    let lang = app.lang();
    let monday = app.monday();
    let today = app.today();
    let anchor = app.ui.read().anchor;
    let show_wk = app.data.read().settings.show_week_numbers;
    let occs = {
        let data = app.data.read();
        occurrences(&data, days[0], days[41] + Duration::days(1))
    };
    // Current drop target, if any (memoised so pointer moves inside one cell don't re-render the grid).
    let drop_date = use_memo(move || {
        let drag = app.drag.read();
        drag.as_ref()
            .filter(|d| d.active)
            .and_then(|d| match app.preview(d) {
                Some(Preview::Day { date }) => Some(date),
                _ => None,
            })
    });
    let drop_date = drop_date();
    let moons = {
        let d = app.data.read();
        let h24 = d.settings.use_24h;
        let code = d.settings.lang.code();
        crate::cal::moon_marks(&d, days[0], days[41] + Duration::days(1))
            .into_iter()
            .map(|(day, p, at)| (day, p, format!("{} · {}", crate::moon::name(p, code), crate::i18n::fmt_dt_time(at, h24))))
            .collect::<Vec<_>>()
    };
    let wk_cls = if show_wk { "mv with-wk" } else { "mv" };
    let mut fit = use_signal(|| {
        LAST_FIT.with(|l| l.get()).unwrap_or_else(|| {
            // A phone is compact from the first frame.
            if crate::platform::viewport_width().is_some_and(|w| w <= 640.0) {
                ChipFit::of(50.0, 100.0)
            } else {
                ChipFit::DEFAULT
            }
        })
    });
    let chip_fit = fit();
    let grid_cls = if chip_fit.compact { "mv-grid compact" } else { "mv-grid" };

    rsx! {
        div { class: "{wk_cls}",
            div { class: "mv-head",
                if show_wk { div { class: "mv-wk-head" } }
                for wd in weekdays(monday) {
                    div {
                        class: if matches!(wd, Weekday::Sat | Weekday::Sun) { "mv-wd weekend" } else { "mv-wd" },
                        "{wd_short(lang, wd)}"
                    }
                }
            }
            div { class: "mv-body",
                if show_wk {
                    div { class: "mv-wk-col",
                        for r in 0..6 {
                            div { class: "mv-wk", {iso_week(days[r * 7 + if monday { 0 } else { 1 }]).to_string()} }
                        }
                    }
                }
                div {
                    class: "{grid_cls} {anim}",
                    onmounted: move |e: MountedEvent| {
                        let mut g = app.geom;
                        g.write().month = Some(e.data());
                    },
                    // Round 19 — as many chips as the cells hold.
                    onresize: move |e: ResizeEvent| {
                        if let Ok(sz) = e.get_border_box_size() {
                            let f = ChipFit::of(sz.width / 7.0, sz.height / 6.0);
                            LAST_FIT.with(|l| l.set(Some(f)));
                            if *fit.peek() != f {
                                fit.set(f);
                            }
                        }
                    },
                    for (i, d) in days.iter().copied().enumerate() {
                        MonthCell {
                            key: "{d}",
                            date: d,
                            row_start: i % 7 == 0,
                            occs: on_day(&occs, d),
                            other: d.month() != anchor.month(),
                            today: d == today,
                            is_drop: drop_date == Some(d),
                            moon: moons.iter().find(|m| m.0 == d).map(|m| (m.1, m.2.clone())),
                            fit: chip_fit,
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn MonthCell(date: NaiveDate, row_start: bool, occs: Vec<Occ>, other: bool, today: bool, is_drop: bool, moon: Option<(crate::moon::Phase, String)>, fit: ChipFit) -> Element {
    let app = use_app();
    let h24 = app.h24();
    let data = app.data.read();
    // (Round 15 perf: the day's events in one pass, and only the shown ones copied.)
    let found = crate::cal::events_by_id(&data, occs.iter().map(|o| o.id));
    let total = occs.iter().filter(|o| found.contains_key(&o.id)).count();
    let shown: Vec<(Occ, Event)> = occs
        .iter()
        .filter_map(|o| found.get(&o.id).map(|e| (o.clone(), (*e).clone())))
        .take(fit.shown(total))
        .collect();
    drop(found);
    drop(data);
    let hidden = total - shown.len();
    // Round 19 — final: a small cell's "+N" goes at the end of its last bar (style.css).
    let more_row = shown.len().max(1);
    let sel = app.ui.read().sel;
    let wknd = matches!(date.weekday(), Weekday::Sat | Weekday::Sun);
    let more = app.t().more;
    let new_event = app.t().new_event;
    let num = if date.day() == 1 {
        format!("{} {}", date.day(), crate::i18n::month_short(app.lang(), date.month()))
    } else {
        date.day().to_string()
    };

    rsx! {
        div {
            class: "mv-cell",
            class: if other { "other" },
            class: if today { "today" },
            class: if wknd { "weekend" },
            class: if is_drop { "drop" },
            ondoubleclick: move |_| {
                let len = app.data.peek().settings.default_minutes.max(15) as i64;
                let s = cal::midnight(date) + Duration::hours(9);
                app.create_event(s, s + Duration::minutes(len), false);
            },
            onclick: move |_| {
                if app.ui.peek().sel.is_some() { app.deselect(); }
            },
            div { class: "mv-num-row",
                span {
                    class: if date.day() == 1 { "mv-num with-month" } else { "mv-num" },
                    onclick: move |e: MouseEvent| { e.stop_propagation(); app.go(date, View::Day); },
                    "{num}"
                }
                if let Some((p, tip)) = moon {
                    span { class: "mv-moon", title: "{tip}", crate::ui::icons::MoonIcon { phase: p, size: 11.0 } }
                }
            }
            div { class: "mv-chips",
                class: if fit.compact && hidden > 0 { "with-more" },
                for (o, ev) in shown {
                    {
                        let id = o.id;
                        let odate = o.date;
                        let (s, e) = (o.start, o.end);
                        let selected = sel.map(|x| x.id == id && x.date == odate).unwrap_or(false);
                        let title = if ev.title.trim().is_empty() { new_event.to_string() } else { ev.title.clone() };
                        let cat = app.data.peek().cal_class(ev.calendar);
                        let cont = o.all_day && o.start.date() != date;
                        rsx! {
                            div {
                                key: "{id}-{odate}",
                                class: if o.all_day { "mv-chip allday {cat}" } else { "mv-chip timed {cat}" },
                                // Round 17 — what crumbles when it is deleted (src/ui/delete_fx.rs).
                                "data-ev": "{id}",
                                "data-occ": "{odate}",
                                class: if selected { "selected" },
                                class: if cont { "cont-l" },
                                // Carried over from last week's row: this piece keeps the colour bar.
                                class: if cont && row_start { "head" },
                                title: if o.all_day { title.clone() } else { format!("{} {}", fmt_dt_time(s, h24), title) },
                                onpointerdown: move |e2: PointerEvent| {
                                    e2.stop_propagation();
                                    let p = e2.client_coordinates();
                                    app.begin_drag_by(DragKind::DayMove { id, date: odate, start: s, end: e, month: true }, (p.x, p.y), e2.data().pointer_type() == "touch");
                                },
                                onclick: move |e2: MouseEvent| e2.stop_propagation(),
                                ondoubleclick: move |e2: MouseEvent| e2.stop_propagation(),
                                if ev.priority != crate::model::Priority::None {
                                    span { class: "mprio {ev.priority.class()}", crate::ui::icons::Icon { i: crate::ui::icons::I::Flag, size: 11.0 } }
                                }
                                if !o.all_day {
                                    span { class: "dot" }
                                    span { class: "t", "{fmt_dt_time(s, h24)}" }
                                }
                                span { class: "n", "{title}" }
                            }
                        }
                    }
                }
                if hidden > 0 {
                    div {
                        class: "mv-more",
                        style: if fit.compact { "grid-row: {more_row}" },
                        onclick: move |e: MouseEvent| { e.stop_propagation(); app.go(date, View::Day); },
                        if fit.compact { "+{hidden}" } else { "+{hidden} {more}" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ChipFit;

    /// Round 19 — chips never get squeezed under their text: a cell shows what fits.
    #[test]
    fn chips_fit_the_cell() {
        // Desktop 1280×800 (cells about 112 px tall): 3 chips and "more", as before.
        let f = ChipFit::of(140.0, 112.0);
        assert!(!f.compact);
        assert_eq!((f.shown(3), f.shown(9)), (3, 3));
        // iPad Pro portrait (102×201): the cell fills up.
        assert!(ChipFit::of(102.0, 201.0).shown(9) >= 6);
        // Phones and landscape phones: bars.
        assert!(ChipFit::of(52.0, 88.0).compact && ChipFit::of(117.0, 44.0).compact);
        assert!(ChipFit::of(117.0, 44.0).shown(5) <= 2);
        // Round 19 — final: a busy small cell shows as many bars as a quieter one ("+N" beside
        // the last): a phone on its side (117×44), small and tall phones (44×70, 52×110).
        for (w, h) in [(117.0, 44.0), (43.7, 70.0), (52.0, 110.0)] {
            let f = ChipFit::of(w, h);
            assert!(f.shown(9) >= 1 && f.shown(9) == f.shown(f.all), "{w}×{h}: {f:?}");
        }
        assert_eq!(ChipFit::of(0.0, 0.0), ChipFit::DEFAULT);
    }
}
