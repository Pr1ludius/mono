use chrono::{Datelike, Duration};
use dioxus::prelude::*;

use crate::cal::{iso_week, start_of_week};
use crate::i18n::{month_name, month_short, view_name};
use crate::model::{Lang, View};
use crate::state::use_app;
use crate::ui::icons::{Icon, I};

#[component]
pub fn Toolbar() -> Element {
    let app = use_app();
    let ui = app.ui.read();
    let lang = app.lang();
    let t = app.t();
    let anchor = ui.anchor;
    let view = ui.view;
    let monday = app.monday();
    drop(ui);

    // Title (bold) + light part (year) + small subtitle (week number / weekday).
    let (title, light, sub) = match view {
        View::Day => (
            crate::i18n::fmt_day_month(lang, anchor),
            anchor.year().to_string(),
            crate::i18n::wd_full(lang, anchor.weekday()).to_string(),
        ),
        View::Week => {
            let s = start_of_week(anchor, monday);
            let e = s + Duration::days(6);
            let (title, light) = if s.month() == e.month() {
                (month_name(lang, s.month()).to_string(), s.year().to_string())
            } else if s.year() == e.year() {
                (format!("{} – {}", month_short(lang, s.month()), month_short(lang, e.month())), e.year().to_string())
            } else {
                (format!("{} {} – {}", month_short(lang, s.month()), s.year(), month_short(lang, e.month())), e.year().to_string())
            };
            let wk = if lang == Lang::Ru { "Неделя" } else { "Week" };
            (title, light, format!("{wk} {}", iso_week(s + Duration::days(3))))
        }
        View::Month => (month_name(lang, anchor.month()).to_string(), anchor.year().to_string(), String::new()),
        View::Year => (anchor.year().to_string(), String::new(), String::new()),
    };

    let idx = view.index();
    let seq = app.ui.read().nav_seq;

    rsx! {
        header { class: "toolbar glass",
            div { class: "tb-left",
                button {
                    class: "icon-btn",
                    title: "{t.toggle_sidebar}",
                    onclick: move |_| app.with_ui(|u| u.sidebar = !u.sidebar),
                    Icon { i: I::Sidebar, size: 18.0 }
                }
                div { class: "tb-title", key: "{seq}",
                    onmousedown: move |_| crate::platform::drag_window(),
                    h1 { "{title}" if !light.is_empty() { span { class: "tb-light", " {light}" } } }
                    if !sub.is_empty() { span { class: "tb-sub", "{sub}" } }
                }
            }
            div { class: "tb-center",
                div { class: "segmented", style: "--n: 4; --i: {idx};",
                    div { class: "seg-pill" }
                    for v in View::ALL {
                        button {
                            class: if v == view { "seg active" } else { "seg" },
                            onclick: move |_| app.set_view(v),
                            "{view_name(lang, v)}"
                        }
                    }
                }
            }
            div { class: "tb-right",
                div { class: "nav-group",
                    button { class: "icon-btn", onclick: move |_| app.navigate(-1), Icon { i: I::ChevronLeft, size: 18.0 } }
                    button { class: "pill-btn", onclick: move |_| app.go_today(), "{t.today}" }
                    button { class: "icon-btn", onclick: move |_| app.navigate(1), Icon { i: I::ChevronRight, size: 18.0 } }
                }
                button {
                    class: "search-btn",
                    onclick: move |_| app.open_palette(),
                    Icon { i: I::Search, size: 15.0 }
                    span { class: "search-ph", if lang == Lang::Ru { "Поиск или новое" } else { "Search or add" } }
                    kbd { "⌘K" }
                }
                button {
                    class: "icon-btn primary",
                    title: "{t.new_event}",
                    onclick: move |_| app.open_palette(),
                    Icon { i: I::Plus, size: 18.0 }
                }
                button {
                    class: "icon-btn",
                    title: "{t.settings}",
                    onclick: move |_| app.with_ui(|u| u.settings = true),
                    Icon { i: I::Gear, size: 18.0 }
                }
            }
        }
    }
}
