//! The morning summary card: slides in under the toolbar on the first open of the day.

use dioxus::prelude::*;

use crate::state::use_app;
use crate::summary;
use crate::ui::icons::{Icon, I};

/// How many lines the card lists before "+N more".
const MAX_LINES: usize = 5;

#[component]
pub fn SummaryCard() -> Element {
    let app = use_app();
    let open = app.ui.read().summary;
    rsx! {
        if open { SummaryBody {} }
    }
}

#[component]
fn SummaryBody() -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let now = *app.now.read();
    let mut leaving = use_signal(|| false);
    let (p, name) = {
        let d = app.data.read();
        (summary::plan(&d, now, t.new_event), d.settings.name.clone())
    };
    let greet = summary::greeting(lang, now, &name);
    let date = summary::date_line(lang, p.day);
    let line = summary::sentence(lang, &p);
    let kicker = if p.tomorrow { t.summary_tomorrow } else { t.summary_today };
    let more = p.count.saturating_sub(MAX_LINES);
    let more_text = t.summary_more.replace("{n}", &more.to_string());
    let items: Vec<summary::Item> = p.items.iter().take(MAX_LINES).cloned().collect();
    let day = p.day;
    // Slide away, then close.
    let mut close = move || {
        leaving.set(true);
        spawn(async move {
            crate::platform::sleep_ms(280).await;
            app.with_ui(|u| u.summary = false);
        });
    };
    rsx! {
        div { class: if leaving() { "summary glass leaving" } else { "summary glass" },
            div { class: "summary-head",
                div { class: "summary-titles",
                    span { class: "summary-greet", "{greet}" }
                    span { class: "summary-date", "{date}" }
                }
                button { class: "icon-btn", title: "{t.close}", onclick: move |_| close(), Icon { i: I::Close, size: 15.0 } }
            }
            div { class: "summary-kicker", span { "{kicker}" } span { class: "summary-line", "{line}" } }
            if !items.is_empty() {
                div { class: "summary-list",
                    for it in items {
                        button {
                            key: "{it.id}-{it.date}",
                            class: "summary-item {it.class}",
                            onclick: move |_| {
                                // The plan's day (a trip that began yesterday opens today).
                                app.go(day, crate::model::View::Day);
                                app.select(it.id, it.date);
                                close();
                            },
                            span { class: "un-dot" }
                            span { class: "summary-time", if it.time.is_empty() { "{t.all_day}" } else { "{it.time}" } }
                            span { class: "summary-title", "{it.title}" }
                        }
                    }
                    if more > 0 {
                        div { class: "summary-more", "{more_text}" }
                    }
                }
            }
            div { class: "summary-foot",
                button { class: "ghost-btn", onclick: move |_| { app.go(day, crate::model::View::Day); close(); }, "{t.open_day}" }
                button { class: "primary-btn", onclick: move |_| close(), "{t.got_it}" }
            }
        }
    }
}
