//! "Subscribe by link": follow a calendar on the web (an .ics / webcal:// link), e.g. a
//! university timetable. The feed is read once right here — so a wrong link is caught while
//! the sheet is still open — and from then on kept up to date by `crate::subscribe`.

use dioxus::prelude::*;

use crate::subscribe::{self, FeedError};
use crate::state::{use_app, App};
use crate::ui::icons::{Icon, I};

/// Open the sheet, with a link already filled in (or empty).
pub fn open(app: App, link: &str) {
    app.with_ui(|u| {
        u.subscribe = Some(link.trim().to_string());
        u.settings = false;
        u.palette = false;
        u.incoming = None;
        u.incoming_text.clear();
    });
}

pub fn close(app: App) {
    app.with_ui(|u| u.subscribe = None);
}

#[component]
pub fn SubscribeSheet() -> Element {
    let app = use_app();
    let open = app.ui.read().subscribe.is_some();
    rsx! {
        div {
            class: if open { "modal-wrap open" } else { "modal-wrap" },
            onclick: move |_| close(app),
            if open { SubscribeBody {} }
        }
    }
}

#[component]
fn SubscribeBody() -> Element {
    let app = use_app();
    let t = app.t();
    let mut link = use_signal(|| app.ui.peek().subscribe.clone().unwrap_or_default());
    let mut name = use_signal(String::new);
    let mut color = use_signal(|| app.data.peek().free_color());
    let mut busy = use_signal(|| false);
    let mut error = use_signal(|| None::<FeedError>);

    // Read the feed (trying a webcal link's second address if the first can't connect) and,
    // when it is a calendar, add it. Closing the sheet drops the download.
    let mut go = move || {
        if *busy.peek() {
            return;
        }
        let Some(links) = subscribe::candidates(&link.peek()) else {
            error.set(Some(FeedError::BadUrl));
            return;
        };
        let have = subscribe::existing(&app.data.peek(), &links);
        if let Some(id) = have {
            close(app);
            app.reveal_calendar(id);
            let msg = app.t().sub_already;
            app.notify(msg, false);
            // "Already subscribed — refreshing it" stays on screen; only a failure replaces it.
            subscribe::refresh(app, id, subscribe::Report::Errors);
            return;
        }
        let typed = name.peek().trim().to_string();
        let slot = *color.peek();
        error.set(None);
        busy.set(true);
        spawn(async move {
            let mut last = FeedError::Network;
            for url in links {
                let got = match subscribe::fetch(url.clone()).await {
                    Ok(body) => subscribe::parse_feed(&body, crate::platform::now()),
                    Err(e) => Err(e),
                };
                match got {
                    Ok((feed_name, events)) => {
                        let title = Some(typed.clone())
                            .filter(|n| !n.is_empty())
                            .or(feed_name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()))
                            .unwrap_or_else(|| subscribe::host_of(&url));
                        match subscribe::subscribe(app, url, title.clone(), slot, events) {
                            Ok(id) => done(app, id, &title),
                            Err(e) => {
                                busy.set(false);
                                error.set(Some(e));
                            }
                        }
                        return;
                    }
                    Err(e) => {
                        last = e;
                        // Only "couldn't connect at all" is worth trying the next address for.
                        if !matches!(e, FeedError::Network | FeedError::Secure | FeedError::Timeout) {
                            break;
                        }
                    }
                }
            }
            busy.set(false);
            error.set(Some(last));
        });
    };

    let cls = format!("cc-{}", color() % crate::model::CAL_COLORS);
    let working = busy();
    rsx! {
        div { class: "share-sheet sub-sheet glass", onclick: move |e: MouseEvent| e.stop_propagation(),
            div { class: "imp-head",
                span { class: "swatch big {cls}", Icon { i: I::Link, size: 16.0 } }
                div { class: "imp-head-text",
                    h2 { "{t.sub_title}" }
                    span { "{t.sub_desc}" }
                }
                button { class: "icon-btn", title: "{t.close}", onclick: move |_| close(app), Icon { i: I::Close, size: 16.0 } }
            }
            div { class: "import-body",
                label { class: "sub-field",
                    span { class: "sub-label", "{t.sub_link_label}" }
                    input {
                        class: "sub-url",
                        r#type: "url",
                        inputmode: "url",
                        autocomplete: "off",
                        spellcheck: "false",
                        placeholder: "{t.sub_url_ph}",
                        value: "{link}",
                        disabled: working,
                        onmounted: move |e| { spawn(async move { let _ = e.data().set_focus(true).await; }); },
                        oninput: move |e| { link.set(e.value()); error.set(None); },
                        onkeydown: move |e: KeyboardEvent| {
                            e.stop_propagation();
                            if e.key() == Key::Enter { e.prevent_default(); go(); }
                        },
                    }
                }
                label { class: "sub-field",
                    span { class: "sub-label", "{t.sub_name_label}" }
                    input {
                        r#type: "text",
                        placeholder: "{t.sub_name_ph}",
                        value: "{name}",
                        disabled: working,
                        oninput: move |e| name.set(e.value()),
                        onkeydown: move |e: KeyboardEvent| {
                            e.stop_propagation();
                            if e.key() == Key::Enter { e.prevent_default(); go(); }
                        },
                    }
                }
                div { class: "sub-field",
                    span { class: "sub-label", "{t.color}" }
                    div { class: "cal-colors",
                        for slot in 0..crate::model::CAL_COLORS {
                            button {
                                class: if slot == color() { "cal-color on cc-{slot}" } else { "cal-color cc-{slot}" },
                                title: "{t.color}",
                                disabled: working,
                                onclick: move |_| color.set(slot),
                            }
                        }
                    }
                }
                if working {
                    div { class: "sub-progress", span { class: "sub-spinner" } span { "{t.sub_loading}" } }
                } else if let Some(e) = error() {
                    div { class: "import-err", role: "alert", Icon { i: I::Info, size: 14.0 } span { "{e.message(t)}" } }
                }
                div { class: "import-note sub-note", Icon { i: I::Eye, size: 14.0 } span { "{t.sub_note}" } }
                div { class: "share-private", Icon { i: I::Check, size: 14.0 } span { "{t.sub_private}" } }
            }
            div { class: "import-foot",
                span { class: "import-sum" }
                button { class: "ghost-btn", onclick: move |_| close(app), "{t.cancel}" }
                button {
                    class: if working { "primary-btn busy" } else { "primary-btn" },
                    disabled: working,
                    onclick: move |_| go(),
                    Icon { i: I::Plus, size: 15.0 }
                    "{t.sub_btn}"
                }
            }
        }
    }
}

/// Subscribed: close the sheet, say so (with undo), and show the calendar's next event.
fn done(app: App, id: crate::model::Id, title: &str) {
    close(app);
    app.reveal_calendar(id);
    app.sound(crate::sound::Sound::Create);
    let msg = app.t().subscribed.replace("{name}", title);
    app.notify(msg, true);
    let today = app.today();
    let next = {
        let d = app.data.peek();
        d.events.iter().filter(|e| e.calendar == id && e.end.date() >= today).map(|e| e.start.date()).min()
    };
    if let Some(day) = next {
        let v = app.ui.peek().view;
        app.go(day, v);
    }
}
