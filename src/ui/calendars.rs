//! Calendars as projects: the ⋯ menu of a calendar in the sidebar and the scope switcher in
//! the toolbar ("All calendars" or one calendar on its own, like a project).

use dioxus::prelude::*;

use crate::i18n::calendar_name;
use crate::model::{Id, CAL_COLORS};
use crate::state::use_app;
use crate::ui::icons::{cal_icon, Icon, I};

/// The ⋯ menu of one calendar (opened from the sidebar).
#[component]
pub fn CalMenu() -> Element {
    let app = use_app();
    let Some((id, x, y)) = app.ui.read().cal_menu else {
        return rsx! {};
    };
    let t = app.t();
    let (cal, name, focused, count) = {
        let d = app.data.read();
        let Some(c) = d.calendar(id).cloned() else {
            return rsx! {};
        };
        let name = calendar_name(d.settings.lang, &c);
        let count = d.events.iter().filter(|e| e.calendar == id).count();
        (c, name, d.focus() == Some(id), count)
    };
    let close = move || app.with_ui(|u| u.cal_menu = None);
    let count_label = t.events_count.replace("{n}", &count.to_string());
    let cls = cal.class();
    // Subscribed by link: how the last refresh went, and whether one is running now.
    let feed = cal.subscription.as_ref().map(|s| crate::subscribe::status(app.lang(), s, crate::subscribe::utc_now()));
    let refreshing = app.ui.read().feeds_busy.contains(&id);
    // Keep the whole menu on screen (it is taller with the subscription lines).
    let room = if feed.is_some() { 480 } else { 380 };
    rsx! {
        div { class: "menu-scrim", onclick: move |_| close() }
        div {
            class: "cal-menu {cls}",
            style: "left: min({x}px, calc(100vw - 268px)); top: min({y}px, calc(var(--vvh, 100vh) - {room}px));",
            div { class: "cal-menu-head",
                span { class: "swatch big {cls}", Icon { i: cal_icon(cal.icon), size: 14.0 } }
                div { class: "cal-menu-title",
                    span { class: "cal-menu-name", "{name}" }
                    span { class: "cal-menu-sub",
                        "{count_label}"
                        if feed.is_some() { " · {t.sub_label}" } else if cal.read_only { " · {t.read_only}" }
                    }
                }
            }
            if let Some((updated, error)) = feed.clone() {
                div { class: if error.is_some() { "cal-menu-feed failed" } else { "cal-menu-feed" },
                    span { "{updated}" }
                    if let Some(e) = &error { span { class: "cal-menu-feed-err", "{e}" } }
                }
                button {
                    class: "menu-item",
                    disabled: refreshing,
                    // The menu stays open: the line above shows the result as well.
                    onclick: move |_| crate::subscribe::refresh(app, id, crate::subscribe::Report::All),
                    span { class: if refreshing { "menu-ic spin-ic on" } else { "menu-ic spin-ic" }, Icon { i: I::Refresh, size: 15.0 } }
                    span { class: "menu-label", if refreshing { "{t.sub_refreshing}" } else { "{t.sub_refresh}" } }
                }
                div { class: "menu-sep" }
            }
            button {
                class: "menu-item",
                onclick: move |_| { close(); app.set_focus(if focused { None } else { Some(id) }); },
                span { class: "menu-ic", Icon { i: if focused { I::Calendar } else { I::Target }, size: 15.0 } }
                span { class: "menu-label",
                    if focused { "{t.exit_focus}" } else { "{t.focus_on}" }
                }
            }
            button {
                class: "menu-item",
                onclick: move |_| { close(); app.set_focus(None); app.solo_calendar(id); },
                span { class: "menu-ic", Icon { i: I::Eye, size: 15.0 } }
                span { class: "menu-label", "{t.show_only}" }
            }
            div { class: "menu-sep" }
            div { class: "cal-menu-colors",
                for slot in 0..CAL_COLORS {
                    button {
                        class: if slot == cal.color { "cal-color on cc-{slot}" } else { "cal-color cc-{slot}" },
                        title: "{t.color}",
                        onclick: move |_| app.commit(|d| if let Some(c) = d.calendar_mut(id) { c.color = slot; }),
                    }
                }
            }
            div { class: "menu-sep" }
            button {
                class: "menu-item",
                onclick: move |_| { close(); app.with_ui(|u| u.share_cal = Some(id)); },
                span { class: "menu-ic", Icon { i: I::Upload, size: 15.0 } }
                span { class: "menu-label", "{t.share}…" }
            }
            button {
                class: "menu-item",
                onclick: move |_| {
                    close();
                    app.with_ui(|u| u.cal_open = Some(id));
                    app.open_settings_tab(crate::ui::settings::TAB_CALENDARS);
                },
                span { class: "menu-ic", Icon { i: I::Gear, size: 15.0 } }
                span { class: "menu-label", "{t.cal_settings}" }
            }
            // A subscribed calendar is rewritten from its link: making it editable would lose edits.
            if cal.read_only && !crate::holiday_cal::is_holidays(&cal) && feed.is_none() {
                button {
                    class: "menu-item",
                    onclick: move |_| { close(); app.commit(|d| if let Some(c) = d.calendar_mut(id) { c.read_only = false; }); },
                    span { class: "menu-ic", Icon { i: I::Pencil, size: 15.0 } }
                    span { class: "menu-label", "{t.make_editable}" }
                }
            }
        }
    }
}

/// The "+" beside "Other calendars": subscribe by link, import a file, open a shared link.
#[component]
pub fn OthersMenu() -> Element {
    let app = use_app();
    let Some((x, y)) = app.ui.read().others_menu else {
        return rsx! {};
    };
    let t = app.t();
    let close = move || app.with_ui(|u| u.others_menu = None);
    // Opens up and to the left from the "+" (at the sidebar's right edge): the section sits
    // low in the sidebar, so a menu hanging down would be pushed back over the button.
    let (left, above) = (x - 236.0, y - 14.0);
    rsx! {
        div { class: "menu-scrim", onclick: move |_| close() }
        div {
            class: "cal-menu others-menu",
            style: "left: clamp(12px, {left}px, calc(100vw - 264px)); bottom: calc(var(--vvh, 100vh) - max({above}px, 140px));",
            button {
                class: "menu-item",
                onclick: move |_| { close(); crate::ui::subscribe_sheet::open(app, ""); },
                span { class: "menu-ic", Icon { i: I::Link, size: 15.0 } }
                span { class: "menu-label", "{t.subscribe_link}" }
            }
            button {
                class: "menu-item",
                onclick: move |_| { close(); app.open_import_as(Some(crate::state::ImportMode::Calendar), vec![]); },
                span { class: "menu-ic", Icon { i: I::Upload, size: 15.0 } }
                span { class: "menu-label", "{t.import_cal}…" }
            }
            button {
                class: "menu-item",
                onclick: move |_| { close(); app.with_ui(|u| u.incoming = Some(None)); },
                span { class: "menu-ic", Icon { i: I::Eye, size: 15.0 } }
                span { class: "menu-label", "{t.open_shared}" }
            }
        }
    }
}

/// Toolbar pill: which calendars are on screen. "All calendars", or one calendar as a project.
#[component]
pub fn ScopeSwitcher() -> Element {
    let app = use_app();
    let t = app.t();
    let mut open = use_signal(|| false);
    let (focus, cals) = {
        let d = app.data.read();
        let lang = d.settings.lang;
        let cals: Vec<(Id, String, String, crate::model::CalIcon, bool)> =
            d.calendars.iter().map(|c| (c.id, c.class(), calendar_name(lang, c), c.icon, c.read_only)).collect();
        (d.focus(), cals)
    };
    let current = focus.and_then(|f| cals.iter().find(|c| c.0 == f).map(|c| (c.0, c.1.clone(), c.2.clone(), c.3)));
    rsx! {
        div { class: "scope-wrap",
            button {
                class: match &current {
                    Some((_, cls, _, _)) => format!("scope-btn focused {cls}"),
                    None => "scope-btn".to_string(),
                },
                title: match &current { Some((_, _, name, _)) => name.clone(), None => t.all_calendars.to_string() },
                onclick: move |_| open.set(!open()),
                match &current {
                    Some((_, cls, name, ic)) => rsx! {
                        span { class: "swatch {cls}", Icon { i: cal_icon(*ic), size: 11.0 } }
                        span { class: "scope-name", "{name}" }
                    },
                    // "All calendars" needs no words in the toolbar: the stacked squares say it.
                    None => rsx! {
                        span { class: "scope-stack", span {} span {} span {} }
                    },
                }
                Icon { i: I::ChevronDown, size: 12.0 }
            }
            if open() {
                div { class: "menu-scrim", onclick: move |_| open.set(false) }
                div { class: "plus-menu scope-menu glass",
                    button {
                        class: if focus.is_none() { "menu-item on" } else { "menu-item" },
                        onclick: move |_| { open.set(false); app.set_focus(None); },
                        span { class: "menu-ic", span { class: "scope-stack", span {} span {} span {} } }
                        span { class: "menu-label", "{t.all_calendars}" }
                        if focus.is_none() { Icon { i: I::Check, size: 14.0 } }
                    }
                    div { class: "menu-sep" }
                    for (id, cls, name, ic, ro) in cals {
                        button {
                            key: "{id}",
                            class: if focus == Some(id) { "menu-item on" } else { "menu-item" },
                            onclick: move |_| { open.set(false); app.set_focus(Some(id)); },
                            span { class: "swatch {cls}", Icon { i: cal_icon(ic), size: 11.0 } }
                            span { class: "menu-label", "{name}" }
                            // Shared with you (read-only): tells it apart from your own copy.
                            if ro { span { class: "menu-ro", title: "{t.read_only}", Icon { i: I::Eye, size: 12.0 } } }
                            if focus == Some(id) { Icon { i: I::Check, size: 14.0 } }
                        }
                    }
                }
            }
        }
    }
}
