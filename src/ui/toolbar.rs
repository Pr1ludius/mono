use chrono::{Datelike, Duration};
use dioxus::prelude::*;

use crate::cal::{iso_week, start_of_week};
use crate::i18n::{fmt_day_month, month_name, month_short, view_name, wd_full};
use crate::model::View;
use crate::state::{use_app, ImportMode};
use crate::ui::icons::{Icon, I};
use crate::ui::keys::keys;

#[component]
pub fn Toolbar() -> Element {
    let app = use_app();
    let ui = app.ui.read();
    let lang = app.lang();
    let t = app.t();
    let (quick_key, settings_key) = (keys("⌘K"), keys("⌘,"));
    // Round 34 — under a finger the buttons' names carry no key after them (VoiceOver read
    // "Toggle sidebar S", "Go to today T"), and the two arrows say which way each goes (both were
    // "Previous / next"). A computer keeps its tooltips with the keys.
    let touch = crate::platform::touch_only();
    let tip = |label: &str, key: &str| if touch { label.to_string() } else { format!("{label}  {key}") };
    let tip_sidebar = tip(t.toggle_sidebar, "S");
    let tip_prev = if touch { t.nav_prev.to_string() } else { format!("{}  ←", t.help_nav) };
    let tip_next = if touch { t.nav_next.to_string() } else { format!("{}  →", t.help_nav) };
    let tip_today = tip(t.go_today, "T");
    let tip_now = tip(t.now_mode, "F");
    let tip_quick = tip(t.help_quick_add, &quick_key);
    let tip_settings = tip(t.settings, &settings_key);
    let anchor = ui.anchor;
    let view = ui.view;
    let seq = ui.nav_seq;
    drop(ui);
    let monday = app.monday();
    let days_n = app.data.read().settings.days_count;
    let dark_now = app.is_dark();
    // Auto (with the system): no light / dark switch here; the search gets its room.
    // (Nor with Day and night, which the clock switches.)
    let auto_theme = {
        let d = app.data.read();
        d.settings.day_night || d.settings.theme == crate::model::Theme::System
    };

    // Title (bold) + light part (year) + small subtitle (week number / range).
    let range_title = |s: chrono::NaiveDate, e: chrono::NaiveDate| -> (String, String) {
        if s.month() == e.month() {
            (month_name(lang, s.month()).to_string(), s.year().to_string())
        } else if s.year() == e.year() {
            (format!("{} – {}", month_short(lang, s.month()), month_short(lang, e.month())), e.year().to_string())
        } else {
            (format!("{} {} – {}", month_short(lang, s.month()), s.year(), month_short(lang, e.month())), e.year().to_string())
        }
    };
    let (title, light, sub) = match view {
        View::Day => (fmt_day_month(lang, anchor), anchor.year().to_string(), wd_full(lang, anchor.weekday()).to_string()),
        View::Days => {
            let e = anchor + Duration::days(days_n.clamp(2, 7) as i64 - 1);
            let (a, b) = range_title(anchor, e);
            (a, b, format!("{} – {}", fmt_day_month(lang, anchor), fmt_day_month(lang, e)))
        }
        View::Week => {
            let s = start_of_week(anchor, monday);
            let e = s + Duration::days(6);
            let (a, b) = range_title(s, e);
            (a, b, t.week_n.replace("{n}", &iso_week(s + Duration::days(3)).to_string()))
        }
        View::Month => (month_name(lang, anchor.month()).to_string(), anchor.year().to_string(), String::new()),
        View::Year => (anchor.year().to_string(), String::new(), String::new()),
    };

    // How busy the visible period is, next to the title.
    let (from, to) = match view {
        View::Day => (anchor, anchor + Duration::days(1)),
        View::Days => (anchor, anchor + Duration::days(days_n.clamp(2, 7) as i64)),
        View::Week => {
            let s = start_of_week(anchor, monday);
            (s, s + Duration::days(7))
        }
        View::Month => {
            let s = crate::cal::first_of_month(anchor);
            (s, crate::cal::add_months(s, 1))
        }
        View::Year => (anchor, anchor),
    };
    let count = if from < to { crate::cal::occurrences(&app.data.read(), from, to).len() } else { 0 };
    let sub = if view == View::Year {
        sub
    } else {
        let n = format!("{count} {}", crate::i18n::events_word(lang, count));
        if sub.is_empty() { n } else { format!("{sub} · {n}") }
    };
    let mut menu = use_signal(|| false);
    let tasks_on = app.data.read().settings.tasks_enabled;

    let idx = view.index();
    let n_views = View::ALL.len();
    // The least the view switcher shrinks to (its longest label in every segment, roughly):
    // the title comes first, but not at the cost of cut-off view names (style.css, .toolbar).
    let longest = View::ALL.iter().map(|v| view_name(lang, *v, days_n).chars().count()).max().unwrap_or(5);
    let seg_min = (n_views as f64 * (longest as f64 * 7.6 + 8.0)).round();

    rsx! {
        header { class: if auto_theme { "toolbar glass theme-auto" } else { "toolbar glass" }, style: "--seg-min: {seg_min}px;",
            div { class: "tb-left",
                button {
                    class: "icon-btn",
                    title: "{tip_sidebar}",
                    onclick: move |_| app.with_ui(|u| u.sidebar = !u.sidebar),
                    Icon { i: I::Sidebar, size: 18.0 }
                }
                // Keyed dynamic child: remounts on navigation so the title fades in again.
                {rsx! {
                    div { class: "tb-title", key: "{seq}",
                        // (Windows: the page moves the window from here once the pointer moves,
                        // so a double-click can maximize; desktop.rs `TITLE_BAR_WIN_JS`.)
                        onmousedown: move |_| if !crate::platform::OWN_CAPTION { crate::platform::drag_window() },
                        h1 { "{title}" if !light.is_empty() { span { class: "tb-light", " {light}" } } }
                        if !sub.is_empty() { span { class: "tb-sub", "{sub}" } }
                    }
                }}
                crate::ui::calendars::ScopeSwitcher {}
            }
            div { class: "tb-center",
                div { class: "segmented", style: "--n: {n_views}; --i: {idx};",
                    div { class: "seg-pill" }
                    for v in View::ALL {
                        button {
                            class: if v == view { "seg active" } else { "seg" },
                            onclick: move |_| app.set_view(v),
                            "{view_name(lang, v, days_n)}"
                        }
                    }
                }
            }
            div { class: "tb-right",
                div { class: "nav-group",
                    button { class: "icon-btn", title: "{tip_prev}", onclick: move |_| app.navigate(-1), Icon { i: I::ChevronLeft, size: 18.0 } }
                    button { class: "pill-btn", title: "{tip_today}", onclick: move |_| app.go_today(), "{t.today}" }
                    button { class: "icon-btn", title: "{tip_next}", onclick: move |_| app.navigate(1), Icon { i: I::ChevronRight, size: 18.0 } }
                }
                // Round 15 — Now mode (hidden on narrow toolbars; ⌘K and F still open it).
                button {
                    class: "icon-btn now-btn",
                    title: "{tip_now}",
                    aria_label: "{t.now_mode}",
                    onclick: move |_| crate::ui::now_mode::open(app),
                    Icon { i: I::NowMode, size: 17.0 }
                }
                // Round 43 — a focus sound plays: stop it from here (it was only in Now mode's
                // sound picker). Shown only while one plays; the bars move with it.
                if let Some(a) = crate::ui::widgets::amb_now() {
                    button {
                        class: "icon-btn amb-btn",
                        title: "{t.pal_sound_off}",
                        aria_label: "{t.pal_sound_off}",
                        onclick: move |_| crate::ui::widgets::amb_off(),
                        span { class: "amb-btn-ic", Icon { i: crate::ui::widgets::amb_icon(a), size: 16.0 } }
                        span { class: "amb-btn-stop", Icon { i: I::Close, size: 14.0 } }
                        span { class: "amb-eq", aria_hidden: "true", span {} span {} span {} }
                    }
                }
                // A search field to look at: a click opens ⌘K; typing while it has the focus
                // (Tab) starts the search with that letter.
                button {
                    class: "search-btn",
                    title: "{tip_quick}",
                    aria_label: "{t.search_or_add}",
                    onclick: move |_| app.open_palette(),
                    onkeydown: move |e: KeyboardEvent| {
                        if let Key::Character(c) = e.key() {
                            let m = e.modifiers();
                            if !m.meta() && !m.ctrl() && c.trim().len() == c.len() && !c.is_empty() {
                                e.prevent_default();
                                app.open_palette_with(&c);
                            }
                        }
                    },
                    span { class: "search-ic", Icon { i: I::Search, size: 15.0 } }
                    span { class: "search-ph", "{t.search_or_add}…" }
                    kbd { class: "search-kbd", "{quick_key}" }
                }
                // "+" opens a small menu: everything you can add, in one place.
                div { class: "plus-wrap",
                    button {
                        class: if menu() { "icon-btn primary open" } else { "icon-btn primary" },
                        title: if tasks_on { "{t.help_new}" } else { "{t.new_event}" },
                        onclick: move |_| menu.set(!menu()),
                        Icon { i: I::Plus, size: 18.0 }
                    }
                    if menu() {
                        div { class: "menu-scrim", onclick: move |_| menu.set(false) }
                        div { class: "plus-menu glass",
                            // Round 19 — phones have no search field in the toolbar: searching
                            // starts here (shown at ≤640 px only, style.css "screens").
                            button { class: "menu-item pm-search", onclick: move |_| { menu.set(false); app.open_palette(); },
                                span { class: "menu-ic", Icon { i: I::Search, size: 15.0 } }
                                span { class: "menu-label", "{t.search_or_add}…" }
                            }
                            // Round 42 — on a phone: the compact sheet and a box on the grid, as a
                            // tap on the grid does (ui/quick_create.rs); elsewhere quick add.
                            button { class: "menu-item", onclick: move |_| {
                                    menu.set(false);
                                    if crate::ui::quick_create::phone() { crate::ui::quick_create::new_event(app); } else { app.open_palette(); }
                                },
                                span { class: "menu-ic", Icon { i: I::Calendar, size: 15.0 } }
                                span { class: "menu-label", "{t.new_event}" }
                                kbd { "N" }
                            }
                            // Round 15 — "From template ›" (only once there are templates).
                            crate::ui::templates_ui::PlusMenuTemplates { on_done: move |_| menu.set(false) }
                            if tasks_on {
                                button { class: "menu-item", onclick: move |_| { menu.set(false); app.open_palette_with("task "); },
                                    span { class: "menu-ic", Icon { i: I::Check, size: 15.0 } }
                                    span { class: "menu-label", "{t.new_task}" }
                                }
                            }
                            // Round 15 — Find free time.
                            button { class: "menu-item", onclick: move |_| { menu.set(false); crate::ui::freetime_sheet::open(Default::default()); },
                                span { class: "menu-ic", Icon { i: I::FreeTime, size: 15.0 } }
                                span { class: "menu-label", "{t.ft_title}…" }
                            }
                            button { class: "menu-item", onclick: move |_| {
                                    menu.set(false);
                                    let id = app.add_calendar(String::new(), crate::model::CalIcon::Star);
                                    app.with_ui(|u| u.new_cal = Some(id));
                                    app.open_settings_tab(crate::ui::settings::TAB_CALENDARS);
                                },
                                span { class: "menu-ic", Icon { i: I::Tag, size: 15.0 } }
                                span { class: "menu-label", "{t.new_calendar}" }
                            }
                            div { class: "menu-sep" }
                            button { class: "menu-item", onclick: move |_| { menu.set(false); app.open_import_as(Some(ImportMode::Calendar), vec![]); },
                                span { class: "menu-ic", Icon { i: I::Upload, size: 15.0 } }
                                span { class: "menu-label", "{t.import_cal}…" }
                            }
                            if tasks_on {
                                button { class: "menu-item", onclick: move |_| { menu.set(false); app.open_import_as(Some(ImportMode::Tasks), vec![]); },
                                    span { class: "menu-ic", Icon { i: I::Note, size: 15.0 } }
                                    span { class: "menu-label", "{t.import_tasks}…" }
                                }
                            }
                        }
                    }
                }
                if !auto_theme { button {
                    class: "icon-btn theme-btn",
                    title: "{t.toggle_theme}",
                    onclick: move |e: MouseEvent| {
                        let p = e.client_coordinates();
                        app.toggle_theme(Some((p.x, p.y)));
                    },
                    span { class: if dark_now { "theme-ic dark" } else { "theme-ic light" },
                        span { class: "ic-sun", Icon { i: I::Sun, size: 17.0 } }
                        span { class: "ic-moon", Icon { i: I::Moon, size: 16.0 } }
                    }
                } }
                button {
                    class: "icon-btn",
                    title: "{tip_settings}",
                    onclick: move |_| app.with_ui(|u| u.settings = true),
                    Icon { i: I::Gear, size: 18.0 }
                }
                if crate::platform::OWN_CAPTION {
                    CaptionButtons {}
                }
            }
        }
    }
}

/// Round 44 — Windows: the window's — ▢ ✕ at the right end of the toolbar, which is the
/// window's title bar there (no system one). Drawn with Windows' own icon font (Segoe Fluent
/// Icons on Windows 11, Segoe MDL2 Assets on 10), so they look like every window's; ▢ turns
/// into "restore" while the window is maximized (html.maximized, style.css "Round 44").
#[component]
pub fn CaptionButtons() -> Element {
    use crate::platform::{caption, Caption};
    let t = use_app().t();
    rsx! {
        div { class: "win-caps",
            button { class: "cap-btn", title: "{t.win_minimize}", aria_label: "{t.win_minimize}",
                onclick: move |_| caption(Caption::Minimize), span { class: "cap-ic", "\u{E921}" } }
            button { class: "cap-btn cap-max", title: "{t.win_maximize}", aria_label: "{t.win_maximize}",
                onclick: move |_| caption(Caption::Maximize), span { class: "cap-ic", "\u{E922}" } }
            button { class: "cap-btn cap-restore", title: "{t.win_restore}", aria_label: "{t.win_restore}",
                onclick: move |_| caption(Caption::Maximize), span { class: "cap-ic", "\u{E923}" } }
            button { class: "cap-btn cap-close", title: "{t.win_close}", aria_label: "{t.win_close}",
                onclick: move |_| caption(Caption::Close), span { class: "cap-ic", "\u{E8BB}" } }
        }
    }
}
