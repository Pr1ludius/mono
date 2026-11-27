//! Round 15 — event templates in the UI (the model is `crate::templates`):
//! * "Save as template…" from the event card and the editor: a small sheet with the name;
//! * Settings → Calendar → Templates: make, rename, edit, reorder and delete (with Undo);
//! * using one: ⌘K (typing its name, or "New from template…"), the "+" menu's "From template".

use chrono::{NaiveDate, NaiveTime, Timelike};
use dioxus::prelude::*;

use crate::i18n::{fmt_duration, fmt_hm, plural_slavic, priority_name, reminder_label};
use crate::model::{Category, Data, Event, Id, Lang, Priority, View};
use crate::state::{use_app, App};
use crate::templates::{self, Template, MAX_TEMPLATES};
use crate::ui::editor::REMINDERS;
use crate::ui::icons::{cal_icon, Icon, I};

/// The event (and the occurrence's day) "Save as template…" was chosen for; None = closed.
static SAVE: GlobalSignal<Option<(Id, NaiveDate)>> = Signal::global(|| None);
/// The template open for editing in Settings (one at a time).
static OPEN: GlobalSignal<Option<u64>> = Signal::global(|| None);
/// A template just made with "New template": its name field takes the focus once.
static FOCUS_NAME: GlobalSignal<Option<u64>> = Signal::global(|| None);
/// ⌘K should open straight in "choose a template" (see [`take_pick_request`]).
static PICK_NEXT: GlobalSignal<bool> = Signal::global(|| false);

/// Lengths offered for timed templates, in minutes (a template's own odd length is added).
const LENGTHS: [u32; 19] = [5, 10, 15, 20, 30, 45, 60, 75, 90, 105, 120, 150, 180, 240, 300, 360, 480, 720, 1440];

// ---------- the save sheet ----------

/// "Save as template…" for event `id` (as seen on `date`).
pub fn open_save(app: App, id: Id, date: NaiveDate) {
    if app.data.peek().event(id).is_some() {
        *SAVE.write() = Some((id, date));
    }
}

/// Is the save sheet open? (Single-key shortcuts rest meanwhile.)
pub fn sheet_open() -> bool {
    SAVE.peek().is_some()
}

/// Escape: close the save sheet if it is open. True when it was.
pub fn close_top() -> bool {
    if SAVE.peek().is_some() {
        *SAVE.write() = None;
        return true;
    }
    false
}

fn close_save() {
    *SAVE.write() = None;
}

#[component]
pub fn SaveTemplateSheet() -> Element {
    let app = use_app();
    let req = SAVE();
    let ev = req.and_then(|(id, _)| app.data.read().event(id).cloned());
    let open = ev.is_some();
    rsx! {
        div {
            class: if open { "modal-wrap open" } else { "modal-wrap" },
            onclick: move |_| close_save(),
            if let Some(ev) = ev {
                SaveBody { key: "{ev.id}", ev }
            }
        }
    }
}

#[component]
fn SaveBody(ev: Event) -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let h24 = app.h24();
    let suggested = if ev.title.trim().is_empty() { t.new_event.to_string() } else { ev.title.trim().to_string() };
    let mut name = use_signal(|| suggested);
    let mut keep_time = use_signal(|| true);
    let full = app.data.read().templates.len() >= MAX_TEMPLATES;
    let preview = Template::from_event(&ev, &name(), keep_time(), 1);
    let (cls, ic, cal) = cal_look(app, &preview);
    let sub = summary(lang, h24, &preview, &cal);
    let full_msg = t.tpl_full.replace("{n}", &MAX_TEMPLATES.to_string());
    let start_label = t.tpl_keep_time.replace("{time}", &fmt_hm((ev.start.hour() * 60 + ev.start.minute()) as i64, h24));
    let ev_for_save = ev.clone();
    let save = move || {
        if app.data.peek().templates.len() >= MAX_TEMPLATES {
            return;
        }
        let typed = name.peek().trim().to_string();
        let id = templates::fresh_id(&app.data.peek().templates);
        let tp = Template::from_event(&ev_for_save, &typed, *keep_time.peek(), id);
        let label = tp.label().to_string();
        app.commit(|d| d.templates.push(tp));
        close_save();
        let msg = app.t().tpl_saved.replace("{name}", &label);
        app.notify(msg, true);
    };
    let save2 = save.clone();
    let save3 = save.clone();
    rsx! {
        div { class: "share-sheet tpl-sheet glass", onclick: move |e: MouseEvent| e.stop_propagation(),
            div { class: "imp-head",
                span { class: "swatch big {cls}", Icon { i: I::Stack, size: 16.0 } }
                div { class: "imp-head-text",
                    h2 { "{t.tpl_save_title}" }
                    span { "{t.tpl_save_desc}" }
                }
                button { class: "icon-btn", title: "{t.close}", onclick: move |_| close_save(), Icon { i: I::Close, size: 16.0 } }
            }
            div { class: "import-body",
                label { class: "sub-field",
                    span { class: "sub-label", "{t.tpl_name}" }
                    input {
                        r#type: "text",
                        autocomplete: "off",
                        placeholder: "{t.tpl_name_ph}",
                        value: "{name}",
                        maxlength: "120",
                        onmounted: move |e: MountedEvent| {
                            spawn(async move {
                                let _ = e.data().set_focus(true).await;
                                document::eval("requestAnimationFrame(() => { const i = document.querySelector('.tpl-sheet input'); if (i) i.select(); });");
                            });
                        },
                        oninput: move |e| name.set(e.value()),
                        onkeydown: move |e: KeyboardEvent| {
                            if e.key() == Key::Enter {
                                e.prevent_default();
                                save2();
                            }
                        },
                    }
                }
                if !ev.all_day {
                    div { class: "tpl-keep",
                        div { class: "tpl-keep-text",
                            div { class: "tpl-keep-title", Icon { i: I::Clock, size: 14.0 } "{start_label}" }
                            div { class: "tpl-keep-desc", "{t.tpl_keep_time_desc}" }
                        }
                        button {
                            class: if keep_time() { "switch on" } else { "switch" },
                            role: "switch",
                            "aria-checked": "{keep_time()}",
                            onclick: move |_| keep_time.set(!keep_time()),
                            span { class: "knob" }
                        }
                    }
                }
                div { class: "tpl-preview",
                    span { class: "swatch {cls}", Icon { i: cal_icon(ic), size: 13.0 } }
                    div { class: "tpl-preview-text",
                        div { class: "tpl-preview-title", "{display_title(t, &preview)}" }
                        div { class: "tpl-preview-sub", "{sub}" }
                    }
                }
                if full {
                    div { class: "import-err", role: "alert",
                        Icon { i: I::Info, size: 14.0 }
                        span { "{full_msg}" }
                    }
                }
            }
            div { class: "import-foot",
                span { class: "import-sum" }
                button { class: "ghost-btn", onclick: move |_| close_save(), "{t.cancel}" }
                button {
                    class: "primary-btn",
                    disabled: full,
                    onclick: move |_| save3(),
                    Icon { i: I::Stack, size: 15.0 }
                    "{t.tpl_save_btn}"
                }
            }
        }
    }
}

// ---------- shared helpers ----------

/// "1 day" / "3 days" (Slavic plurals in Russian and Ukrainian).
pub fn days_label(lang: Lang, n: u32) -> String {
    let t = crate::i18n::tr(lang);
    if n == 1 {
        return t.tpl_one_day.to_string();
    }
    match lang {
        Lang::Ru => format!("{n} {}", plural_slavic(n as usize, "день", "дня", "дней")),
        Lang::Uk => format!("{n} {}", plural_slavic(n as usize, "день", "дні", "днів")),
        _ => t.tpl_n_days.replace("{n}", &n.to_string()),
    }
}

/// The calendar events from `tp` go into now: (colour class, icon, name).
pub(crate) fn cal_look(app: App, tp: &Template) -> (String, crate::model::CalIcon, String) {
    let fallback = app.default_calendar(Some(Category::Work));
    let d = app.data.read();
    let id = templates::calendar_for(tp, &d, fallback);
    (d.cal_class(id), d.cal_icon(id), crate::i18n::cal_name(d.settings.lang, &d, id))
}

/// When and how long, and where: "10:15 · 1 h 30 min · Study", "Next half hour · 1 h · Work",
/// "All day · 3 days · Trips".
pub(crate) fn summary(lang: Lang, h24: bool, tp: &Template, cal: &str) -> String {
    let t = crate::i18n::tr(lang);
    let mut parts: Vec<String> = vec![];
    if tp.all_day {
        parts.push(t.all_day.to_string());
        if tp.days() > 1 {
            parts.push(days_label(lang, tp.days()));
        }
    } else {
        parts.push(match tp.start {
            Some(m) => fmt_hm(m as i64, h24),
            None => t.tpl_next_half.to_string(),
        });
        parts.push(fmt_duration(lang, tp.minutes as i64));
    }
    if !cal.is_empty() {
        parts.push(cal.to_string());
    }
    parts.join(" · ")
}

/// The template's name in lists ("Untitled" when it has neither name nor title).
pub(crate) fn display_title(t: &'static crate::i18n::Tr, tp: &Template) -> String {
    let l = tp.label();
    if l.is_empty() {
        t.tpl_untitled.to_string()
    } else {
        l.to_string()
    }
}

/// Make an event from template `id` on `day` (None = today) and open it in the editor.
pub fn use_template(app: App, id: u64, day: Option<NaiveDate>) {
    let Some(tp) = app.data.peek().templates.iter().find(|t| t.id == id).cloned() else { return };
    crate::ui::sync_now(app);
    let now = crate::platform::now();
    let day = day.unwrap_or(now.date());
    let fallback = app.default_calendar(Some(Category::Work));
    let cal = templates::calendar_for(&tp, &app.data.peek(), fallback);
    app.reveal_calendar(cal);
    let mut new_id = 0;
    let mut made = None;
    app.commit(|d| {
        new_id = d.new_id();
        let e = tp.event(new_id, day, now, cal);
        made = Some((e.start, e.all_day));
        d.events.push(e);
    });
    let Some((start, all_day)) = made else { return };
    app.sound(crate::sound::Sound::Create);
    app.mark_born(new_id);
    let v = app.ui.peek().view;
    let v = if v == View::Year { View::Week } else { v };
    app.go(start.date(), v);
    app.select(new_id, start.date());
    // Open in the editor: it is a real event already (not a draft that vanishes untouched).
    app.with_ui(|u| {
        u.editing = true;
        u.edit_snap = false;
        u.fresh = false;
        u.fresh_snap = None;
        u.pop_at = None;
        u.focus_req = false;
        u.palette = false;
        u.settings = false;
    });
    if !all_day {
        app.reveal_time(start);
    }
    let msg = app.t().tpl_created.replace("{name}", &display_title(app.t(), &tp));
    app.notify(msg, true);
}

/// Settings → Calendar, with the Templates section in view.
pub fn manage(app: App) {
    let tab = crate::ui::settings::Tab::ALL.iter().position(|x| *x == crate::ui::settings::Tab::Calendar).unwrap_or(0);
    app.with_ui(|u| u.palette = false);
    app.open_settings_tab(tab);
    crate::ui::settings_search::reveal("templates", None);
}

// ---------- ⌘K ----------

/// The template commands in ⌘K.
#[derive(Clone, Copy, PartialEq)]
pub enum TplCmd {
    /// "New from template…": list the templates to choose from.
    Pick,
    /// "Manage templates…": Settings → Calendar → Templates.
    Manage,
}

pub fn cmd_label(app: &App, c: TplCmd) -> String {
    let t = app.t();
    match c {
        TplCmd::Pick => t.tpl_new_from.to_string(),
        TplCmd::Manage => t.tpl_manage.to_string(),
    }
}

pub fn cmd_icon(c: TplCmd) -> I {
    match c {
        TplCmd::Pick => I::Stack,
        TplCmd::Manage => I::Gear,
    }
}

/// Run from outside the list (⌘K handles Pick itself: it stays open to choose).
pub fn run_cmd(app: App, c: TplCmd) {
    match c {
        TplCmd::Pick => open_picker(app),
        TplCmd::Manage => manage(app),
    }
}

/// Should ⌘K open in "choose a template"? (Read once when it opens.)
pub fn take_pick_request() -> bool {
    let p = *PICK_NEXT.peek();
    if p {
        *PICK_NEXT.write() = false;
    }
    p
}

/// Open ⌘K on "choose a template".
pub fn open_picker(app: App) {
    *PICK_NEXT.write() = true;
    app.open_palette();
}

/// Templates for what is typed in ⌘K: those it names (all of them while choosing one, with
/// nothing typed yet), in the user's order.
pub fn palette_matches(app: App, query: &str, picking: bool) -> Vec<u64> {
    let d = app.data.read();
    let q = query.trim();
    d.templates.iter().filter(|t| (picking && q.is_empty()) || t.matches(q)).map(|t| t.id).collect()
}

/// One template in ⌘K's list: what "Enter" will add.
#[component]
pub fn PaletteRow(id: u64) -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let h24 = app.h24();
    let Some(tp) = app.data.read().templates.iter().find(|x| x.id == id).cloned() else { return rsx! {} };
    let (cls, ic, cal) = cal_look(app, &tp);
    let when = if tp.all_day {
        if tp.days() > 1 { format!("{} · {}", t.all_day, days_label(lang, tp.days())) } else { t.all_day.to_string() }
    } else {
        let today = app.today();
        let (s, e, _) = tp.times(today, crate::platform::now());
        format!("{} – {}", crate::i18n::fmt_dt_time(s, h24), crate::i18n::fmt_dt_time(e, h24))
    };
    rsx! {
        span { class: "pal-ic tpl-pal-ic {cls}", Icon { i: cal_icon(ic), size: 15.0 } }
        span { class: "pal-main",
            span { class: "pal-verb", "{t.tpl_from}" }
            span { class: "pal-title", "{display_title(t, &tp)}" }
        }
        span { class: "pal-chips",
            span { class: "pchip", "{when}" }
            if !cal.is_empty() { span { class: "pchip", "#{cal}" } }
        }
        kbd { "↵" }
    }
}

// ---------- the "+" menu ----------

/// "From template ›" in the toolbar's "+" menu (nothing while there are no templates).
#[component]
pub fn PlusMenuTemplates(on_done: EventHandler<()>) -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let h24 = app.h24();
    let mut open = use_signal(|| false);
    let list = app.data.read().templates.clone();
    if list.is_empty() {
        return rsx! {};
    }
    let rows: Vec<(u64, String, String, crate::model::CalIcon, String)> = list
        .iter()
        .map(|tp| {
            let (cls, ic, _) = cal_look(app, tp);
            let side = if tp.all_day {
                t.all_day.to_string()
            } else {
                tp.start.map(|m| fmt_hm(m as i64, h24)).unwrap_or_else(|| fmt_duration(lang, tp.minutes as i64))
            };
            (tp.id, display_title(t, tp), cls, ic, side)
        })
        .collect();
    rsx! {
        div {
            class: if open() { "tpl-sub-wrap open" } else { "tpl-sub-wrap" },
            onmouseenter: move |_| open.set(true),
            onmouseleave: move |_| open.set(false),
            button {
                class: "menu-item",
                "aria-haspopup": "menu",
                "aria-expanded": "{open()}",
                // Hover opens it already: a click must not close it again (touch: a tap opens).
                onclick: move |_| open.set(true),
                span { class: "menu-ic", Icon { i: I::Stack, size: 15.0 } }
                span { class: "menu-label", "{t.tpl_from}" }
                span { class: "tpl-sub-chev", Icon { i: I::ChevronRight, size: 13.0 } }
            }
            if open() {
                div { class: "tpl-sub-pos",
                    div { class: "tpl-submenu", role: "menu",
                        for (id, label, cls, ic, side) in rows {
                            button {
                                key: "{id}",
                                class: "menu-item",
                                role: "menuitem",
                                onclick: move |_| {
                                    on_done.call(());
                                    use_template(app, id, None);
                                },
                                span { class: "menu-ic tpl-mic {cls}", Icon { i: cal_icon(ic), size: 14.0 } }
                                span { class: "menu-label tpl-mlabel", "{label}" }
                                span { class: "tpl-side", "{side}" }
                            }
                        }
                        div { class: "menu-sep" }
                        button {
                            class: "menu-item",
                            role: "menuitem",
                            onclick: move |_| {
                                on_done.call(());
                                manage(app);
                            },
                            span { class: "menu-ic", Icon { i: I::Gear, size: 14.0 } }
                            span { class: "menu-label", "{t.tpl_manage}" }
                        }
                    }
                }
            }
        }
    }
}

// ---------- Settings → Calendar → Templates ----------

/// Change template `id` as one undoable step.
fn change(app: App, id: u64, f: impl FnOnce(&mut Template)) {
    app.commit(|d| {
        if let Some(t) = d.templates.iter_mut().find(|t| t.id == id) {
            f(t);
        }
    });
}

/// Typing in a template's text field: the first keystroke is an undo step, the rest of the
/// word joins it (`first` = this field just got the focus).
fn typed(app: App, id: u64, first: bool, f: impl FnOnce(&mut Template)) {
    if first {
        change(app, id, f);
        return;
    }
    crate::state::user_changed();
    let mut data = app.data;
    let mut d = data.write();
    if let Some(t) = d.templates.iter_mut().find(|t| t.id == id) {
        f(t);
    }
}

/// Calendars a template can use: (id, colour class, name).
fn calendar_choices(d: &Data) -> Vec<(Id, String, String)> {
    d.calendars
        .iter()
        .filter(|c| templates::usable_calendar(d, c.id))
        .map(|c| (c.id, c.class(), crate::i18n::calendar_name(d.settings.lang, c)))
        .collect()
}

#[component]
pub fn TemplatesSection() -> Element {
    let app = use_app();
    let t = app.t();
    let list = app.data.read().templates.clone();
    let open = OPEN();
    let n = list.len();
    let full = n >= MAX_TEMPLATES;
    let limit_msg = t.tpl_limit.replace("{n}", &MAX_TEMPLATES.to_string());
    let rows: Vec<(usize, u64, Template)> = list.iter().cloned().enumerate().map(|(i, tp)| (i, tp.id, tp)).collect();
    let new_template = move |_: MouseEvent| {
        if app.data.peek().templates.len() >= MAX_TEMPLATES {
            return;
        }
        let id = templates::fresh_id(&app.data.peek().templates);
        let (minutes, reminder) = {
            let d = app.data.peek();
            (d.settings.default_minutes, d.settings.default_reminder)
        };
        let name = app.t().tpl_new.to_string();
        app.commit(|d| {
            let mut tp = Template { id, name, minutes, reminders: reminder.into_iter().collect(), ..Template::default() };
            tp.fix();
            d.templates.push(tp);
        });
        *FOCUS_NAME.write() = Some(id);
        *OPEN.write() = Some(id);
    };
    rsx! {
        div { class: "set-section-title", "{t.tpl_section}" }
        div { class: "set-card tpl-card", "data-sid": "templates",
            div { class: "tpl-intro",
                span { class: "srow-ic t-purple", Icon { i: I::Stack, size: 14.0 } }
                div { class: "tpl-intro-text", "{t.tap(t.tpl_desc, t.tpl_desc_tap)}" }
            }
            if list.is_empty() {
                div { class: "tpl-empty",
                    div { class: "tpl-empty-title", "{t.tpl_empty}" }
                    div { class: "tpl-empty-desc", "{t.tpl_empty_desc}" }
                }
            }
            div { class: "tpl-list",
                for (i, tid, tp) in rows {
                    TemplateRow { key: "{tid}", open: open == Some(tid), tp, i, n }
                }
            }
            div { class: "tpl-foot",
                button { class: "ghost-btn", disabled: full, onclick: new_template,
                    Icon { i: I::Plus, size: 14.0 }
                    "{t.tpl_new}"
                }
                if full {
                    span { class: "tpl-limit", "{limit_msg}" }
                }
            }
        }
    }
}

#[component]
fn TemplateRow(tp: Template, i: usize, n: usize, open: bool) -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let h24 = app.h24();
    let id = tp.id;
    let (cls, ic, cal) = cal_look(app, &tp);
    let sub = summary(lang, h24, &tp, &cal);
    let title = display_title(t, &tp);
    let toggle = move |_: MouseEvent| {
        let now_open = *OPEN.peek() == Some(id);
        *OPEN.write() = if now_open { None } else { Some(id) };
    };
    let delete = move |_: MouseEvent| {
        if *OPEN.peek() == Some(id) {
            *OPEN.write() = None;
        }
        // Round 17 — the template's line drops into a small trash can (src/ui/delete_fx.rs).
        crate::ui::delete_fx::trash_row(".tpl-row", Some(".tpl-line"));
        app.commit(|d| d.templates.retain(|t| t.id != id));
        let msg = app.t().tpl_deleted;
        app.notify(msg, true);
    };
    rsx! {
        div { class: if open { "tpl-row open" } else { "tpl-row" },
            div { class: "tpl-line",
                button { class: "tpl-main", onclick: toggle,
                    span { class: "swatch tpl-ic {cls}", Icon { i: cal_icon(ic), size: 13.0 } }
                    span { class: "tpl-text",
                        span { class: "tpl-name", "{title}" }
                        span { class: "tpl-sub", "{sub}" }
                    }
                }
                div { class: "tpl-ctl",
                    button {
                        class: if open { "icon-btn tpl-mini on" } else { "icon-btn tpl-mini" },
                        title: "{t.edit}",
                        "aria-expanded": "{open}",
                        onclick: toggle,
                        Icon { i: I::Pencil, size: 14.0 }
                    }
                    button {
                        class: "icon-btn tpl-mini",
                        title: "{t.tpl_move_up}",
                        disabled: i == 0,
                        onclick: move |_| app.commit(|d| { templates::move_by(&mut d.templates, id, -1); }),
                        Icon { i: I::ChevronUp, size: 14.0 }
                    }
                    button {
                        class: "icon-btn tpl-mini",
                        title: "{t.tpl_move_down}",
                        disabled: i + 1 >= n,
                        onclick: move |_| app.commit(|d| { templates::move_by(&mut d.templates, id, 1); }),
                        Icon { i: I::ChevronDown, size: 14.0 }
                    }
                    button { class: "icon-btn tpl-mini", title: "{t.delete}", onclick: delete, Icon { i: I::Trash, size: 14.0 } }
                }
            }
            if open {
                TemplateEditor { tp }
            }
        }
    }
}

#[component]
fn TemplateEditor(tp: Template) -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let id = tp.id;
    // Each text field: has it had its first keystroke since it got the focus?
    let mut fresh = use_signal(|| [true; 4]);
    let mut first = move |k: usize| {
        let f = fresh.peek()[k];
        if f {
            fresh.write()[k] = false;
        }
        f
    };
    let mut blurred = move |k: usize| fresh.write()[k] = true;
    let cals = calendar_choices(&app.data.read());
    let cur_cal = tp.calendar.filter(|c| cals.iter().any(|x| x.0 == *c));
    let mut lengths: Vec<u32> = LENGTHS.to_vec();
    if !tp.all_day && !lengths.contains(&tp.minutes) {
        lengths.push(tp.minutes);
        lengths.sort_unstable();
    }
    let rems = tp.reminders.clone();
    let start_time = tp.start.map(|m| NaiveTime::from_hms_opt(m as u32 / 60, m as u32 % 60, 0).unwrap_or_default());
    rsx! {
        div { class: "tpl-edit",
            label { class: "tpl-field",
                span { class: "tpl-label", "{t.tpl_name}" }
                input {
                    class: "set-input tpl-input",
                    r#type: "text",
                    autocomplete: "off",
                    maxlength: "120",
                    placeholder: "{t.tpl_name_ph}",
                    value: "{tp.name}",
                    onmounted: move |e: MountedEvent| {
                        if *FOCUS_NAME.peek() == Some(id) {
                            *FOCUS_NAME.write() = None;
                            spawn(async move {
                                let _ = e.data().set_focus(true).await;
                                document::eval("requestAnimationFrame(() => { const a = document.activeElement; if (a && a.select) a.select(); });");
                            });
                        }
                    },
                    onblur: move |_| blurred(0),
                    oninput: move |e| { let v = e.value(); typed(app, id, first(0), |t| t.name = v); },
                }
            }
            label { class: "tpl-field",
                span { class: "tpl-label", "{t.tpl_event_title}" }
                input {
                    class: "set-input tpl-input",
                    r#type: "text",
                    autocomplete: "off",
                    maxlength: "120",
                    placeholder: "{tp.label()}",
                    value: "{tp.title}",
                    onblur: move |_| blurred(1),
                    oninput: move |e| { let v = e.value(); typed(app, id, first(1), |t| t.title = v); },
                }
            }
            div { class: "tpl-field",
                span { class: "tpl-label", "{t.calendar}" }
                div { class: "select-wrap",
                    select {
                        onchange: move |e| {
                            let v = e.value().parse::<Id>().ok();
                            change(app, id, |t| t.calendar = v);
                        },
                        option { value: "", selected: cur_cal.is_none(), "{t.tpl_default_cal}" }
                        for (cid, _, cname) in cals {
                            option { key: "{cid}", value: "{cid}", selected: cur_cal == Some(cid), "{cname}" }
                        }
                    }
                    Icon { i: I::ChevronDown, size: 12.0 }
                }
            }
            div { class: "tpl-field",
                span { class: "tpl-label", "{t.all_day}" }
                button {
                    class: if tp.all_day { "switch on" } else { "switch" },
                    role: "switch",
                    "aria-checked": "{tp.all_day}",
                    onclick: move |_| change(app, id, |t| {
                        t.all_day = !t.all_day;
                        t.minutes = if t.all_day { 24 * 60 } else { 60 };
                        t.fix();
                    }),
                    span { class: "knob" }
                }
            }
            if !tp.all_day {
                div { class: "tpl-field",
                    span { class: "tpl-label", "{t.starts}" }
                    div { class: "tpl-inline",
                        div { class: "select-wrap",
                            select {
                                onchange: move |e| {
                                    let set = e.value() == "set";
                                    change(app, id, |t| t.start = if set { Some(t.start.unwrap_or(9 * 60)) } else { None });
                                },
                                option { value: "half", selected: tp.start.is_none(), "{t.tpl_next_half}" }
                                option { value: "set", selected: tp.start.is_some(), "{t.tpl_at_time}" }
                            }
                            Icon { i: I::ChevronDown, size: 12.0 }
                        }
                        if let Some(st) = start_time {
                            crate::ui::datetime::TimeField {
                                value: st,
                                on_commit: move |tm: NaiveTime| change(app, id, |t| t.start = Some((tm.hour() * 60 + tm.minute()) as u16)),
                            }
                        }
                    }
                }
            }
            div { class: "tpl-field",
                span { class: "tpl-label", "{t.tpl_length}" }
                div { class: "select-wrap",
                    if tp.all_day {
                        select {
                            onchange: move |e| {
                                let n: u32 = e.value().parse().unwrap_or(1);
                                change(app, id, |t| { t.minutes = n.max(1) * 24 * 60; t.fix(); });
                            },
                            for n in 1..=14u32 {
                                option { key: "{n}", value: "{n}", selected: tp.days() == n, "{days_label(lang, n)}" }
                            }
                        }
                    } else {
                        select {
                            onchange: move |e| {
                                let m: u32 = e.value().parse().unwrap_or(60);
                                change(app, id, |t| { t.minutes = m; t.fix(); });
                            },
                            for m in lengths {
                                option { key: "{m}", value: "{m}", selected: tp.minutes == m, "{fmt_duration(lang, m as i64)}" }
                            }
                        }
                    }
                    Icon { i: I::ChevronDown, size: 12.0 }
                }
            }
            div { class: "tpl-field top",
                span { class: "tpl-label", "{t.reminder}" }
                div { class: "rem-chips tpl-rems",
                    for r in rems.clone() {
                        span { key: "{r}", class: "rem-chip",
                            "{reminder_label(lang, Some(r))}"
                            button {
                                class: "rem-x",
                                title: "{t.remove}",
                                onclick: move |_| change(app, id, |t| t.reminders.retain(|x| *x != r)),
                                Icon { i: I::Close, size: 10.0 }
                            }
                        }
                    }
                    if rems.len() < crate::model::MAX_REMINDERS {
                        div { class: "select-wrap rem-add",
                            select {
                                key: "{rems.len()}-{rems.first().copied().unwrap_or(9999)}",
                                onchange: move |e| {
                                    let Ok(m) = e.value().parse::<u32>() else { return };
                                    change(app, id, |t| { t.reminders.push(m); t.fix(); });
                                },
                                option { value: "", selected: true, disabled: true, if rems.is_empty() { "{t.no_reminder}" } else { "+ {t.add_reminder}" } }
                                for m in REMINDERS.iter().flatten().copied().filter(|m| !rems.contains(m)) {
                                    option { value: "{m}", "{reminder_label(lang, Some(m))}" }
                                }
                            }
                            Icon { i: I::ChevronDown, size: 12.0 }
                        }
                    }
                }
            }
            div { class: "tpl-field",
                span { class: "tpl-label", "{t.priority}" }
                div { class: "select-wrap",
                    select {
                        onchange: move |e| {
                            let i: usize = e.value().parse().unwrap_or(0);
                            let p = Priority::ALL.get(i).copied().unwrap_or_default();
                            change(app, id, |t| t.priority = p);
                        },
                        for (pi, p) in Priority::ALL.iter().enumerate() {
                            option { key: "{pi}", value: "{pi}", selected: *p == tp.priority, "{priority_name(lang, *p)}" }
                        }
                    }
                    Icon { i: I::ChevronDown, size: 12.0 }
                }
            }
            label { class: "tpl-field",
                span { class: "tpl-label", "{t.location}" }
                input {
                    class: "set-input tpl-input",
                    r#type: "text",
                    autocomplete: "off",
                    value: "{tp.location}",
                    onblur: move |_| blurred(2),
                    oninput: move |e| { let v = e.value(); typed(app, id, first(2), |t| t.location = v); },
                }
            }
            label { class: "tpl-field top",
                span { class: "tpl-label", "{t.notes}" }
                textarea {
                    class: "set-input tpl-input tpl-notes",
                    rows: "2",
                    value: "{tp.notes}",
                    onblur: move |_| blurred(3),
                    oninput: move |e| { let v = e.value(); typed(app, id, first(3), |t| t.notes = v); },
                }
            }
            div { class: "tpl-edit-foot",
                button { class: "ghost-btn", onclick: move |_| use_template(app, id, None),
                    Icon { i: I::Plus, size: 14.0 }
                    "{t.tpl_use_now}"
                }
                span { class: "spacer" }
                button { class: "primary-btn small", onclick: move |_| *OPEN.write() = None, "{t.done}" }
            }
        }
    }
}
