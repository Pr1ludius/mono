//! ⌘K palette: natural-language quick add, search and commands.

use chrono::Duration;
use dioxus::prelude::*;

use crate::i18n::{fmt_dt_time, fmt_relative_day, repeat_name};
use crate::model::{Event, Id, Repeat, Task, View};
use crate::parse::{self, Kind, Parsed};
use crate::state::{use_app, App};
use crate::ui::icons::{Icon, I};

#[derive(Clone, PartialEq)]
enum Item {
    Create(Parsed),
    Jump { id: u64, date: chrono::NaiveDate, title: String, when: String },
    Cmd(Cmd),
    /// A pasted share link.
    Shared,
    /// A pasted calendar feed link (.ics / webcal://): subscribe to it.
    Feed,
    /// Round 15 — an event template (Enter adds it today and opens it).
    Template(u64),
    /// Round 15 — "free 1h this week": Find free time, filled in.
    Free(crate::freetime::Ask),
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
    Import,
    Subscribe,
    NewCalendar,
    Widget,
    Print,
    TextBigger,
    TextSmaller,
    /// Round 15 — send to phone.
    Phone(crate::ui::phone_qr::PhoneCmd),
    /// Round 15 — event templates.
    Tpl(crate::ui::templates_ui::TplCmd),
    /// Round 15 — Find free time.
    FreeTime,
    /// Round 15 — Now mode, the focus timer and its sound.
    Focus(crate::ui::now_mode::FocusCmd),
    /// Round 17 — desktop: check for updates now; web: reload onto a new build that waits.
    Updates,
}

fn cmd_label(app: &App, c: Cmd) -> String {
    let t = app.t();
    let lang = app.lang();
    match c {
        Cmd::Today => t.go_today.into(),
        Cmd::View(v) => format!("{} — {}", t.view, crate::i18n::view_name(lang, v, app.data.peek().settings.days_count)),
        Cmd::Theme => t.toggle_theme.into(),
        Cmd::Sidebar => t.toggle_sidebar.into(),
        Cmd::Settings => t.settings.into(),
        Cmd::Help => t.shortcuts.into(),
        Cmd::Export => t.export_ics.into(),
        Cmd::Import => t.import_title.into(),
        Cmd::Subscribe => t.subscribe_link.into(),
        Cmd::NewCalendar => t.new_calendar.into(),
        Cmd::Widget => t.show_widget.into(),
        Cmd::Print => t.print_title.into(),
        Cmd::TextBigger => t.text_bigger.into(),
        Cmd::TextSmaller => t.text_smaller.into(),
        Cmd::Phone(p) => crate::ui::phone_qr::cmd_label(app, p),
        Cmd::Tpl(c) => crate::ui::templates_ui::cmd_label(app, c),
        Cmd::FreeTime => t.ft_title.into(),
        Cmd::Focus(c) => crate::ui::now_mode::cmd_label(app, c),
        Cmd::Updates => if cfg!(feature = "desktop") { t.upd_check.into() } else { t.upd_web_reload.into() },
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
        Cmd::Import => I::Upload,
        Cmd::Subscribe => I::Link,
        Cmd::NewCalendar => I::Plus,
        Cmd::Widget => I::Widget,
        Cmd::Print => I::Printer,
        Cmd::TextBigger => I::Plus,
        Cmd::TextSmaller => I::Minus,
        Cmd::Phone(_) => I::Phone,
        Cmd::Tpl(c) => crate::ui::templates_ui::cmd_icon(c),
        Cmd::FreeTime => I::FreeTime,
        Cmd::Focus(c) => crate::ui::now_mode::cmd_icon(c),
        Cmd::Updates => I::Refresh,
    }
}

fn run_cmd(app: App, c: Cmd) {
    match c {
        Cmd::Today => app.go_today(),
        Cmd::View(v) => app.set_view(v),
        Cmd::Theme => app.toggle_theme(None),
        Cmd::Sidebar => app.with_ui(|u| u.sidebar = !u.sidebar),
        Cmd::Settings => app.with_ui(|u| u.settings = true),
        Cmd::Help => app.with_ui(|u| u.help = true),
        Cmd::Widget => crate::desktop::open_widget(),
        Cmd::Print => crate::ui::print::open(app),
        Cmd::TextBigger => app.step_text_size(1),
        Cmd::TextSmaller => app.step_text_size(-1),
        Cmd::Phone(p) => crate::ui::phone_qr::run_cmd(app, p),
        Cmd::Tpl(c) => crate::ui::templates_ui::run_cmd(app, c),
        Cmd::FreeTime => crate::ui::freetime_sheet::open(Default::default()),
        Cmd::Focus(c) => crate::ui::now_mode::run_cmd(app, c),
        Cmd::Updates => {
            #[cfg(feature = "desktop")]
            crate::ui::updates::check_and_tell(app);
            #[cfg(not(feature = "desktop"))]
            document::eval("location.reload();");
        }
        Cmd::Import => app.open_import_as(Some(crate::state::ImportMode::Calendar), vec![]),
        Cmd::Subscribe => crate::ui::subscribe_sheet::open(app, ""),
        Cmd::NewCalendar => {
            let id = app.add_calendar(String::new(), crate::model::CalIcon::Star);
            app.with_ui(|u| u.new_cal = Some(id));
            app.open_settings_tab(crate::ui::settings::TAB_CALENDARS);
        }
        Cmd::Export => {
            let ics = crate::ics::export_ics(&app.data.peek());
            app.save_file("mono.ics", "text/calendar", &ics);
        }
    }
}


/// Round 17 — ⌘K's "Check for updates": always in the desktop apps; on the web only while a
/// new build waits ("Reload to get the latest version").
fn update_cmd_offered() -> bool {
    #[cfg(target_arch = "wasm32")]
    let waiting = crate::update::web_update_waiting();
    #[cfg(not(target_arch = "wasm32"))]
    let waiting = false;
    cfg!(feature = "desktop") || waiting
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

/// A "#name" token that names one of the user's calendars ("#study", "#Учёба", "#my_uni").
/// Returns the calendar and the token as typed.
pub fn tag_calendar(app: App, raw: &str) -> Option<(Id, String)> {
    tag_calendar_in(&app.data.peek(), raw)
}

/// Round 18 — [`tag_calendar`] on any `Data` (the quick-add panel has its own copy).
pub fn tag_calendar_in(d: &crate::model::Data, raw: &str) -> Option<(Id, String)> {
    let lang = d.settings.lang;
    // Shared (read-only) calendars can't take new events.
    let names: Vec<(Id, String)> = d.calendars.iter().filter(|c| !c.read_only).map(|c| (c.id, norm(&crate::i18n::calendar_name(lang, c)))).collect();
    for tok in raw.split_whitespace().filter(|t| t.starts_with('#') && t.chars().count() > 1) {
        let n = norm(tok);
        if n.is_empty() {
            continue;
        }
        if let Some((id, _)) = names.iter().find(|(_, name)| *name == n) {
            return Some((*id, tok.to_string()));
        }
        // A unique prefix of 3+ letters also works ("#stu" → "Study").
        let hits: Vec<&(Id, String)> = names.iter().filter(|(_, name)| n.chars().count() >= 3 && name.starts_with(&n)).collect();
        if hits.len() == 1 {
            return Some((hits[0].0, tok.to_string()));
        }
    }
    None
}

/// The input without the calendar tag, for the natural-language parser.
fn without_tag(raw: &str, tag: &str) -> String {
    raw.split_whitespace().filter(|t| *t != tag).collect::<Vec<_>>().join(" ")
}

/// Round 18 — a quick-add line read the way ⌘K reads it: a "#calendar" tag taken out first,
/// then the natural-language parser (events only while the to-do list is off).
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub fn parse_line(d: &crate::model::Data, raw: &str, today: chrono::NaiveDate) -> Parsed {
    let q = match tag_calendar_in(d, raw) {
        Some((_, tok)) => without_tag(raw, &tok),
        None => raw.to_string(),
    };
    if d.settings.tasks_enabled {
        parse::parse(&q, today)
    } else {
        parse::parse_event(&q, today)
    }
}

/// Round 18 — the calendar a new event from `p` / `raw` goes into: a typed "#calendar" (even a
/// hidden one), else the calendar of a named category, else the usual default. Shared by
/// [`create_from`] and the quick-add panel's preview, so both name the same calendar.
pub fn calendar_for(d: &crate::model::Data, p: &Parsed, raw: &str) -> Id {
    tag_calendar_in(d, raw)
        .map(|(id, _)| id)
        .or_else(|| p.category.and_then(|k| d.calendar_of_kind(k)))
        .filter(|id| !d.is_read_only(*id))
        .unwrap_or_else(|| crate::state::default_calendar_in(d, Some(crate::model::Category::Work)))
}

/// Create the event/task described by `p`.
pub fn create_from(app: App, p: &Parsed, raw: &str) {
    create_from_opts(app, p, raw, true);
}

/// [`create_from`]; `select`: open the new event's card (Round 18 — not for one added from
/// another app through the quick-add panel: the calendar just shows its day).
pub fn create_from_opts(app: App, p: &Parsed, raw: &str, select: bool) {
    let now = *app.now.peek();
    let default_minutes = app.data.peek().settings.default_minutes;
    let title = if p.title.trim().is_empty() { raw.trim().to_string() } else { p.title.clone() };
    let title = capitalize(&title);
    match p.kind {
        Kind::Task => {
            let mins = p.duration_min.unwrap_or(60).max(5);
            let mut new_id = 0;
            app.commit(|d| {
                new_id = d.new_id();
                d.tasks.push(Task { id: new_id, title, notes: String::new(), done: false, due: p.date, minutes: mins, created: now, completed_at: None, priority: p.priority });
            });
            app.with_ui(|u| u.sidebar = true);
            app.sound(crate::sound::Sound::Create);
            app.mark_born(new_id);
            let msg = app.t().created;
            app.notify(msg, true);
        }
        Kind::Event => {
            let (start, end, all_day) = parse::resolve_event(p, now, default_minutes);
            // An explicitly typed calendar ("#study", "#work") is shown even if it was hidden;
            // otherwise avoid hidden ones.
            let calendar = calendar_for(&app.data.peek(), p, raw);
            app.reveal_calendar(calendar);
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
                    calendar,
                    repeat: p.repeat,
                    repeat_until: None,
                    exdates: vec![],
                    task: None,
                    priority: p.priority,
                    reminder: d.reminder_for(calendar),
                    more_reminders: vec![],
                    day_reminders: vec![],
                });
            });
            app.sound(crate::sound::Sound::Create);
            app.mark_born(new_id);
            // Bring the new event into view.
            let view = app.ui.peek().view;
            let v = if view == View::Year { View::Week } else { view };
            app.go(start.date(), v);
            if select {
                app.select(new_id, start.date());
            }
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
    let tasks_on = app.data.read().settings.tasks_enabled;
    // Round 34 — "+ → New task" (open_palette_with("task ")): a task mode of its own, shown as a
    // token in the field ("New task", in the app's language) instead of the English word "task "
    // typed into it, which offered to create a task named "Task" before a word was typed.
    // ⌫ in the empty field or the token's × leaves it.
    let mut task_mode = use_signal(|| tasks_on && app.ui.peek().palette_prefill.eq_ignore_ascii_case("task "));
    let mut q = use_signal(|| if *task_mode.peek() { String::new() } else { app.ui.peek().palette_prefill.clone() });
    let task_mode_on = task_mode() && tasks_on;
    use_hook(move || {
        if !app.ui.peek().palette_prefill.is_empty() {
            app.with_ui(|u| u.palette_prefill.clear());
        }
    });
    let mut idx = use_signal(|| 0usize);
    // Round 15 — "New from template…": choosing a template (only templates are listed).
    let mut picking = use_signal(crate::ui::templates_ui::take_pick_request);
    let today = app.today();
    let query = q.read().clone();
    let ql = query.trim().to_lowercase();

    let mut items: Vec<Item> = vec![];
    if crate::share::looks_like_share(&query) {
        items.push(Item::Shared);
    } else if crate::subscribe::looks_like_feed(&query) {
        items.push(Item::Feed);
    }
    // Round 15 — "free 1h this week", «найди час на этой неделе»: Find free time first.
    let free_ask = crate::freetime::ask(&query);
    if let Some(a) = free_ask {
        items.push(Item::Free(a));
    }
    let tag = tag_calendar(app, &query);
    let parsed = if ql.is_empty() {
        None
    } else {
        let q2 = match &tag { Some((_, tok)) => without_tag(&query, tok), None => query.clone() };
        let q2 = if task_mode_on { format!("task {q2}") } else { q2 };
        // With the to-do list turned off, "task …" is just part of an event's title.
        Some(if app.data.peek().settings.tasks_enabled { parse::parse(&q2, today) } else { parse::parse_event(&q2, today) })
    };
    // Round 34 — a task with nothing to call it ("task ", "todo:" alone) is not offered yet: it
    // was created as a task named after the word that marked it ("Task").
    let parsed = parsed.filter(|p| p.kind != Kind::Task || !p.title.trim().is_empty());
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
                || tag.is_some()
                || p.priority != crate::model::Priority::None
        })
        .unwrap_or(false);
    if let (Some(p), true) = (parsed.clone(), informative) {
        items.push(Item::Create(p));
    }
    // Search events (within ±1 year), nearest first.
    if ql.chars().count() >= 2 {
        let data = app.data.read();
        // (Round 15 perf: only matching events are expanded — same list, far less work.)
        let hit = |e: &crate::model::Event| e.title.to_lowercase().contains(&ql) || e.location.to_lowercase().contains(&ql);
        let mut found: Vec<(i64, crate::cal::Occ, &crate::model::Event)> =
            crate::cal::occurrences_where(&data, today - Duration::days(365), today + Duration::days(366), hit)
                .into_iter()
                .map(|(o, e)| {
                    let dist = (o.start.date() - today).num_days();
                    (if dist >= 0 { dist } else { -dist * 3 }, o, e)
                })
                .collect();
        found.sort_by_key(|(s, _, _)| *s);
        let mut seen = std::collections::HashSet::new();
        // Nearest first, each event once; only the few shown are put into words.
        for (_, o, e) in found {
            if !seen.insert(o.id) {
                continue;
            }
            let when = if o.all_day {
                fmt_relative_day(lang, o.start.date(), today)
            } else {
                format!("{} · {}", fmt_relative_day(lang, o.start.date(), today), fmt_dt_time(o.start, h24))
            };
            items.push(Item::Jump { id: o.id, date: o.date, title: e.title.clone(), when });
            if seen.len() >= 6 {
                break;
            }
        }
    }
    let cmds = [
        Cmd::Today,
        Cmd::FreeTime,
        Cmd::Focus(crate::ui::now_mode::FocusCmd::NowMode),
        Cmd::Focus(crate::ui::now_mode::FocusCmd::Timer),
        Cmd::Focus(crate::ui::now_mode::FocusCmd::Sound),
        Cmd::View(View::Day),
        Cmd::View(View::Days),
        Cmd::View(View::Week),
        Cmd::View(View::Month),
        Cmd::View(View::Year),
        Cmd::Theme,
        Cmd::Sidebar,
        Cmd::Settings,
        Cmd::Help,
        Cmd::Widget,
        Cmd::Import,
        Cmd::Subscribe,
        Cmd::NewCalendar,
        Cmd::Tpl(crate::ui::templates_ui::TplCmd::Pick),
        Cmd::Export,
        Cmd::Print,
        Cmd::TextBigger,
        Cmd::TextSmaller,
    ];
    for c in cmds {
        let label = cmd_label(&app, c).to_lowercase();
        if ql.is_empty() || label.contains(&ql) {
            items.push(Item::Cmd(c));
        }
    }
    // Round 17 — check for updates (desktop); reload onto a waiting new build (web).
    if update_cmd_offered() && (ql.is_empty() || cmd_label(&app, Cmd::Updates).to_lowercase().contains(&ql)) {
        items.push(Item::Cmd(Cmd::Updates));
    }
    // Round 15 — send to phone: the selected event, today, the day on show.
    for c in crate::ui::phone_qr::palette_cmds(&app).into_iter().map(Cmd::Phone) {
        if ql.is_empty() || cmd_label(&app, c).to_lowercase().contains(&ql) {
            items.push(Item::Cmd(c));
        }
    }
    if let (Some(p), false) = (parsed.clone(), informative) {
        items.push(Item::Create(p));
    }
    // Round 15 — event templates: the ones typed come first (after a quick add that names a
    // time); while choosing one, only templates.
    {
        use crate::ui::templates_ui::{palette_matches, TplCmd};
        let choosing = picking();
        let found: Vec<Item> = if choosing || !ql.is_empty() {
            palette_matches(app, &query, choosing).into_iter().take(if choosing { 30 } else { 4 }).map(Item::Template).collect()
        } else {
            vec![]
        };
        if choosing {
            items = found;
            items.push(Item::Cmd(Cmd::Tpl(TplCmd::Manage)));
        } else {
            let at = items.iter().take_while(|i| matches!(i, Item::Shared | Item::Feed) || (informative && matches!(i, Item::Create(_)))).count();
            items.splice(at..at, found);
        }
    }
    // Round 15 — the phrase row already is the command.
    if free_ask.is_some() {
        items.retain(|i| *i != Item::Cmd(Cmd::FreeTime));
    }
    // Round 34 — the task mode makes a task, nothing else.
    if task_mode_on {
        items.retain(|i| matches!(i, Item::Create(_)));
    }
    let n = items.len();
    let cur = if n == 0 { 0 } else { idx().min(n - 1) };
    let items_for_enter = items.clone();
    let raw = query.clone();

    let activate = move |it: Item, raw: String| {
        if it == Item::Cmd(Cmd::Tpl(crate::ui::templates_ui::TplCmd::Pick)) {
            choose_template(picking, q, idx);
            return;
        }
        app.with_ui(|u| u.palette = false);
        match it {
            Item::Create(p) => create_from(app, &p, &raw),
            Item::Jump { id, date, .. } => {
                // Searching can find events in hidden calendars: show them again.
                let cal = app.data.peek().event(id).map(|e| e.calendar);
                if let Some(c) = cal {
                    app.reveal_calendar(c);
                }
                let v = app.ui.peek().view;
                let v = if v == View::Year { View::Week } else { v };
                app.go(date, v);
                app.select(id, date);
            }
            Item::Cmd(c) => run_cmd(app, c),
            Item::Shared => crate::ui::share_sheet::open_link(app, &raw),
            Item::Feed => crate::ui::subscribe_sheet::open(app, &raw),
            Item::Template(id) => crate::ui::templates_ui::use_template(app, id, None),
            Item::Free(a) => crate::ui::freetime_sheet::open(a),
        }
    };

    let reveal = |i: usize| {
        document::eval(&format!("requestAnimationFrame(()=>document.getElementById('pal-{i}')?.scrollIntoView({{block:'nearest'}}))"));
    };
    let first_cmd = items.iter().position(|i| matches!(i, Item::Cmd(_)));
    let first_jump = items.iter().position(|i| matches!(i, Item::Jump { .. }));
    let first_tpl = items.iter().position(|i| matches!(i, Item::Template(_)));

    rsx! {
        div { class: "palette glass", onclick: move |e: MouseEvent| e.stop_propagation(),
            div { class: "pal-input",
                Icon { i: I::Search, size: 18.0 }
                if picking() {
                    button { class: "pal-token", title: "{t.close}", onclick: move |_| { picking.set(false); idx.set(0); },
                        Icon { i: I::Stack, size: 13.0 }
                        "{t.tpl_section}"
                        Icon { i: I::Close, size: 10.0 }
                    }
                } else if task_mode_on {
                    button { class: "pal-token", title: "{t.close}", onclick: move |_| { task_mode.set(false); idx.set(0); },
                        Icon { i: I::Check, size: 13.0 }
                        "{t.new_task}"
                        Icon { i: I::Close, size: 10.0 }
                    }
                }
                input {
                    id: "palette-input",
                    r#type: "text",
                    autocomplete: "off",
                    spellcheck: "false",
                    placeholder: if picking() { "{t.tpl_pick_ph}" } else if task_mode_on { "{t.add_task}" } else if tasks_on { "{t.search_ph}" } else { "{t.search_ph_events}" },
                    value: "{query}",
                    onmounted: move |e: MountedEvent| { spawn(async move { let _ = e.data().set_focus(true).await; }); },
                    oninput: move |e| { q.set(e.value()); idx.set(0); },
                    onkeydown: move |e: KeyboardEvent| {
                        match e.key() {
                            Key::ArrowDown => { e.prevent_default(); if n > 0 { let i = (cur + 1) % n; idx.set(i); reveal(i); } }
                            Key::ArrowUp => { e.prevent_default(); if n > 0 { let i = (cur + n - 1) % n; idx.set(i); reveal(i); } }
                            // Round 15 — ⌫ in the empty field leaves "choose a template".
                            Key::Backspace if picking() && q.peek().is_empty() => { e.prevent_default(); picking.set(false); idx.set(0); }
                            Key::Backspace if task_mode_on && q.peek().is_empty() => { e.prevent_default(); task_mode.set(false); idx.set(0); }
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
            if ql.is_empty() && !picking() && !task_mode_on {
                {
                    // Round 43 — how a line is written: a colon makes an exact time ("13 00" alone
                    // used to leave "00" in the title), "!!" importance, "#" a calendar… In two
                    // columns whose keys line up (one in a narrow palette), folded away from the
                    // button beside the examples once learned (remembered on this device).
                    let guide_hidden = app.data.read().settings.pal_guide_hidden;
                    let shown: Vec<(&'static str, &'static str)> =
                        t.pal_guide.iter().enumerate().filter(|(i, _)| tasks_on || i + 1 < t.pal_guide.len()).map(|(_, p)| *p).collect();
                    let fold = move |_| {
                        crate::state::user_changed();
                        let mut d = app.data;
                        let h = d.peek().settings.pal_guide_hidden;
                        d.write().settings.pal_guide_hidden = !h;
                        document::eval("document.getElementById('palette-input')?.focus({ preventScroll: true })");
                    };
                    rsx! {
                        div { class: "pal-hint",
                            Icon { i: I::Bolt, size: 13.0 }
                            span { class: "pal-hint-text", if tasks_on { "{t.palette_hint}" } else { "{t.palette_hint_events}" } }
                            button {
                                class: if guide_hidden { "pal-guide-toggle" } else { "pal-guide-toggle open" },
                                r#type: "button",
                                tabindex: "-1",
                                aria_expanded: "{!guide_hidden}",
                                onmousedown: move |e: MouseEvent| e.prevent_default(),
                                onclick: fold,
                                if guide_hidden { "{t.pal_guide_show}" } else { "{t.pal_guide_hide}" }
                                Icon { i: I::ChevronDown, size: 11.0 }
                            }
                        }
                        if !guide_hidden {
                            div { class: "pal-guide",
                                // (One grid, read across: two pairs a row, each column of keys
                                // lined up; one pair a row in a narrow palette, style.css.)
                                div { class: "pal-guide-grid",
                                    for (k, v) in shown {
                                        code { class: "pal-guide-k", "{k}" }
                                        span { class: "pal-guide-v", "{v}" }
                                    }
                                }
                            }
                        }
                    }
                }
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
                            if Some(i) == first_tpl { div { class: "pal-sec", "{t.tpl_section}" } }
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
                                    Item::Shared => rsx! {
                                        span { class: "pal-ic strong", Icon { i: I::Calendar, size: 15.0 } }
                                        span { class: "pal-main", "{t.open_shared_cmd}" }
                                    },
                                    Item::Feed => rsx! {
                                        span { class: "pal-ic strong", Icon { i: I::Link, size: 15.0 } }
                                        span { class: "pal-main", "{t.subscribe_link}" }
                                        span { class: "pal-side", "{crate::subscribe::host_of(&query)}" }
                                    },
                                    Item::Template(id) => rsx! { crate::ui::templates_ui::PaletteRow { id } },
                                    Item::Free(a) => rsx! { FreePreview { a } },
                                }
                            }
                            }
                        }
                    }
                }
                if n == 0 && !task_mode_on {
                    div { class: "pal-empty", "{t.nothing_found}" }
                }
                if picking() && first_tpl.is_none() {
                    div { class: "pal-empty", if query.trim().is_empty() { "{t.tpl_empty}" } else { "{t.nothing_found}" } }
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
    if let Some((id, _)) = tag_calendar(app, &raw) {
        chips.push(format!("#{}", app.cal_name(id)));
    } else if let Some(id) = p.category.and_then(|k| app.data.peek().calendar_of_kind(k)) {
        chips.push(format!("#{}", app.cal_name(id)));
    }
    if p.priority != crate::model::Priority::None {
        chips.push(format!("⚑ {}", crate::i18n::priority_name(lang, p.priority)));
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

/// Round 15 — "New from template…": the list turns into the templates to choose from.
fn choose_template(mut picking: Signal<bool>, mut q: Signal<String>, mut idx: Signal<usize>) {
    picking.set(true);
    q.set(String::new());
    idx.set(0);
}

/// Round 15 — the "Find free time" row for a typed phrase: what it will look for.
#[component]
fn FreePreview(a: crate::freetime::Ask) -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let mut chips: Vec<String> = vec![];
    if let Some(m) = a.minutes {
        chips.push(crate::ui::freetime_sheet::len_label(lang, m));
    }
    if let Some(s) = a.span {
        use crate::freetime::Span;
        chips.push(match s {
            Span::Today => t.today,
            Span::Tomorrow => t.tomorrow,
            Span::ThisWeek | Span::Custom => t.ft_this_week,
            Span::NextWeek => t.ft_next_week,
        }.to_string());
    }
    rsx! {
        span { class: "pal-ic strong", Icon { i: I::FreeTime, size: 15.0 } }
        span { class: "pal-main", span { class: "pal-verb", "{t.ft_title}" } }
        span { class: "pal-chips",
            for (i, c) in chips.into_iter().enumerate() {
                span { key: "{i}", class: "pchip", "{c}" }
            }
        }
        kbd { "↵" }
    }
}
