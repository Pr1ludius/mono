//! Sharing calendars by link: the "Share calendar" sheet and the "Shared calendar" preview
//! that opens when someone follows (or pastes) a share link.

use chrono::Duration;
use dioxus::prelude::*;

use crate::i18n::{calendar_name, fmt_day_month, fmt_dt_time};
use crate::model::Calendar;
use crate::share::{self, Shared};
use crate::state::{use_app, App};
use crate::ui::icons::{cal_icon, Icon, I};
use crate::ui::keys::keys;

/// Copy text to the clipboard (with a fallback for webviews without the async API).
pub fn copy_text(text: &str) {
    let js = format!(
        r#"(async () => {{ const t = {}; try {{ await navigator.clipboard.writeText(t); }} catch (e) {{
            const a = document.createElement('textarea'); a.value = t; a.style.position = 'fixed'; a.style.opacity = '0';
            document.body.appendChild(a); a.select(); try {{ document.execCommand('copy'); }} catch (_) {{}} a.remove(); }} }})();"#,
        serde_json::to_string(text).unwrap_or_else(|_| "''".into())
    );
    document::eval(&js);
}

#[component]
pub fn ShareSheet() -> Element {
    let app = use_app();
    let open = app.ui.read().share_cal;
    rsx! {
        div {
            class: if open.is_some() { "modal-wrap open" } else { "modal-wrap" },
            onclick: move |_| app.with_ui(|u| u.share_cal = None),
            if let Some(id) = open { ShareBody { key: "{id}", id } }
        }
    }
}

#[component]
fn ShareBody(id: crate::model::Id) -> Element {
    let app = use_app();
    let t = app.t();
    let mut past = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let today = app.today();
    let (cal, name) = {
        let d = app.data.read();
        let Some(c) = d.calendar(id).cloned() else { return rsx! {} };
        let n = calendar_name(d.settings.lang, &c);
        (c, n)
    };
    // Build the link (recomputed when "include past events" flips).
    let shared = {
        let d = app.data.read();
        let from = if past() { None } else { Some(today - Duration::days(7)) };
        let mut s = Shared::from_calendar(&cal, name.clone(), &d.events, from, today, busy().then_some(t.busy_title));
        s.sid = format!("{:x}-{}{}", d.settings.install, cal.id, if busy() { "b" } else { "" });
        s
    };
    let code = share::encode(&shared);
    let link = share::link(&code);
    let kb = (link.len() as f64 / 1024.0).max(0.1);
    let size = t.share_size.replace("{n}", &shared.events.len().to_string()).replace("{k}", &format!("{kb:.1}"));
    let long = link.len() > 8000;
    let desktop_note = cfg!(not(target_arch = "wasm32")) && crate::links::site_unset();
    let title = t.share_title.replace("{name}", &name);
    let cls = cal.class();
    let link2 = link.clone();
    let shared_ics = shared.clone();
    rsx! {
        div { class: "share-sheet glass", onclick: move |e: MouseEvent| e.stop_propagation(),
            div { class: "imp-head",
                span { class: "swatch big {cls}", Icon { i: cal_icon(cal.icon), size: 16.0 } }
                div { class: "imp-head-text",
                    h2 { "{title}" }
                    span { "{t.share_desc}" }
                }
                button { class: "icon-btn", onclick: move |_| app.with_ui(|u| u.share_cal = None), Icon { i: I::Close, size: 16.0 } }
            }
            div { class: "import-body",
                div { class: "share-link",
                    input { r#type: "text", readonly: true, value: "{link}", onfocus: move |_| { document::eval("document.activeElement && document.activeElement.select && document.activeElement.select();"); } }
                    button {
                        class: "primary-btn",
                        onclick: move |_| {
                            copy_text(&link2);
                            let msg = app.t().link_copied;
                            app.notify(msg, false);
                        },
                        Icon { i: I::Copy, size: 15.0 }
                        "{t.copy_link}"
                    }
                }
                div { class: "share-meta",
                    span { "{size}" }
                    label { class: "share-check",
                        input { r#type: "checkbox", checked: past(), onchange: move |e| past.set(e.checked()) }
                        "{t.include_past}"
                    }
                }
                label { class: "share-option",
                    input { r#type: "checkbox", checked: busy(), onchange: move |e| busy.set(e.checked()) }
                    span { class: "share-option-text",
                        span { class: "share-option-title", "{t.share_busy}" }
                        span { class: "share-option-desc", "{t.share_busy_desc}" }
                    }
                }
                if long { div { class: "import-note", Icon { i: I::Info, size: 14.0 } span { "{t.share_long}" } } }
                if desktop_note { div { class: "import-note", Icon { i: I::Info, size: 14.0 } span { "{keys(t.share_site_note)}" } } }
                div { class: "share-private", Icon { i: I::Check, size: 14.0 } span { "{t.privacy_note}" } }
            }
            div { class: "import-foot",
                span { class: "import-sum" }
                button {
                    class: "ghost-btn",
                    onclick: move |_| {
                        let (ics, file) = {
                            let d = app.data.peek();
                            // Exactly what the link carries: same "past" and "busy" choices.
                            let mut only = (*d).clone();
                            only.events = shared_ics.to_events(id);
                            for (i, e) in only.events.iter_mut().enumerate() {
                                e.id = i as crate::model::Id + 1;
                            }
                            let ics = crate::ics::export_ics(&only).replacen(
                                "METHOD:PUBLISH\r\n",
                                &format!("METHOD:PUBLISH\r\nX-WR-CALNAME:{}\r\n", name.replace(['\r', '\n'], " ")),
                                1,
                            );
                            let safe: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
                            (ics, format!("{}.ics", if safe.trim().is_empty() { "calendar" } else { safe.trim() }))
                        };
                        app.save_file(&file, "text/calendar", &ics);
                    },
                    Icon { i: I::Download, size: 15.0 }
                    "{t.share_ics}"
                }
                button { class: "ghost-btn", onclick: move |_| app.with_ui(|u| u.share_cal = None), "{t.done}" }
            }
        }
    }
}

/// The preview of a calendar someone shared (or a field to paste a link).
#[component]
pub fn IncomingSheet() -> Element {
    let app = use_app();
    let open = app.ui.read().incoming.is_some();
    rsx! {
        div {
            class: if open { "modal-wrap open" } else { "modal-wrap" },
            onclick: move |_| close_incoming(app),
            if open { IncomingBody {} }
        }
    }
}

/// Open a share link (or pasted text): its preview, or the paste field with an error.
pub fn open_link(app: App, text: &str) {
    match share::decode(text) {
        Some(s) => app.with_ui(|u| {
            u.incoming = Some(Some(s));
            u.incoming_text.clear();
        }),
        None => app.with_ui(|u| {
            u.incoming = Some(None);
            u.incoming_text = text.trim().to_string();
        }),
    }
}

pub fn close_incoming(app: App) {
    app.with_ui(|u| {
        u.incoming = None;
        u.incoming_text.clear();
    });
    // Forget the link in the address bar so a reload doesn't ask again.
    document::eval("if (location.hash.indexOf('share=') >= 0) history.replaceState(null, '', location.pathname + location.search);");
}

#[component]
fn IncomingBody() -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let h24 = app.h24();
    let shared = app.ui.read().incoming.clone().flatten();
    // A link that failed to open arrives here with an error already showing.
    let mut pasted = use_signal(|| app.ui.peek().incoming_text.clone());
    let mut bad = use_signal(|| !app.ui.peek().incoming_text.is_empty());
    let Some(s) = shared else {
        // Paste mode.
        return rsx! {
            div { class: "share-sheet glass", onclick: move |e: MouseEvent| e.stop_propagation(),
                div { class: "imp-head",
                    span { class: "imp-head-ic", Icon { i: I::Calendar, size: 18.0 } }
                    div { class: "imp-head-text", h2 { "{t.open_shared}" } span { "{t.paste_link_desc}" } }
                    button { class: "icon-btn", onclick: move |_| close_incoming(app), Icon { i: I::Close, size: 16.0 } }
                }
                div { class: "import-body",
                    div { class: "share-link",
                        input {
                            r#type: "text",
                            placeholder: "{t.paste_link}",
                            value: "{pasted}",
                            onmounted: move |e| { spawn(async move { let _ = e.data().set_focus(true).await; }); },
                            oninput: move |e| { pasted.set(e.value()); bad.set(false); },
                            onkeydown: move |e: KeyboardEvent| e.stop_propagation(),
                        }
                        button {
                            class: "primary-btn",
                            onclick: move |_| {
                                let text = pasted.peek().clone();
                                match share::decode(&text) {
                                    Some(s) => app.with_ui(|u| u.incoming = Some(Some(s))),
                                    // A calendar feed link (.ics / webcal://) is a subscription.
                                    None if crate::subscribe::looks_like_feed(&text) => crate::ui::subscribe_sheet::open(app, &text),
                                    None => bad.set(true),
                                }
                            },
                            "{t.import_btn}"
                        }
                    }
                    if bad() { div { class: "import-err", Icon { i: I::Info, size: 14.0 } span { "{t.invalid_link}" } } }
                }
            }
        };
    };
    let today = app.today();
    let cls = format!("cc-{}", s.color % crate::model::CAL_COLORS);
    let count = s.events.len();
    let made = fmt_day_month(lang, s.made);
    let mut upcoming: Vec<_> = s.events.iter().filter(|e| e.end.date() >= today || e.repeat != crate::model::Repeat::None).cloned().collect();
    upcoming.sort_by_key(|e| e.start);
    let preview: Vec<(String, String)> = upcoming
        .iter()
        .take(6)
        .map(|e| {
            let when = if e.all_day { fmt_day_month(lang, e.start.date()) } else { format!("{} · {}", fmt_day_month(lang, e.start.date()), fmt_dt_time(e.start, h24)) };
            (e.title.clone(), when)
        })
        .collect();
    let s2 = s.clone();
    // Already added from an earlier link? Then this one updates that copy.
    let existing = existing_copy(&app.data.read(), &s);
    let sub = format!("{} · {}", t.shared_on.replace("{d}", &made), t.events_count.replace("{n}", &count.to_string()));
    rsx! {
        div { class: "share-sheet glass", onclick: move |e: MouseEvent| e.stop_propagation(),
            div { class: "imp-head",
                span { class: "swatch big {cls}", Icon { i: cal_icon(s.icon), size: 16.0 } }
                div { class: "imp-head-text",
                    span { class: "incoming-kicker", "{t.incoming_title}" }
                    h2 { "{s.name}" }
                    span { "{sub}" }
                }
                button { class: "icon-btn", onclick: move |_| close_incoming(app), Icon { i: I::Close, size: 16.0 } }
            }
            div { class: "import-body",
                if !s.description.is_empty() { p { class: "incoming-desc", "{s.description}" } }
                div { class: "incoming-list",
                    for (i, (title, when)) in preview.into_iter().enumerate() {
                        div { key: "{i}", class: "incoming-row {cls}", span { class: "un-dot" } span { class: "un-title", "{title}" } span { class: "un-time", "{when}" } }
                    }
                }
                if existing.is_some() {
                    div { class: "import-note", Icon { i: I::Repeat, size: 14.0 } span { "{t.already_have}" } }
                }
                div { class: "share-private", Icon { i: I::Eye, size: 14.0 } span { "{t.incoming_desc}" } }
            }
            div { class: "import-foot",
                span { class: "import-sum" }
                button { class: "ghost-btn", onclick: move |_| close_incoming(app), "{t.cancel}" }
                button {
                    class: "primary-btn",
                    onclick: move |_| add_shared(app, s2.clone()),
                    Icon { i: if existing.is_some() { I::Repeat } else { I::Plus }, size: 15.0 }
                    if existing.is_some() { "{t.update_cal}" } else { "{t.add_to_mine}" }
                }
            }
        }
    }
}

/// The copy of this shared calendar we already have, if any: same sender id, or (for links
/// without one) a read-only "other" calendar with the same name.
fn existing_copy(d: &crate::model::Data, s: &Shared) -> Option<crate::model::Id> {
    let name = s.name.trim();
    let mine = |c: &&crate::model::Calendar| !crate::holiday_cal::is_holidays(c) && !c.is_subscribed();
    if !s.sid.is_empty() {
        return d.calendars.iter().filter(mine).find(|c| c.source.as_deref() == Some(s.sid.as_str())).map(|c| c.id);
    }
    d.calendars.iter().filter(mine).find(|c| c.other && c.read_only && c.source.is_none() && c.name.trim() == name).map(|c| c.id)
}

/// Add a shared calendar under "Other calendars", read-only, and show its next event.
fn add_shared(app: App, s: Shared) {
    let today = app.today();
    let mut cal_id = 0;
    let existing = existing_copy(&app.data.peek(), &s);
    if let Some(id) = existing {
        // A newer copy of a calendar we already have: replace its events, keep its colour.
        app.commit(|d| {
            if let Some(c) = d.calendar_mut(id) {
                c.name = s.name.trim().to_string();
                c.description = s.description.clone();
                c.shared_on = Some(s.made);
            }
            d.events.retain(|e| e.calendar != id);
            for mut e in s.to_events(id) {
                e.id = d.new_id();
                d.events.push(e);
            }
        });
        app.reveal_calendar(id);
        close_incoming(app);
        let msg = app.t().cal_updated;
        app.notify(msg, true);
        return;
    }
    app.commit(|d| {
        cal_id = d.new_id();
        let color = if d.calendars.iter().any(|c| c.color == s.color) { d.free_color() } else { s.color };
        d.calendars.push(Calendar {
            id: cal_id,
            name: s.name.trim().to_string(),
            kind: None,
            color,
            icon: s.icon,
            description: s.description.clone(),
            other: true,
            read_only: true,
            shared_on: Some(s.made),
            source: (!s.sid.is_empty()).then(|| s.sid.clone()),
            ..Default::default()
        });
        for mut e in s.to_events(cal_id) {
            e.id = d.new_id();
            d.events.push(e);
        }
    });
    app.reveal_calendar(cal_id);
    close_incoming(app);
    app.sound(crate::sound::Sound::Create);
    let msg = app.t().calendar_added;
    app.notify(msg, true);
    // Jump to the first upcoming event of the new calendar.
    let next = { let d = app.data.peek(); d.events.iter().filter(|e| e.calendar == cal_id && e.end.date() >= today).map(|e| e.start.date()).min() };
    if let Some(day) = next {
        let v = app.ui.peek().view;
        app.go(day, v);
    }
}
