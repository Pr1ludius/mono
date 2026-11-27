//! Year overview: twelve small months with a monochrome density map.

use std::collections::HashMap;

use chrono::{Datelike, Duration, NaiveDate};
use dioxus::prelude::*;

use crate::cal::{month_grid, occurrences, weekdays};
use crate::i18n::{month_name, wd_narrow};
use crate::model::View;
use crate::state::use_app;

#[component]
pub fn YearView(anim: String) -> Element {
    let app = use_app();
    let anchor = app.ui.read().anchor;
    let year = anchor.year();
    let lang = app.lang();
    let monday = app.monday();
    let today = app.today();
    let Some(jan1) = NaiveDate::from_ymd_opt(year, 1, 1) else { return rsx! {} };
    let Some(next) = NaiveDate::from_ymd_opt(year + 1, 1, 1) else { return rsx! {} };

    // Count events per day for the density shading.
    let counts: HashMap<NaiveDate, usize> = {
        let data = app.data.read();
        let mut m = HashMap::new();
        for o in occurrences(&data, jan1, next) {
            let mut d = o.start.date();
            let last = (o.end - Duration::seconds(1)).date();
            while d <= last && d < next {
                *m.entry(d).or_insert(0) += 1;
                d += Duration::days(1);
            }
        }
        m
    };

    let this_year = today.year() == year;
    rsx! {
        div { class: "yv {anim}",
            // Round 19 — a phone shows two or three months at a time: open on this month, not
            // January (only when it would be out of sight).
            onmounted: move |_| {
                if this_year {
                    document::eval(
                        "requestAnimationFrame(() => { const y = document.querySelector('.yv'), m = y && y.querySelector('.ym.current'); \
                         if (!m) return; const a = y.getBoundingClientRect(), b = m.getBoundingClientRect(); \
                         if (b.bottom > a.bottom || b.top < a.top) y.scrollTop += b.top - a.top - Math.max(0, (a.height - b.height) / 2); });",
                    );
                }
            },
            for m in 1..=12u32 {
                {
                    let first = NaiveDate::from_ymd_opt(year, m, 1).unwrap_or(jan1);
                    let grid = month_grid(first, monday);
                    let is_cur = today.year() == year && today.month() == m;
                    rsx! {
                        div { key: "{m}", class: if is_cur { "ym current" } else { "ym" },
                            style: "--i: {m};",
                            button {
                                class: "ym-title",
                                onclick: move |_| app.go(first, View::Month),
                                "{month_name(lang, m)}"
                            }
                            div { class: "ym-wds",
                                for wd in weekdays(monday) { span { "{wd_narrow(lang, wd)}" } }
                            }
                            div { class: "ym-grid",
                                for d in grid {
                                    {
                                        let inside = d.month() == m;
                                        let c = counts.get(&d).copied().unwrap_or(0);
                                        let lvl = if !inside { 0 } else { match c { 0 => 0, 1 => 1, 2 => 2, 3..=4 => 3, _ => 4 } };
                                        rsx! {
                                            button {
                                                key: "{d}",
                                                class: "yd lvl{lvl}",
                                                class: if !inside { "out" },
                                                class: if inside && d == today { "today" },
                                                disabled: !inside,
                                                onclick: move |_| app.go(d, View::Day),
                                                if inside { "{d.day()}" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
