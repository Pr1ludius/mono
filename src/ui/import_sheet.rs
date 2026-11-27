//! The import sheet, in two flavours:
//! * **Calendar** — calendar files (.ics, .vcs, Google .zip, CSV, backups). The user must say
//!   which calendar the events go into (an existing one, a new one, or "as in the files").
//! * **Tasks** — task lists (.txt, .md, Todoist CSV, to-dos in .ics) into the to-do list.
//! Dropped files pick the flavour from their content. Everything lands in one undo step.

use std::rc::Rc;

use dioxus::prelude::*;

use crate::i18n::{calendar_name, events_word};
use crate::import::{self, Source};
use crate::model::{CalIcon, Calendar, Id};
use crate::state::{use_app, App, ImportMode};
use crate::ui::icons::{cal_icon, Icon, I};

/// What the file picker offers for each flavour.
const ACCEPT_CAL: &str = ".ics,.ical,.icalendar,.ifb,.vcs,.csv,.tsv,.zip,.json,text/calendar,text/csv,application/zip,application/json";
const ACCEPT_TASKS: &str = ".txt,.md,.markdown,.csv,.tsv,.ics,.json,text/plain,text/markdown,text/csv,text/calendar,application/json";

/// Where calendar events go.
#[derive(Clone, PartialEq, Debug)]
enum Target {
    /// Not chosen yet — the Import button waits for a choice.
    Unset,
    /// Each source into the calendar it names (matched by name / kind, else a new one).
    AsInFiles,
    Existing(Id),
    /// One new calendar for everything.
    New,
}

#[derive(Clone, PartialEq, Debug)]
struct Row {
    key: u64,
    src: Source,
}

#[component]
pub fn ImportSheet() -> Element {
    let app = use_app();
    let open = app.ui.read().import;
    let seq = app.ui.read().import_seq;
    rsx! {
        div {
            class: if open { "modal-wrap open" } else { "modal-wrap" },
            onclick: move |_| close(app),
            if open { ImportBody { key: "{seq}" } }
        }
    }
}

fn close(app: App) {
    app.with_ui(|u| {
        u.import = false;
        u.import_files.clear();
        u.import_errors.clear();
    });
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

/// A pleasant icon for a new calendar, guessed from its name.
pub(crate) fn guess_icon(name: &str) -> CalIcon {
    let n = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    if has(&["uni", "school", "study", "class", "lecture", "учёб", "учеб", "школ", "пар", "лекц", "навчан", "schul", "studi", "école", "cours", "escuela", "clase", "les"]) {
        CalIcon::Cap
    } else if has(&["work", "job", "office", "работ", "робот", "arbeit", "travail", "trabajo", "werk"]) {
        CalIcon::Briefcase
    } else if has(&["sport", "gym", "fitness", "трен", "спорт", "football", "футбол"]) {
        CalIcon::Ball
    } else if has(&["birthday", "holiday", "праздн", "день рожд", "feiertag", "férié", "festivo", "feestdag"]) {
        CalIcon::Star
    } else if has(&["trip", "travel", "flight", "поезд", "путеш", "reise", "voyage", "viaje", "reis"]) {
        CalIcon::Plane
    } else if has(&["family", "home", "сем", "дом", "familie", "famille", "familia", "gezin"]) {
        CalIcon::Home
    } else {
        CalIcon::Book
    }
}

/// The calendar a source would land in under "as in the files", if one already exists.
fn matching_calendar(app: App, src: &Source) -> Option<Id> {
    let d = app.data.peek();
    if let Some(id) = src.kind.and_then(|k| d.calendar_of_kind(k)).filter(|id| !d.is_read_only(*id)) {
        return Some(id);
    }
    let n = norm(&src.name);
    if n.is_empty() {
        return None;
    }
    let lang = d.settings.lang;
    // Calendars shared with you are read-only: never import into them.
    d.calendars.iter().filter(|c| !c.read_only).find(|c| norm(&calendar_name(lang, c)) == n).map(|c| c.id)
}

/// Keep only what this flavour imports.
fn relevant(src: &Source, mode: ImportMode) -> bool {
    match mode {
        ImportMode::Tasks => !src.tasks.is_empty(),
        _ => !src.events.is_empty(),
    }
}

#[component]
fn ImportBody() -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let mut rows = use_signal(Vec::<Row>::new);
    let mut errors = use_signal(Vec::<String>::new);
    let mut next_key = use_signal(|| 1u64);
    let mut target = use_signal(|| Target::Unset);
    let mut new_name = use_signal(String::new);
    // Tasks found in calendar files (imported separately) — shown as a note.
    let mut skipped = use_signal(|| 0usize);
    // The target was suggested by Mono (not picked by the user): it follows the file list.
    let mut suggested = use_signal(|| false);

    // Parse files handed over by drag & drop / the file picker.
    let pending = app.ui.read().import_files.clone();
    use_effect(use_reactive!(|pending| {
        if pending.is_empty() {
            return;
        }
        app.with_ui(|u| u.import_files.clear());
        let now = *app.now.peek();
        let mut parsed: Vec<(String, Result<Vec<Source>, String>)> =
            pending.iter().map(|(name, bytes)| (name.clone(), import::read_file(name, bytes, now))).collect();
        // Dropped files decide the flavour: anything with events → calendar, else tasks.
        if app.ui.peek().import_mode == ImportMode::Auto {
            let any_events = parsed.iter().any(|(_, r)| r.as_ref().map(|v| v.iter().any(|s| !s.events.is_empty())).unwrap_or(false));
            let any_tasks = parsed.iter().any(|(_, r)| r.as_ref().map(|v| v.iter().any(|s| !s.tasks.is_empty())).unwrap_or(false));
            let mode = if !any_events && any_tasks { ImportMode::Tasks } else { ImportMode::Calendar };
            app.with_ui(|u| u.import_mode = mode);
        }
        let mode = app.ui.peek().import_mode;
        for (name, res) in parsed.drain(..) {
            match res {
                Ok(sources) => {
                    let tasks_here: usize = sources.iter().map(|s| s.tasks.len()).sum();
                    let events_here: usize = sources.iter().map(|s| s.events.len()).sum();
                    if mode != ImportMode::Tasks {
                        let prev = *skipped.peek();
                        skipped.set(prev + tasks_here);
                    }
                    let keep: Vec<Source> = sources.into_iter().filter(|s| relevant(s, mode)).collect();
                    if keep.is_empty() {
                        let t = app.t();
                        let why = match mode {
                            ImportMode::Tasks if events_here > 0 => t.no_tasks_in_file,
                            ImportMode::Tasks => t.import_nothing,
                            _ if tasks_here > 0 => t.no_events_in_file,
                            _ => t.import_nothing,
                        };
                        errors.write().push(format!("{name} — {why}"));
                    }
                    for src in keep {
                        let key = *next_key.peek();
                        next_key.set(key + 1);
                        rows.write().push(Row { key, src });
                    }
                }
                Err(_) => errors.write().push(format!("{name} — {}", app.t().import_failed)),
            }
        }
        refresh(app, rows, target, suggested, new_name);
    }));

    let mode = match app.ui.read().import_mode {
        ImportMode::Tasks => ImportMode::Tasks,
        _ => ImportMode::Calendar,
    };
    let tasks_on = app.data.read().settings.tasks_enabled;
    let list = rows.read().clone();
    let n_events: usize = list.iter().map(|r| r.src.events.len()).sum();
    let n_tasks: usize = list.iter().map(|r| r.src.tasks.len()).sum();
    let mut errs = errors.read().clone();
    errs.extend(app.ui.read().import_errors.iter().cloned());
    let cur = target();
    let cals: Vec<(Id, String, String, CalIcon)> = {
        let d = app.data.read();
        d.calendars.iter().filter(|c| !c.read_only).map(|c| (c.id, calendar_name(lang, c), c.class(), c.icon)).collect()
    };
    let new_cls = format!("cc-{}", app.data.read().free_color());
    let new_icon = guess_icon(&new_name());

    let (title, hint, accept, head_icon) = match mode {
        ImportMode::Tasks => (t.import_tasks, t.import_tasks_hint, ACCEPT_TASKS, I::Note),
        _ => (t.import_cal, t.import_cal_hint, ACCEPT_CAL, I::Calendar),
    };
    let ready = match mode {
        ImportMode::Tasks => tasks_on && n_tasks > 0,
        _ => n_events > 0 && cur != Target::Unset && !(cur == Target::New && new_name().trim().is_empty()),
    };
    let summary = match mode {
        ImportMode::Tasks => format!("{}: {n_tasks}", t.tasks),
        _ => {
            let into = match &cur {
                Target::Unset => t.choose_calendar_first.to_string(),
                Target::AsInFiles => t.keep_separate.to_string(),
                Target::Existing(id) => cals.iter().find(|c| c.0 == *id).map(|c| c.1.clone()).unwrap_or_default(),
                Target::New => new_name().trim().to_string(),
            };
            format!("{n_events} {} → {into}", events_word(lang, n_events))
        }
    };
    let multi = list.len() > 1;
    let skipped_note = t.skipped_tasks.replace("{n}", &skipped().to_string());

    rsx! {
        div { class: "import-sheet glass", onclick: move |e: MouseEvent| e.stop_propagation(),
            div { class: "imp-head",
                span { class: "imp-head-ic", Icon { i: head_icon, size: 18.0 } }
                div { class: "imp-head-text",
                    h2 { "{title}" }
                    span { "{hint}" }
                }
                button { class: "icon-btn", onclick: move |_| close(app), Icon { i: I::Close, size: 16.0 } }
            }
            div { class: "import-body",
                if mode == ImportMode::Tasks && !tasks_on {
                    div { class: "imp-banner",
                        Icon { i: I::Info, size: 16.0 }
                        span { "{t.tasks_off}" }
                        button {
                            class: "primary-btn small",
                            onclick: move |_| { let mut d = app.data; d.write().settings.tasks_enabled = true; },
                            "{t.turn_on}"
                        }
                    }
                }
                // ---- 1. Files ----
                if list.is_empty() {
                    label { class: "drop-zone",
                        span { class: "drop-ic", Icon { i: I::Upload, size: 24.0 } }
                        span { class: "drop-title", "{t.choose_files}" }
                        span { class: "drop-hint", "{t.drop_files}" }
                        FileInput { accept }
                    }
                } else {
                    div { class: "imp-section",
                        div { class: "imp-label", "{t.files}" }
                        div { class: "import-rows",
                            for r in list.clone() {
                                {
                                    let key = r.key;
                                    let count = match mode {
                                        ImportMode::Tasks => format!("{}: {}", t.tasks, r.src.tasks.len()),
                                        _ => format!("{} {}", r.src.events.len(), events_word(lang, r.src.events.len())),
                                    };
                                    let name = if r.src.name.trim().is_empty() { r.src.file.clone() } else { r.src.name.clone() };
                                    let show_file = r.src.file != name;
                                    rsx! {
                                        div { key: "{key}", class: "import-row",
                                            span { class: "imp-file-ic", Icon { i: if mode == ImportMode::Tasks { I::Note } else { I::Calendar }, size: 15.0 } }
                                            div { class: "import-row-text",
                                                span { class: "import-name", "{name}" }
                                                span { class: "import-meta", "{count}" if show_file { " · {r.src.file}" } }
                                            }
                                            button {
                                                class: "icon-btn sm",
                                                title: "{t.delete}",
                                                onclick: move |_| {
                                                    rows.write().retain(|r| r.key != key);
                                                    refresh(app, rows, target, suggested, new_name);
                                                },
                                                Icon { i: I::Close, size: 14.0 }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        label { class: "ghost-btn import-more",
                            Icon { i: I::Plus, size: 15.0 }
                            "{t.import_more}"
                            FileInput { accept }
                        }
                    }
                }
                // ---- 2. Which calendar (calendar files only) ----
                if mode != ImportMode::Tasks && !list.is_empty() {
                    div { class: "imp-section",
                        div { class: "imp-label", "{t.which_calendar}" }
                        div { class: "cal-choices",
                            if multi {
                                button {
                                    class: if cur == Target::AsInFiles { "cal-choice on" } else { "cal-choice" },
                                    onclick: move |_| { target.set(Target::AsInFiles); suggested.set(false); },
                                    span { class: "swatch big", Icon { i: I::Copy, size: 14.0 } }
                                    span { class: "cal-choice-text",
                                        span { class: "cal-choice-name", "{t.keep_separate}" }
                                        span { class: "cal-choice-sub", "{t.keep_separate_desc}" }
                                    }
                                }
                            }
                            for (id, name, cls, ic) in cals {
                                button {
                                    key: "{id}",
                                    class: if cur == Target::Existing(id) { "cal-choice on {cls}" } else { "cal-choice {cls}" },
                                    onclick: move |_| { target.set(Target::Existing(id)); suggested.set(false); },
                                    span { class: "swatch big {cls}", Icon { i: cal_icon(ic), size: 14.0 } }
                                    span { class: "cal-choice-text", span { class: "cal-choice-name", "{name}" } }
                                }
                            }
                            // (A div: it holds the name field once chosen. Round 19 — reachable
                            // with Tab, and Enter or Space chooses it, like the buttons above.)
                            div {
                                class: if cur == Target::New { "cal-choice new on {new_cls}" } else { "cal-choice new {new_cls}" },
                                role: "button",
                                tabindex: "0",
                                onclick: move |_| { target.set(Target::New); suggested.set(false); },
                                onkeydown: move |e: KeyboardEvent| {
                                    if matches!(e.key(), Key::Enter) || e.key() == Key::Character(" ".into()) {
                                        e.prevent_default();
                                        e.stop_propagation();
                                        target.set(Target::New);
                                        suggested.set(false);
                                    }
                                },
                                span { class: "swatch big {new_cls}", Icon { i: if cur == Target::New { cal_icon(new_icon) } else { I::Plus }, size: 14.0 } }
                                span { class: "cal-choice-text",
                                    span { class: "cal-choice-name", "{t.new_calendar}" }
                                    if cur == Target::New {
                                        input {
                                            class: "cal-choice-input",
                                            r#type: "text",
                                            placeholder: "{t.calendar_name_ph}",
                                            value: "{new_name}",
                                            onmounted: move |e| { spawn(async move { let _ = e.data().set_focus(true).await; }); },
                                            oninput: move |e| new_name.set(e.value()),
                                            onkeydown: move |e: KeyboardEvent| e.stop_propagation(),
                                            onclick: move |e: MouseEvent| e.stop_propagation(),
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if mode != ImportMode::Tasks && skipped() > 0 && !list.is_empty() {
                    div { class: "import-note", Icon { i: I::Note, size: 14.0 } span { "{skipped_note}" } }
                }
                for e in errs {
                    div { class: "import-err", Icon { i: I::Info, size: 14.0 } span { "{e}" } }
                }
            }
            div { class: "import-foot",
                span { class: if ready || list.is_empty() { "import-sum" } else { "import-sum wait" },
                    if !list.is_empty() { "{summary}" }
                }
                button { class: "ghost-btn", onclick: move |_| close(app), "{t.cancel}" }
                button {
                    class: "primary-btn",
                    disabled: !ready,
                    onclick: move |_| run_import(app, mode, rows.peek().clone(), target.peek().clone(), new_name.peek().trim().to_string()),
                    "{t.import_btn}"
                }
            }
        }
    }
}

/// Keep the calendar choice in step with the file list: forget choices that no longer
/// apply, and (re)suggest a calendar for a single file that clearly belongs to one.
fn refresh(app: App, rows: Signal<Vec<Row>>, mut target: Signal<Target>, mut suggested: Signal<bool>, mut new_name: Signal<String>) {
    let r = rows.peek();
    let n = r.len();
    let first_name = r.first().map(|x| x.src.name.trim().to_string()).unwrap_or_default();
    let suggestion = if n == 1 { matching_calendar(app, &r[0].src) } else { None };
    drop(r);
    let cur = target.peek().clone();
    let stale = match cur {
        _ if n == 0 => true,
        Target::AsInFiles => n < 2,
        Target::Existing(_) => *suggested.peek(),
        _ => false,
    };
    if stale {
        target.set(Target::Unset);
        suggested.set(false);
    }
    if *target.peek() == Target::Unset {
        if let Some(id) = suggestion {
            target.set(Target::Existing(id));
            suggested.set(true);
        }
    }
    // The name for a new calendar follows the files until the user picks "New calendar".
    if *target.peek() != Target::New {
        new_name.set(first_name);
    }
}

/// Hidden `<input type=file>` inside a label: clicking the label opens the system picker
/// (works on the web and in the desktop webview without any script).
#[component]
fn FileInput(accept: &'static str) -> Element {
    let app = use_app();
    rsx! {
        input {
            id: "import-file",
            r#type: "file",
            multiple: true,
            accept,
            class: "hidden-file",
            onchange: move |e| {
                let files = e.files();
                spawn(async move {
                    let mut got = vec![];
                    let mut failed = vec![];
                    for f in files {
                        match f.read_bytes().await {
                            Ok(b) => got.push((f.name(), Rc::new(b.to_vec()))),
                            Err(_) => failed.push(format!("{} — {}", f.name(), app.t().import_failed)),
                        }
                    }
                    app.with_ui(|u| u.import_errors.extend(failed));
                    app.open_import_as(None, got);
                    document::eval("const f=document.getElementById('import-file'); if(f) f.value='';");
                });
            },
        }
    }
}

/// Import everything in a single undo step.
fn run_import(app: App, mode: ImportMode, rows: Vec<Row>, target: Target, new_name: String) {
    let mut added = (0usize, 0usize);
    let mut shown: Vec<Id> = vec![];
    let lang = app.lang();
    app.commit(|d| {
        if mode == ImportMode::Tasks {
            for r in rows.iter() {
                let only = Source { events: vec![], ..r.src.clone() };
                added.1 += import::apply(d, &only, 0).1;
            }
            return;
        }
        let make = |d: &mut crate::model::Data, name: &str| {
            let id = d.new_id();
            let color = d.free_color();
            d.calendars.push(Calendar { id, name: name.trim().to_string(), kind: None, color, icon: guess_icon(name), ..Default::default() });
            id
        };
        let single = match &target {
            Target::Existing(id) if d.calendar(*id).is_some() && !d.is_read_only(*id) => Some(*id),
            Target::New => Some(make(d, if new_name.is_empty() { "Imported" } else { &new_name })),
            _ => None,
        };
        for r in rows.iter() {
            let cal = match single {
                Some(id) => id,
                None => {
                    // "As in the files": the calendar with that name (or kind), else a new one.
                    let n = norm(&r.src.name);
                    let found = r.src.kind.and_then(|k| d.calendar_of_kind(k)).or_else(|| {
                        d.calendars.iter().filter(|c| !c.read_only).find(|c| !n.is_empty() && norm(&calendar_name(lang, c)) == n).map(|c| c.id)
                    });
                    match found {
                        Some(id) => id,
                        None => make(d, if r.src.name.trim().is_empty() { "Imported" } else { &r.src.name }),
                    }
                }
            };
            let only = Source { tasks: vec![], ..r.src.clone() };
            let (e, _) = import::apply(d, &only, cal);
            added.0 += e;
            if e > 0 && !shown.contains(&cal) {
                shown.push(cal);
            }
        }
    });
    // Everything that was imported should be visible.
    for cal in shown {
        app.reveal_calendar(cal);
    }
    if mode == ImportMode::Tasks {
        app.with_ui(|u| u.sidebar = true);
    }
    close(app);
    app.sound(crate::sound::Sound::Create);
    let t = app.t();
    let msg = if mode == ImportMode::Tasks {
        format!("{} · {}: {}", t.imported, t.tasks, added.1)
    } else {
        format!("{} · {} {}", t.imported, added.0, events_word(lang, added.0))
    };
    app.notify(msg, added.0 + added.1 > 0);
}
