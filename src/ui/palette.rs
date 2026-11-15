//! ⌘K palette: natural-language quick add, search and commands.

use chrono::Duration;
use dioxus::prelude::*;

use crate::cal::occurrences;
use crate::i18n::{fmt_dt_time, fmt_relative_day, repeat_name};
use crate::model::{Event, Lang, Repeat, Task, Theme, View};
use crate::parse::{self, Kind, Parsed};
use crate::state::{use_app, App};
use crate::ui::icons::{Icon, I};

#[derive(Clone, PartialEq)]
enum Item {
    Create(Parsed),
    Jump { id: u64, date: chrono::NaiveDate, title: String, when: String },
    Cmd(Cmd),
}

#[derive(Clone, Copy, PartialEq)]
enum Cmd {
    Today,
    View(View),
    Theme,
    Sidebar,
    Settings,
    Help,
    Export,
}

fn cmd_label(app: &App, c: Cmd) -> String {
    let t = app.t();
    let lang = app.lang();
    match c {
        Cmd::Today => t.go_today.into(),
        Cmd::View(v) => format!("{} — {}", if lang == Lang::Ru { "Вид" } else { "View" }, crate::i18n::view_name(lang, v)),
        Cmd::Theme => t.toggle_theme.into(),
        Cmd::Sidebar => t.toggle_sidebar.into(),
        Cmd::Settings => t.settings.into(),
        Cmd::Help => t.shortcuts.into(),
        Cmd::Export => t.export_ics.into(),
    }
}

fn cmd_icon(c: Cmd) -> I {
    match c {
        Cmd::Today => I::Circle,
        Cmd::View(_) => I::Calendar,
        Cmd::Theme => I::Moon,
        Cmd::Sidebar => I::Sidebar,
        Cmd::Settings => I::Gear,
        Cmd::Help => I::Keyboard,
        Cmd::Export => I::Download,
    }
}

fn run_cmd(app: App, c: Cmd) {
    match c {
        Cmd::Today => app.go_today(),
        Cmd::View(v) => app.set_view(v),
        Cmd::Theme => {
            let mut data = app.data;
            let cur = data.peek().settings.theme;
            data.write().settings.theme = match cur {
                Theme::Dark => Theme::Light,
                _ => Theme::Dark,
            };
        }
        Cmd::Sidebar => app.with_ui(|u| u.sidebar = !u.sidebar),
        Cmd::Settings => app.with_ui(|u| u.settings = true),
        Cmd::Help => app.with_ui(|u| u.help = true),
        Cmd::Export => {
            let ics = crate::ics::export_ics(&app.data.peek());
            crate::platform::download("mono.ics", "text/calendar", &ics);
        }
    }
}

/// Create the event/task described by `p`.
pub fn create_from(app: App, p: &Parsed, raw: &str) {
    let now = *app.now.peek();
    let default_minutes = app.data.peek().settings.default_minutes;
    let title = if p.title.trim().is_empty() { raw.trim().to_string() } else { p.title.clone() };
    let title = capitalize(&title);
    match p.kind {
        Kind::Task => {
            let mins = p.duration_min.unwrap_or(60).max(5);
            app.commit(|d| {
                let id = d.new_id();
                d.tasks.push(Task { id, title, notes: String::new(), done: false, due: p.date, minutes: mins, created: now, completed_at: None });
            });
            app.with_ui(|u| u.sidebar = true);
            let msg = app.t().created;
            app.notify(msg, true);
        }
        Kind::Event => {
            let (start, end, all_day) = parse::resolve_event(p, now, default_minutes);
            let mut new_id = 0;
            app.commit(|d| {
                new_id = d.new_id();
                d.events.push(Event {
                    id: new_id,
                    title,
                    notes: String::new(),
                    location: String::new(),
                    start,
                    end,
                    all_day,
                    category: p.category.unwrap_or_default(),
                    repeat: p.repeat,
                    repeat_until: None,
                    exdates: vec![],
                    task: None,
                });
            });
            // Bring the new event into view.
            let view = app.ui.peek().view;
            let v = if view == View::Year { View::Week } else { view };
            app.go(start.date(), v);
            app.select(new_id, start.date());
            let msg = app.t().created;
            app.notify(msg, true);
        }
    }
}

#[component]
pub fn Palette() -> Element {
    let app = use_app();
    let ui = app.ui.read();
    let open = ui.palette;
    let seq = ui.palette_seq;
    drop(ui);
    rsx! {
        div {
            class: if open { "palette-wrap open" } else { "palette-wrap" },
            onclick: move |_| app.with_ui(|u| u.palette = false),
            if open {
                PaletteBody { key: "{seq}" }
            }
        }
    }
}

#[component]
fn PaletteBody() -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let h24 = app.h24();
    let mut q = use_signal(String::new);
    let mut idx = use_signal(|| 0usize);
    let today = app.today();
    let query = q.read().clone();
    let ql = query.trim().to_lowercase();

    let mut items: Vec<Item> = vec![];
    let parsed = if ql.is_empty() { None } else { Some(parse::parse(&query, today)) };
    // A bare word ("theme", "standup") is more likely a search than a new event.
    let informative = parsed
        .as_ref()
        .map(|p| {
            p.kind == Kind::Task
                || p.date.is_some()
                || p.start.is_some()
                || p.duration_min.is_some()
                || p.repeat != Repeat::None
                || p.category.is_some()
        })
        .unwrap_or(false);
    if let (Some(p), true) = (parsed.clone(), informative) {
        items.push(Item::Create(p));
    }
    // Search events (within ±1 year), nearest first.
    if ql.chars().count() >= 2 {
        let data = app.data.read();
        let mut found: Vec<(i64, Item)> = occurrences(&data, today - Duration::days(365), today + Duration::days(366))
            .into_iter()
            .filter_map(|o| {
                let e = data.event(o.id)?;
                if !e.title.to_lowercase().contains(&ql) && !e.location.to_lowercase().contains(&ql) {
                    return None;
                }
                let dist = (o.start.date() - today).num_days();
                let score = if dist >= 0 { dist } else { -dist * 3 };
                let when = if o.all_day {
                    fmt_relative_day(lang, o.start.date(), today)
                } else {
                    format!("{} · {}", fmt_relative_day(lang, o.start.date(), today), fmt_dt_time(o.start, h24))
                };
                Some((score, Item::Jump { id: o.id, date: o.date, title: e.title.clone(), when }))
            })
            .collect();
        found.sort_by_key(|(s, _)| *s);
        let mut seen = std::collections::HashSet::new();
        for (_, it) in found {
            if let Item::Jump { id, .. } = &it {
                if !seen.insert(*id) {
                    continue;
                }
            }
            items.push(it);
            if seen.len() >= 6 {
                break;
            }
        }
    }
    let cmds = [
        Cmd::Today,
        Cmd::View(View::Day),
        Cmd::View(View::Week),
        Cmd::View(View::Month),
        Cmd::View(View::Year),
        Cmd::Theme,
        Cmd::Sidebar,
        Cmd::Settings,
        Cmd::Help,
        Cmd::Export,
    ];
    for c in cmds {
        let label = cmd_label(&app, c).to_lowercase();
        if ql.is_empty() || label.contains(&ql) {
            items.push(Item::Cmd(c));
        }
    }
    if let (Some(p), false) = (parsed.clone(), informative) {
        items.push(Item::Create(p));
    }
    let n = items.len();
    let cur = if n == 0 { 0 } else { idx().min(n - 1) };
    let items_for_enter = items.clone();
    let raw = query.clone();

    let activate = move |it: Item, raw: String| {
        app.with_ui(|u| u.palette = false);
        match it {
            Item::Create(p) => create_from(app, &p, &raw),
            Item::Jump { id, date, .. } => {
                let v = app.ui.peek().view;
                let v = if v == View::Year { View::Week } else { v };
                app.go(date, v);
                app.select(id, date);
            }
            Item::Cmd(c) => run_cmd(app, c),
        }
    };

    let reveal = |i: usize| {
        document::eval(&format!("requestAnimationFrame(()=>document.getElementById('pal-{i}')?.scrollIntoView({{block:'nearest'}}))"));
    };
    let first_cmd = items.iter().position(|i| matches!(i, Item::Cmd(_)));
    let first_jump = items.iter().position(|i| matches!(i, Item::Jump { .. }));

    rsx! {
        div { class: "palette glass", onclick: move |e: MouseEvent| e.stop_propagation(),
            div { class: "pal-input",
                Icon { i: I::Search, size: 18.0 }
                input {
                    id: "palette-input",
                    r#type: "text",
                    autocomplete: "off",
                    spellcheck: "false",
                    placeholder: "{t.search_ph}",
                    value: "{query}",
                    onmounted: move |e: MountedEvent| { spawn(async move { let _ = e.data().set_focus(true).await; }); },
                    oninput: move |e| { q.set(e.value()); idx.set(0); },
                    onkeydown: move |e: KeyboardEvent| {
                        match e.key() {
                            Key::ArrowDown => { e.prevent_default(); if n > 0 { let i = (cur + 1) % n; idx.set(i); reveal(i); } }
                            Key::ArrowUp => { e.prevent_default(); if n > 0 { let i = (cur + n - 1) % n; idx.set(i); reveal(i); } }
                            Key::Enter => {
                                e.prevent_default();
                                if let Some(it) = items_for_enter.get(cur).cloned() { activate(it, raw.clone()); }
                            }
                            _ => {}
                        }
                    },
                }
                kbd { "esc" }
            }
            if ql.is_empty() {
                div { class: "pal-hint", Icon { i: I::Bolt, size: 13.0 } "{t.palette_hint}" }
            }
            div { class: "pal-list",
                for (i, it) in items.into_iter().enumerate() {
                    {
                        let it2 = it.clone();
                        let raw2 = query.clone();
                        rsx! {
                            div { key: "{i}", class: "pal-row", id: "pal-{i}",
                            if Some(i) == first_jump { div { class: "pal-sec", "{t.events}" } }
                            if Some(i) == first_cmd { div { class: "pal-sec", "{t.commands}" } }
                            div {
                                class: if i == cur { "pal-item active" } else { "pal-item" },
                                onmouseenter: move |_| idx.set(i),
                                onclick: move |_| activate(it2.clone(), raw2.clone()),
                                match it {
                                    Item::Create(p) => rsx! { CreatePreview { p, raw: query.clone() } },
                                    Item::Jump { title, when, .. } => rsx! {
                                        span { class: "pal-ic", Icon { i: I::Calendar, size: 15.0 } }
                                        span { class: "pal-main", "{title}" }
                                        span { class: "pal-side", "{when}" }
                                    },
                                    Item::Cmd(c) => rsx! {
                                        span { class: "pal-ic", Icon { i: cmd_icon(c), size: 15.0 } }
                                        span { class: "pal-main", "{cmd_label(&app, c)}" }
                                    },
                                }
                            }
                            }
                        }
                    }
                }
                if n == 0 {
                    div { class: "pal-empty", "{t.nothing_found}" }
                }
            }
        }
    }
}

#[component]
fn CreatePreview(p: Parsed, raw: String) -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let h24 = app.h24();
    let now = *app.now.read();
    let today = now.date();
    let title = if p.title.trim().is_empty() { raw.trim().to_string() } else { p.title.clone() };
    let mut chips: Vec<String> = vec![];
    match p.kind {
        Kind::Event => {
            let (s, e, all_day) = parse::resolve_event(&p, now, app.data.peek().settings.default_minutes);
            chips.push(fmt_relative_day(lang, s.date(), today));
            if all_day {
                chips.push(t.all_day.into());
            } else {
                chips.push(format!("{} – {}", fmt_dt_time(s, h24), fmt_dt_time(e, h24)));
            }
        }
        Kind::Task => {
            if let Some(d) = p.date {
                chips.push(fmt_relative_day(lang, d, today));
            }
            if let Some(m) = p.duration_min {
                chips.push(crate::i18n::fmt_duration(lang, m as i64));
            }
        }
    }
    if p.repeat != Repeat::None {
        chips.push(format!("↻ {}", repeat_name(lang, p.repeat)));
    }
    if let Some(c) = p.category {
        chips.push(format!("#{}", app.cat_name(c)));
    }
    let (icon, verb) = match p.kind {
        Kind::Event => (I::Calendar, t.create_event),
        Kind::Task => (I::Check, t.create_task),
    };
    rsx! {
        span { class: "pal-ic strong", Icon { i: icon, size: 15.0 } }
        span { class: "pal-main",
            span { class: "pal-verb", "{verb}" }
            span { class: "pal-title", "{title}" }
        }
        span { class: "pal-chips",
            for (i, c) in chips.into_iter().enumerate() {
                span { key: "{i}", class: "pchip", "{c}" }
            }
        }
        kbd { "↵" }
    }
}

/// "созвон" → "Созвон" (keeps the rest as typed).
pub fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}
