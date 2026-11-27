//! Left sidebar: the Today card, mini month, next event, up next, tasks, calendars and the
//! widgets (see `widgets`).

use chrono::{Datelike, Duration, NaiveDate};
use dioxus::prelude::*;

use crate::cal::{self, add_months, month_grid, occurrences, weekdays};
use crate::i18n::{fmt_dt_time, fmt_duration, fmt_relative_day, month_name, wd_narrow};
use crate::model::{BlockSize, Id, Priority, Task, View};
use crate::parse;
use crate::state::{use_app, DragKind};
use crate::ui::icons::{cal_icon, Icon, I};
use crate::ui::keys::keys;
use crate::ui::widgets;

#[component]
pub fn Sidebar() -> Element {
    let app = use_app();
    let open = app.ui.read().sidebar;
    // Blocks in the order (and with the visibility and size) of the active look.
    let blocks: Vec<(&'static str, BlockSize)> = {
        let st = &app.data.read().settings;
        let look = st.active_look();
        look.blocks().into_iter().filter(|b| look.shows(b) && (st.tasks_enabled || *b != "tasks")).map(|b| (b, look.size(b))).collect()
    };
    // Large blocks take the free height; with one or two blocks and none large, the last one
    // does — a short sidebar still looks finished.
    let any_l = blocks.iter().any(|(_, s)| *s == BlockSize::L);
    let n = blocks.len();
    // With Next event in the sidebar, the Today card leaves what is on now / next to it.
    let has = |k: &str| blocks.iter().any(|(b, _)| *b == k);
    let next_shown = has("next");
    // Round 39 — Countdown counting down to the next event (none of your own set; it is in the
    // default sidebar now, where Next event was): the Today card leaves the next event to it and
    // shows only what is on now.
    let countdown_next = has("countdown") && app.data.read().settings.widgets.countdown.is_none();
    let hero_shown = next_shown || has("today");
    // Switching the to-do list on brings its block along (new looks start with Tasks off).
    let tasks_on = app.data.read().settings.tasks_enabled;
    let mut tasks_were = use_signal(|| tasks_on);
    if *tasks_were.peek() != tasks_on {
        tasks_were.set(tasks_on);
        if tasks_on {
            spawn(async move {
                let mut data = app.data;
                for l in data.write().settings.looks.iter_mut() {
                    l.set_shown("tasks", true);
                }
            });
        }
    }
    // Round 19 — behind the first-run setup: out of reach of Tab and screen readers.
    let setup = !app.data.read().settings.onboarded;
    rsx! {
        aside { class: if open { "sidebar glass" } else { "sidebar glass closed" }, inert: setup.then_some("true"),
            div { class: "sb-scroll",
                div { class: "brand",
                    onmousedown: move |_| crate::platform::drag_window(),
                    span { class: "brand-name", "Mono" }
                }
                for (i, (b, size)) in blocks.into_iter().enumerate() {
                    div {
                        key: "{b}",
                        class: "sbw b-{b} sz-{size.key()}",
                        class: if size == BlockSize::L || (!any_l && n <= 2 && i + 1 == n) { "grow" },
                        match b {
                            "today" => rsx! { div { class: "sb-block", TodayHero { focus: !next_shown, live_only: countdown_next } Tips {} } },
                            "month" => rsx! { MiniMonth {} },
                            "next" => rsx! { widgets::NextW { size } },
                            "upnext" => rsx! { UpNext { size, skip_hero: hero_shown } },
                            "tasks" => rsx! { Tasks {} },
                            "clock" => rsx! { widgets::ClockW { size } },
                            "focus" => rsx! { widgets::FocusW { size } },
                            "countdown" => rsx! { widgets::CountdownW { size } },
                            "progress" => rsx! { widgets::ProgressW { size } },
                            "moon" => rsx! { widgets::MoonW { size } },
                            "note" => rsx! { widgets::NoteW { size } },
                            "week" => rsx! { widgets::WeekW { size } },
                            // Round 17 — more widgets.
                            "free" => rsx! { widgets::FreeW { size } },
                            "templates" => rsx! { widgets::TemplatesW { size } },
                            "sounds" => rsx! { widgets::SoundsW { size } },
                            "holiday" => rsx! { widgets::HolidayW { size } },
                            _ => rsx! { CategoryFilter {} },
                        }
                    }
                }
            }
            SidebarFooter {}
        }
    }
}

/// Whether a sidebar section is folded away (kept in settings, outside undo).
fn folded(app: crate::state::App, key: &str) -> bool {
    app.data.read().settings.collapsed.iter().any(|k| k == key)
}

fn toggle_fold(app: crate::state::App, key: &'static str) {
    let mut data = app.data;
    let mut d = data.write();
    let c = &mut d.settings.collapsed;
    if let Some(i) = c.iter().position(|k| k == key) {
        c.remove(i);
    } else {
        c.push(key.to_string());
    }
}

/// The section title as a fold toggle: a chevron that turns, the label next to it.
#[component]
fn FoldTitle(key_name: &'static str, label: String, count: Option<usize>) -> Element {
    let app = use_app();
    let t = app.t();
    let shut = folded(app, key_name);
    rsx! {
        button {
            class: if shut { "fold-title shut" } else { "fold-title" },
            title: if shut { "{t.expand}" } else { "{t.collapse}" },
            onclick: move |_| toggle_fold(app, key_name),
            span { class: "fold-chev", Icon { i: I::ChevronDown, size: 12.0 } }
            span { "{label}" }
            if let Some(n) = count { if n > 0 { span { class: "count", "{n}" } } }
        }
    }
}

#[component]
fn SidebarFooter() -> Element {
    let app = use_app();
    let t = app.t();
    let settings_key = keys("⌘,");
    rsx! {
        div { class: "sb-foot",
            button {
                class: "sb-settings",
                onclick: move |_| app.with_ui(|u| u.settings = true),
                Icon { i: I::Gear, size: 16.0 }
                span { "{t.settings}" }
                kbd { "{settings_key}" }
            }
            // (Round 19: the widget and the key list stay off phones — style.css, "screens".)
            button {
                class: "icon-btn sb-widget",
                title: "{t.show_widget}",
                onclick: move |_| crate::desktop::open_widget(),
                Icon { i: I::Widget, size: 16.0 }
            }
            button {
                class: "icon-btn sb-keys",
                title: "{t.shortcuts}",
                onclick: move |_| app.with_ui(|u| u.help = true),
                Icon { i: I::Keyboard, size: 16.0 }
            }
        }
    }
}

#[component]
fn CategoryFilter() -> Element {
    let app = use_app();
    let t = app.t();
    let (hidden, focus, mine, others) = {
        let d = app.data.read();
        let lang = d.settings.lang;
        let row = |c: &crate::model::Calendar| {
            let feed = c.subscription.as_ref().map(|s| crate::subscribe::shown_error(s).is_some());
            (c.id, c.class(), crate::i18n::calendar_name(lang, c), c.icon, c.read_only, feed)
        };
        let mine: Vec<CalRow> = d.calendars.iter().filter(|c| !c.other).map(row).collect();
        let others: Vec<CalRow> = d.calendars.iter().filter(|c| c.other).map(row).collect();
        (d.settings.hidden_calendars.clone(), d.focus(), mine, others)
    };
    rsx! {
        div { class: "sb-section cat-filter",
            div { class: "sb-h",
                FoldTitle { key_name: "calendars", label: t.my_calendars.to_string(), count: None }
                span { class: "spacer" }
                if !hidden.is_empty() && focus.is_none() {
                    button {
                        class: "link-btn subtle sb-h-link",
                        onclick: move |_| { let mut d = app.data; d.write().settings.hidden_calendars.clear(); },
                        "{t.show_all}"
                    }
                }
                button {
                    class: "icon-btn tiny",
                    title: "{t.new_calendar}",
                    onclick: move |_| {
                        let id = app.add_calendar(String::new(), crate::model::CalIcon::Star);
                        app.with_ui(|u| u.new_cal = Some(id));
                        app.open_settings_tab(crate::ui::settings::TAB_CALENDARS);
                    },
                    Icon { i: I::Plus, size: 13.0 }
                }
            }
            div { class: if folded(app, "calendars") { "fold shut" } else { "fold" }, div { class: "fold-inner",
                CalList { rows: mine, hidden: hidden.clone(), focus }
            } }
        }
        div { class: "sb-section cat-filter other-cals",
            div { class: "sb-h",
                FoldTitle { key_name: "others", label: t.other_calendars.to_string(), count: None }
                span { class: "spacer" }
                // One "+" with a small menu (subscribe, import, open a link): three buttons
                // here left the title no room ("OTHER CALEND…").
                button {
                    class: "icon-btn tiny",
                    title: "{t.add_other}",
                    onclick: move |e: MouseEvent| {
                        let p = e.client_coordinates();
                        app.with_ui(|u| u.others_menu = if u.others_menu.is_some() { None } else { Some((p.x, p.y)) });
                    },
                    Icon { i: I::Plus, size: 13.0 }
                }
            }
            div { class: if folded(app, "others") { "fold shut" } else { "fold" }, div { class: "fold-inner",
                if others.is_empty() {
                    div { class: "sb-empty", "{t.other_empty}" }
                } else {
                    CalList { rows: others, hidden, focus }
                }
            } }
        }
    }
}

/// (id, colour class, name, icon, read-only, subscribed: Some(last refresh failed))
type CalRow = (Id, String, String, crate::model::CalIcon, bool, Option<bool>);

/// One group of calendars: click toggles visibility (⌥-click shows only it), ⋯ opens its menu.
#[component]
fn CalList(rows: Vec<CalRow>, hidden: Vec<Id>, focus: Option<Id>) -> Element {
    let app = use_app();
    let t = app.t();
    rsx! {
        div { class: "cf-list",
            for (id, cls, name, icon, ro, feed) in rows {
                {
                    let off = match focus { Some(f) => f != id, None => hidden.contains(&id) };
                    let focused = focus == Some(id);
                    rsx! {
                        div {
                            key: "{id}",
                            class: if off { "cf-item off {cls}" } else if focused { "cf-item focused {cls}" } else { "cf-item {cls}" },
                            button {
                                class: "cf-main",
                                title: "⌥ / Alt — {t.show_only}",
                                // ⌥-click: show only this calendar (again: show all).
                                onclick: move |e: MouseEvent| {
                                    if focus.is_some() {
                                        app.set_focus(if focused { None } else { Some(id) });
                                    } else if e.modifiers().alt() {
                                        app.solo_calendar(id);
                                    } else {
                                        app.toggle_calendar(id);
                                    }
                                },
                                span { class: "cf-check", Icon { i: I::Check, size: 11.0 } }
                                span { class: "cf-name", "{name}" }
                                match feed {
                                    // Subscribed: a link; it turns into a warning when the last refresh failed.
                                    Some(failed) => rsx! {
                                        span {
                                            class: if failed { "cf-ro cf-feed failed" } else { "cf-ro cf-feed" },
                                            title: if failed { "{feed_error(app, id)}" } else { "{t.sub_label}" },
                                            Icon { i: if failed { I::Info } else { I::Link }, size: 11.0 }
                                        }
                                    },
                                    None if ro => rsx! { span { class: "cf-ro", title: "{t.read_only}", Icon { i: I::Eye, size: 11.0 } } },
                                    None => rsx! {},
                                }
                                span { class: "cf-ic", Icon { i: cal_icon(icon), size: 12.0 } }
                            }
                            button {
                                class: "cf-more",
                                title: "{t.cal_settings}",
                                onclick: move |e: MouseEvent| {
                                    let p = e.client_coordinates();
                                    app.with_ui(|u| u.cal_menu = Some((id, p.x, p.y)));
                                },
                                svg { class: "icon", width: "14", height: "14", view_box: "0 0 24 24", fill: "currentColor",
                                    circle { cx: "6", cy: "12", r: "1.6" } circle { cx: "12", cy: "12", r: "1.6" } circle { cx: "18", cy: "12", r: "1.6" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Why a subscribed calendar's last refresh failed (for a tooltip).
fn feed_error(app: crate::state::App, id: Id) -> String {
    let d = app.data.peek();
    let lang = d.settings.lang;
    d.calendar(id).and_then(|c| c.subscription.as_ref()).and_then(|s| crate::subscribe::status(lang, s, crate::subscribe::utc_now()).1).unwrap_or_default()
}

#[component]
fn MiniMonth() -> Element {
    let app = use_app();
    let anchor = app.ui.read().anchor;
    let view = app.ui.read().view;
    let mut shown = use_signal(|| cal::first_of_month(anchor));
    // Follow the main calendar when it navigates.
    let mut last_anchor = use_signal(|| anchor);
    if *last_anchor.peek() != anchor {
        last_anchor.set(anchor);
        shown.set(cal::first_of_month(anchor));
    }
    let base = *shown.read();
    let lang = app.lang();
    let monday = app.monday();
    let today = app.today();
    let grid = month_grid(base, monday);
    let busy: std::collections::HashSet<NaiveDate> = {
        let data = app.data.read();
        occurrences(&data, grid[0], grid[41] + Duration::days(1)).iter().map(|o| o.start.date()).collect()
    };
    let visible = app.visible_days();
    let in_range = |d: &NaiveDate| view.is_grid() && visible.contains(d);

    rsx! {
        div { class: "mini",
            div { class: "mini-head",
                button {
                    class: if folded(app, "month") { "fold-title mini-title shut" } else { "fold-title mini-title" },
                    title: if folded(app, "month") { "{app.t().expand}" } else { "{app.t().collapse}" },
                    onclick: move |_| toggle_fold(app, "month"),
                    span { class: "fold-chev", Icon { i: I::ChevronDown, size: 12.0 } }
                    span { "{month_name(lang, base.month())} " span { class: "mini-year", "{base.year()}" } }
                }
                div { class: "mini-nav",
                    button { class: "icon-btn sm", onclick: move |_| { let b = *shown.peek(); shown.set(add_months(b, -1)); }, Icon { i: I::ChevronLeft, size: 14.0 } }
                    button { class: "icon-btn sm", onclick: move |_| { let b = *shown.peek(); shown.set(add_months(b, 1)); }, Icon { i: I::ChevronRight, size: 14.0 } }
                }
            }
            div { class: if folded(app, "month") { "fold shut" } else { "fold" }, div { class: "fold-inner",
            div { class: "mini-grid",
                for wd in weekdays(monday) { span { class: "mini-wd", "{wd_narrow(lang, wd)}" } }
                for d in grid {
                    button {
                        key: "{d}",
                        class: "mini-day",
                        class: if d.month() != base.month() { "out" },
                        class: if d == today { "today" },
                        class: if d == anchor { "anchor" },
                        class: if in_range(&d) { "range" },
                        class: if busy.contains(&d) { "busy" },
                        onclick: move |_| {
                            let v = app.ui.peek().view;
                            let v = if v == View::Year { View::Day } else { v };
                            app.go(d, v);
                        },
                        "{d.day()}"
                    }
                }
            }
            } }
        }
    }
}

/// The personal header: greeting, today's date, what is left, and (unless the Next event
/// block is there to show it) what is on now / next.
#[component]
fn TodayHero(#[props(default = true)] focus: bool, #[props(default)] live_only: bool) -> Element {
    let show_focus = focus;
    let app = use_app();
    let now = *app.now.read();
    let today = now.date();
    let t = app.t();
    let lang = app.lang();
    let h24 = app.h24();
    let (name, total, left, tasks_due, focus) = {
        let data = app.data.read();
        let occs = occurrences(&data, today, today + Duration::days(1));
        let total = occs.len();
        let left = occs.iter().filter(|o| o.all_day || o.end > now).count();
        let tasks_due = if data.settings.tasks_enabled {
            data.tasks.iter().filter(|t| !t.done && t.due.map(|d| d <= today).unwrap_or(false)).count()
        } else {
            0
        };
        // What is on right now, else what comes next today.
        let live = occs.iter().filter(|o| !o.all_day && o.start <= now && o.end > now).max_by_key(|o| o.start);
        let next = occs.iter().filter(|o| !live_only && !o.all_day && o.start > now).min_by_key(|o| o.start);
        let focus = live.map(|o| (o, true)).or(next.map(|o| (o, false))).and_then(|(o, is_live)| {
            let e = data.event(o.id)?;
            let title = if e.title.trim().is_empty() { t.new_event.to_string() } else { e.title.clone() };
            let label = if is_live {
                format!("{} · {}", t.now, t.until_time.replace("{t}", &fmt_dt_time(o.end, h24)))
            } else {
                let mins = (o.start - now).num_minutes().max(0);
                if mins == 0 {
                    t.starting_now.to_string()
                } else if mins < 60 {
                    t.starts_in.replace("{n}", &mins.to_string())
                } else {
                    fmt_dt_time(o.start, h24)
                }
            };
            Some((o.id, o.date, o.start, title, label, data.cal_class(e.calendar), is_live))
        });
        (data.settings.name.trim().to_string(), total, left, tasks_due, focus)
    };
    // Today's events, as the day view counts them; while some are over, how many are to come.
    let count_line = {
        let n = format!("{total} {}", crate::i18n::events_word(lang, total));
        if left > 0 && left < total { format!("{n} · {}", t.n_left.replace("{n}", &left.to_string())) } else { n }
    };
    let greet = {
        use chrono::Timelike;
        match now.hour() {
            5..=11 => t.greet_morning,
            12..=17 => t.greet_afternoon,
            18..=22 => t.greet_evening,
            _ => t.greet_night,
        }
    };
    // World clock: local time in the user's cities.
    let world: Vec<(String, String)> = {
        let zones = app.data.read().settings.world_clock.clone();
        zones
            .iter()
            .filter_map(|z| {
                let off = crate::platform::offset_from_clock(z)?;
                Some((crate::ui::settings::city_of(z), fmt_dt_time(now + Duration::minutes(off), h24)))
            })
            .collect()
    };
    let greeting = if name.is_empty() { greet.to_string() } else { format!("{greet}, {name}") };
    let date_line = format!("{}, {}", crate::i18n::wd_full(lang, chrono::Datelike::weekday(&today)), crate::i18n::fmt_day_month(lang, today));
    // (Round 34: under a finger, no key after its name.)
    let tip_today = if crate::platform::touch_only() { t.go_today.to_string() } else { format!("{}  T", t.go_today) };
    rsx! {
        div { class: "hero",
            button { class: "hero-top", title: "{tip_today}", onclick: move |_| app.go_today(),
                span { class: "hero-greet", "{greeting}" }
                span { class: "hero-date", "{date_line}" }
            }
            if !world.is_empty() {
                div { class: "hero-world",
                    for (city, time) in world.clone() {
                        span { key: "{city}", class: "hero-city", span { class: "hc-name", "{city}" } span { class: "hc-time", "{time}" } }
                    }
                }
            }
            div { class: "hero-chips",
                span { class: "hero-chip", Icon { i: I::Calendar, size: 13.0 } "{count_line}" }
                if tasks_due > 0 {
                    span { class: "hero-chip", Icon { i: I::Check, size: 13.0 } "{t.tasks}: {tasks_due}" }
                }
            }
            if !show_focus {
            } else if let Some((id, date, at, title, label, cls, is_live)) = focus {
                button {
                    class: if is_live { "hero-focus live {cls}" } else { "hero-focus {cls}" },
                    onclick: move |_| {
                        app.go_today();
                        app.select(id, date);
                        app.reveal_time(at);
                    },
                    span { class: "hero-focus-label", if is_live { span { class: "live-dot" } } "{label}" }
                    span { class: "hero-focus-title", "{title}" }
                }
            } else if !live_only {
                div { class: "hero-free", "{t.nothing_else_today}" }
            }
        }
    }
}

/// "Getting started": a short list of what Mono can do, until dismissed.
#[component]
fn Tips() -> Element {
    let app = use_app();
    let t = app.t();
    if app.data.read().settings.tips_done {
        return rsx! {};
    }
    let mut tips: Vec<(I, &str)> = vec![
        (I::Search, t.tap(t.tip_quick, t.tip_quick_tap)),
        (I::Plus, t.tap(t.tip_drag_create, t.tip_drag_create_tap)),
        (I::Check, t.tap(t.tip_drop_task, t.tip_drop_task_tap)),
        (I::Calendar, t.tip_cals),
        (I::Upload, t.tap(t.tip_import, t.tip_import_tap)),
    ];
    if !app.data.read().settings.tasks_enabled {
        tips.retain(|(i, _)| !matches!(i, I::Check));
    }
    rsx! {
        div { class: "tips",
            div { class: "tips-h", Icon { i: I::Sparkle, size: 14.0 } "{t.tips_title}" }
            for (i, (ic, text)) in tips.into_iter().enumerate() {
                div { key: "{i}", class: "gs-tip", span { class: "tip-ic", Icon { i: ic, size: 13.0 } } span { "{keys(text)}" } }
            }
            button {
                class: "tips-done",
                onclick: move |_| { let mut d = app.data; d.write().settings.tips_done = true; },
                "{t.got_it}"
            }
        }
    }
}

/// The events after the one the Today card / Next event shows (`skip_hero`: one of them is
/// in the sidebar).
#[component]
fn UpNext(#[props(default)] size: BlockSize, #[props(default = true)] skip_hero: bool) -> Element {
    let app = use_app();
    let now = *app.now.read();
    let today = now.date();
    let h24 = app.h24();
    let t = app.t();
    // The header above already shows what is on now / next: list what follows.
    let items: Vec<(Id, NaiveDate, chrono::NaiveDateTime, String, String, String)> = {
        let data = app.data.read();
        // The header shows the next event of today only when nothing is on right now.
        let todays = occurrences(&data, today, today + Duration::days(1));
        let live = todays.iter().any(|o| !o.all_day && o.start <= now && o.end > now);
        let hero_shows_next = skip_hero && !live && todays.iter().any(|o| !o.all_day && o.start > now);
        occurrences(&data, today, today + Duration::days(if size == BlockSize::L { 7 } else { 3 }))
            .into_iter()
            .filter(|o| !o.all_day && o.start > now)
            .skip(hero_shows_next as usize)
            .take(match size { BlockSize::S => 2, BlockSize::M => 3, BlockSize::L => 7 })
            .filter_map(|o| {
                let e = data.event(o.id)?;
                let when = if o.start.date() == today {
                    fmt_dt_time(o.start, h24)
                } else {
                    format!("{} {}", fmt_relative_day(data.settings.lang, o.start.date(), today), fmt_dt_time(o.start, h24))
                };
                let title = if e.title.is_empty() { t.new_event.to_string() } else { e.title.clone() };
                Some((o.id, o.date, o.start, when, title, data.cal_class(e.calendar)))
            })
            .collect()
    };
    if items.is_empty() {
        return rsx! {};
    }
    rsx! {
        div { class: "sb-section upnext",
            div { class: "sb-h", FoldTitle { key_name: "upnext", label: t.up_next.to_string(), count: None } }
            div { class: if folded(app, "upnext") { "fold shut" } else { "fold" }, div { class: "fold-inner",
            for (i, (id, date, at, when, title, cls)) in items.into_iter().enumerate() {
                button {
                    key: "{i}",
                    class: "un-item {cls}",
                    onclick: move |_| {
                        let v = app.ui.peek().view;
                        let v = if v == View::Year { View::Week } else { v };
                        app.go(date, v);
                        app.select(id, date);
                        app.reveal_time(at);
                    },
                    span { class: "un-dot" }
                    span { class: "un-title", "{title}" }
                    span { class: "un-time", "{when}" }
                }
            }
            } }
        }
    }
}

#[component]
fn Tasks() -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let today = app.today();
    let mut draft = use_signal(String::new);
    let show_done = app.ui.read().show_done;

    let (open, done): (Vec<Task>, Vec<Task>) = {
        let data = app.data.read();
        data.tasks.iter().cloned().partition(|t| !t.done)
    };
    let mut overdue = vec![];
    let mut today_l = vec![];
    let mut upcoming = vec![];
    let mut someday = vec![];
    for task in open {
        match task.due {
            Some(d) if d < today => overdue.push(task),
            Some(d) if d == today => today_l.push(task),
            Some(_) => upcoming.push(task),
            None => someday.push(task),
        }
    }
    upcoming.sort_by_key(|t| t.due);
    for g in [&mut overdue, &mut today_l, &mut upcoming, &mut someday] {
        // Stable: keeps date order, lifts important tasks to the top.
        g.sort_by(|a, b| b.priority.cmp(&a.priority));
    }
    let mut done = done;
    done.sort_by(|a, b| b.completed_at.cmp(&a.completed_at));
    let open_count = overdue.len() + today_l.len() + upcoming.len() + someday.len();
    let done_count = done.len();

    let mut add = move || {
        let text = draft.peek().trim().to_string();
        if text.is_empty() {
            return;
        }
        let today = app.today();
        let p = parse::parse(&text, today);
        let title = crate::ui::palette::capitalize(if p.title.trim().is_empty() { &text } else { &p.title });
        let mins = p.duration_min.unwrap_or(60).max(5);
        let now = *app.now.peek();
        let mut new_id = 0;
        app.commit(|d| {
            let id = d.new_id();
            new_id = id;
            d.tasks.push(Task {
                id,
                title,
                notes: String::new(),
                done: false,
                due: p.date,
                minutes: mins,
                created: now,
                completed_at: None,
                priority: p.priority,
            });
        });
        draft.set(String::new());
        app.sound(crate::sound::Sound::Create);
        app.mark_born(new_id);
    };

    let groups: Vec<(&'static str, Vec<Task>)> = vec![
        (t.overdue, overdue),
        (t.today, today_l),
        (t.upcoming, upcoming),
        (t.no_date, someday),
    ];

    rsx! {
        div { class: "sb-section tasks",
            div { class: "sb-h",
                FoldTitle { key_name: "tasks", label: t.tasks.to_string(), count: Some(open_count) }
            }
            div { class: if folded(app, "tasks") { "fold shut" } else { "fold" }, div { class: "fold-inner",
            div { class: "task-add",
                Icon { i: I::Plus, size: 15.0 }
                input {
                    r#type: "text",
                    placeholder: "{t.add_task}",
                    value: "{draft}",
                    oninput: move |e| draft.set(e.value()),
                    onkeydown: move |e: KeyboardEvent| {
                        if e.key() == Key::Enter { add(); }
                    },
                }
            }
            if open_count == 0 {
                div { class: "sb-empty calm", "{t.no_tasks}" }
            }
            for (label, list) in groups {
                if !list.is_empty() {
                    div { key: "{label}", class: "task-group",
                        div { class: "tg-label", "{label}" }
                        for task in list {
                            TaskRow { key: "{task.id}", task: task.clone(), lang }
                        }
                    }
                }
            }
            if done_count > 0 {
                div { class: "task-group done-group",
                    div { class: "done-head",
                        button {
                            class: "link-btn",
                            onclick: move |_| app.with_ui(|u| u.show_done = !u.show_done),
                            span { class: if show_done { "chev open" } else { "chev" }, Icon { i: I::ChevronRight, size: 12.0 } }
                            "{t.completed} · {done_count}"
                        }
                        if show_done {
                            button {
                                class: "link-btn subtle",
                                onclick: move |_| {
                                    // Round 17: the completed rows crumble as they go.
                                    crate::ui::delete_fx::crumble(".done-group .task[data-task]");
                                    app.commit(|d| {
                                        let ids: Vec<_> = d.tasks.iter().filter(|t| t.done).map(|t| t.id).collect();
                                        for id in ids { d.remove_task(id); }
                                    });
                                },
                                "{t.clear}"
                            }
                        }
                    }
                    if show_done {
                        for task in done {
                            TaskRow { key: "{task.id}", task: task.clone(), lang }
                        }
                    }
                }
            }
            div { class: "sb-hint", "{t.tap(t.drag_hint, t.drag_hint_tap)}" }
            } }
        }
    }
}

#[component]
fn TaskRow(task: Task, lang: crate::model::Lang) -> Element {
    let app = use_app();
    let today = app.today();
    let h24 = app.h24();
    let mut editing = use_signal(|| false);
    let mut text = use_signal(|| task.title.clone());
    let id = task.id;
    let scheduled = app.data.read().event_for_task(id).map(|e| (e.start, e.all_day));
    let dragging = use_memo(move || {
        app.drag
            .read()
            .as_ref()
            .map(|d| d.active && matches!(&d.kind, DragKind::Task { task, .. } if *task == id))
            .unwrap_or(false)
    });
    let dragging = dragging();
    let meta = match (scheduled, task.due) {
        (Some((s, false)), _) => Some(format!("{} · {}", fmt_relative_day(lang, s.date(), today), fmt_dt_time(s, h24))),
        (Some((s, true)), _) => Some(fmt_relative_day(lang, s.date(), today)),
        (None, Some(d)) => Some(fmt_relative_day(lang, d, today)),
        _ => None,
    };
    let overdue = !task.done && scheduled.is_none() && task.due.map(|d| d < today).unwrap_or(false);
    let est = fmt_duration(lang, task.minutes as i64);
    let title = task.title.clone();
    let minutes = task.minutes;
    let prio = task.priority;
    let done = task.done;
    // Completing plays its animation first, then the task moves to "Completed".
    let mut completing = use_signal(|| false);
    let born = use_memo(move || app.ui.read().born == Some(id))();

    let mut commit_edit = move || {
        let v = text.peek().trim().to_string();
        editing.set(false);
        if !v.is_empty() {
            app.commit(|d| {
                if let Some(t) = d.task_mut(id) {
                    t.title = v.clone();
                }
                for e in d.events.iter_mut().filter(|e| e.task == Some(id)) {
                    e.title = v.clone();
                }
            });
        }
    };

    rsx! {
        div {
            class: "task",
            class: if task.done { "done" },
            class: if dragging { "lifting" },
            class: if completing() { "completing" },
            class: if born { "born" },
            // Round 17 — what crumbles when it is deleted (src/ui/delete_fx.rs).
            "data-task": "{id}",
            onpointerdown: move |e: PointerEvent| {
                if *editing.peek() { return; }
                if e.trigger_button() != Some(dioxus::html::input_data::MouseButton::Primary) { return; }
                let p = e.client_coordinates();
                let title = app.data.peek().task(id).map(|t| t.title.clone()).unwrap_or_default();
                app.begin_drag_by(DragKind::Task { task: id, title, minutes }, (p.x, p.y), e.data().pointer_type() == "touch");
            },
            button {
                class: if task.done || completing() { "check on {prio.class()}" } else { "check {prio.class()}" },
                onpointerdown: move |e: PointerEvent| e.stop_propagation(),
                onclick: move |_| {
                    if done {
                        app.toggle_task(id);
                    } else if !*completing.peek() {
                        completing.set(true);
                        app.sound(crate::sound::Sound::Complete);
                        dioxus::core::spawn_forever(async move {
                            crate::platform::sleep_ms(640).await;
                            if app.complete_task_quiet(id) {
                                let msg = app.t().completed;
                                app.notify(msg, true);
                            }
                        });
                    }
                },
                svg { view_box: "0 0 24 24", path { d: "M6 12.5l4 4L18 8" } }
            }
            div { class: "task-body",
                if editing() {
                    input {
                        class: "task-edit",
                        value: "{text}",
                        onmounted: move |e: MountedEvent| { spawn(async move { let _ = e.data().set_focus(true).await; }); },
                        oninput: move |e| text.set(e.value()),
                        onpointerdown: move |e: PointerEvent| e.stop_propagation(),
                        onkeydown: move |e: KeyboardEvent| {
                            if e.key() == Key::Enter { commit_edit(); }
                        },
                        onblur: move |_| commit_edit(),
                    }
                } else {
                    div {
                        class: "task-title",
                        ondoubleclick: move |_| { text.set(app.data.peek().task(id).map(|t| t.title.clone()).unwrap_or_default()); editing.set(true); },
                        "{title}"
                    }
                }
                div { class: "task-meta",
                    if let Some(m) = meta {
                        span { class: if overdue { "due overdue" } else if scheduled.is_some() { "due scheduled" } else { "due" },
                            if scheduled.is_some() { Icon { i: I::Calendar, size: 11.0 } }
                            "{m}"
                        }
                    }
                    span { class: "est", "{est}" }
                }
            }
            div { class: "task-tools",
                button {
                    class: "task-flag {prio.class()}",
                    title: "{crate::i18n::priority_name(lang, prio)}",
                    onpointerdown: move |e: PointerEvent| e.stop_propagation(),
                    onclick: move |_| {
                        let next = match prio {
                            Priority::None => Priority::Low,
                            Priority::Low => Priority::Medium,
                            Priority::Medium => Priority::High,
                            Priority::High => Priority::None,
                        };
                        app.commit(|d| {
                            if let Some(t) = d.task_mut(id) { t.priority = next; }
                            for e in d.events.iter_mut().filter(|e| e.task == Some(id)) { e.priority = next; }
                        });
                    },
                    Icon { i: I::Flag, size: 12.0 }
                }
                button {
                    class: "task-x",
                    onpointerdown: move |e: PointerEvent| e.stop_propagation(),
                    onclick: move |_| {
                        app.sound(crate::sound::Sound::Delete);
                        crate::ui::delete_fx::crumble_task(id);
                        app.commit(|d| d.remove_task(id));
                        let msg = app.t().deleted;
                        app.notify(msg, true);
                    },
                    Icon { i: I::Close, size: 12.0 }
                }
            }
        }
    }
}
