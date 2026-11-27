//! Toast, recurring-event choice dialog, shortcuts help, drag layer.

use dioxus::prelude::*;

use crate::state::{use_app, Choice, DragKind, Preview};
use crate::ui::icons::{Icon, I};
use crate::ui::keys::keys;

#[component]
pub fn ToastView() -> Element {
    let app = use_app();
    let toast = app.toast.read().clone();
    let t = app.t();
    let (cls, msg, undo, seq) = match &toast {
        Some(x) => ("toast glass show", x.msg.clone(), x.undo, x.seq),
        None => ("toast glass", String::new(), false, 0),
    };
    // A reset look comes back as it was; anything else steps back the calendar.
    let look = toast.as_ref().and_then(|x| x.look.clone());
    let reveal = toast.as_ref().and_then(|x| x.reveal.clone());
    // Round 16 — "Restart" into a downloaded update, "Reload" onto a new web build.
    let action = toast.as_ref().and_then(|x| x.action);
    // A message that wraps reads as a small card, not a stretched pill.
    let long = if msg.chars().count() > 70 { " long" } else { "" };
    rsx! {
        div { class: "{cls}{long}", key: "{seq}",
            span { class: "toast-msg", "{msg}" }
            if undo {
                button {
                    class: "toast-undo",
                    onclick: move |_| match look.clone() {
                        Some((i, was)) => crate::ui::customize::restore_look(app, i, was),
                        None => app.do_undo(),
                    },
                    "{t.undo}"
                }
            }
            if let Some(path) = reveal {
                button { class: "toast-undo", onclick: move |_| crate::platform::reveal(&path), "{t.show_file}" }
            }
            if let Some(a) = action {
                button {
                    class: "toast-undo",
                    onclick: move |_| {
                        let mut toast = app.toast;
                        toast.set(None);
                        match a {
                            crate::state::ToastAction::Restart => {
                                #[cfg(feature = "desktop")]
                                crate::update::service::restart(app);
                            }
                            crate::state::ToastAction::Reload => {
                                document::eval("location.reload();");
                            }
                            crate::state::ToastAction::Download => crate::links::open(&crate::links::site_page("")),
                        }
                    },
                    match a {
                        crate::state::ToastAction::Restart => t.upd_restart_btn,
                        crate::state::ToastAction::Reload => t.web_reload,
                        crate::state::ToastAction::Download => t.upd_download,
                    }
                }
            }
        }
    }
}

#[component]
pub fn ChoiceDialog() -> Element {
    let app = use_app();
    let choice = app.ui.read().choice.clone();
    let t = app.t();
    let open = choice.is_some();
    let q = match &choice {
        Some(Choice::Move { .. }) => t.recurring_q_move,
        Some(Choice::Resize { .. }) => t.recurring_q_change,
        Some(Choice::Delete { .. }) => t.recurring_q_delete,
        None => "",
    };
    let c1 = choice.clone();
    let c2 = choice.clone();
    rsx! {
        div {
            class: if open { "modal-wrap open center" } else { "modal-wrap center" },
            onclick: move |_| app.with_ui(|u| u.choice = None),
            if open {
                div { class: "alert glass", onclick: move |e: MouseEvent| e.stop_propagation(),
                    div { class: "alert-icon", Icon { i: I::Repeat, size: 22.0 } }
                    p { "{q}" }
                    div { class: "alert-btns",
                        button {
                            class: "alert-btn",
                            onclick: move |_| {
                                app.with_ui(|u| u.choice = None);
                                match c1.clone() {
                                    Some(Choice::Move { id, date, delta }) => { app.move_occurrence(id, date, delta); let m = app.t().moved; app.notify(m, true); }
                                    Some(Choice::Resize { id, date, delta }) => { app.resize_occurrence(id, date, delta); let m = app.t().changed; app.notify(m, true); }
                                    Some(Choice::Delete { id, date }) => app.delete_occurrence(id, date),
                                    None => {}
                                }
                            },
                            "{t.this_event}"
                        }
                        button {
                            class: "alert-btn",
                            onclick: move |_| {
                                app.with_ui(|u| u.choice = None);
                                match c2.clone() {
                                    Some(Choice::Move { id, date, delta }) => { app.shift_series(id, date, delta); let m = app.t().moved; app.notify(m, true); }
                                    Some(Choice::Resize { id, delta, .. }) => { app.resize_series(id, delta); let m = app.t().changed; app.notify(m, true); }
                                    Some(Choice::Delete { id, .. }) => app.delete_series(id),
                                    None => {}
                                }
                            },
                            "{t.all_events}"
                        }
                        button {
                            class: "alert-btn subtle",
                            onclick: move |_| app.with_ui(|u| u.choice = None),
                            "{t.cancel}"
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn Help() -> Element {
    let app = use_app();
    let open = app.ui.read().help;
    let t = app.t();
    let rows: Vec<(&str, &str)> = vec![
        ("⌘ K", t.help_quick_add),
        ("N", if app.data.read().settings.tasks_enabled { t.help_new } else { t.new_event }),
        ("D  X  W  M  Y", t.help_views),
        ("←  →", t.help_nav),
        ("T", t.help_today),
        ("E  ↵", t.help_edit),
        ("S", t.help_sidebar),
        ("⌫", t.help_delete),
        ("⌘ Z  ⇧⌘ Z", t.help_undo),
        ("⌘ ,", t.help_settings),
        ("Esc", t.help_close),
        // Round 15 — Now mode, and the focus timer in it.
        (crate::ui::now_mode::KEY, t.now_mode),
        (t.key_space, t.help_now_space),
        ("?", t.help_help),
    ];
    let mut mouse: Vec<&str> = vec![t.tip_drag_create, t.tip_drag_move, t.tip_dbl_month, t.tip_drop_task, t.tip_swipe];
    if !app.data.read().settings.tasks_enabled {
        mouse.retain(|m| *m != t.tip_drop_task);
    }
    rsx! {
        div {
            class: if open { "modal-wrap open center" } else { "modal-wrap center" },
            onclick: move |_| app.with_ui(|u| u.help = false),
            if open {
                div { class: "sheet glass help", onclick: move |e: MouseEvent| e.stop_propagation(),
                    div { class: "sheet-head",
                        h2 { "{t.shortcuts}" }
                        button { class: "icon-btn", onclick: move |_| app.with_ui(|u| u.help = false), Icon { i: I::Close, size: 16.0 } }
                    }
                    div { class: "sheet-body",
                        div { class: "keys",
                            for (k, d) in rows {
                                div { class: "key-row",
                                    span { class: "key-d", "{d}" }
                                    span { class: "key-k",
                                        for part in k.split("  ") { kbd { "{keys(part)}" } }
                                    }
                                }
                            }
                        }
                        div { class: "mouse-tips",
                            for m in mouse { div { class: "tip", "{m}" } }
                        }
                    }
                }
            }
        }
    }
}

/// Full-screen layer while dragging: keeps the cursor consistent and shows a floating chip for tasks.
#[component]
pub fn DragLayer() -> Element {
    let app = use_app();
    let drag = app.drag.read();
    let Some(d) = drag.as_ref() else { return rsx! {} };
    if !d.active {
        return rsx! {};
    }
    let resize = matches!(d.kind, DragKind::Resize { .. });
    let chip = match &d.kind {
        DragKind::Task { title, .. } => {
            let over = matches!(app.preview(d), Some(Preview::Block { .. }));
            Some((title.clone(), over))
        }
        _ => None,
    };
    let (x, y) = d.cur;
    rsx! {
        div {
            class: if resize { "drag-layer resize" } else { "drag-layer" },
            onwheel: move |e: WheelEvent| app.drag_wheel(e.delta().strip_units().y),
            if let Some((title, over)) = chip {
                div {
                    class: if over { "drag-chip over" } else { "drag-chip" },
                    style: "transform: translate({x + 12.0}px, {y + 10.0}px);",
                    span { class: "check" }
                    "{title}"
                }
            }
        }
    }
}

/// Glass banners for reminders that just fired (top-right, like macOS notifications; at the
/// bottom on a phone): newest on top, at most [`crate::state::BANNERS_SHOWN`] and a "+N" line.
#[component]
pub fn ReminderBanner() -> Element {
    let app = use_app();
    // "+N" clicked: the whole stack shows (a newer reminder folds it again). Each banner's time
    // runs while it is on screen (see `banner_clock`).
    let (shown, more, all) = {
        let stack = app.banner.read();
        let all = crate::state::stack_unfolded(&stack);
        let (shown, more) = crate::state::banners_shown(&stack, all);
        (shown, more, all)
    };
    if shown.is_empty() {
        return rsx! {};
    }
    let more_label = app.t().reminders_more.replace("{n}", &more.to_string());
    let mouse = |e: &PointerEvent| e.data().pointer_type() == "mouse";
    rsx! {
        div { class: if all { "rem-stack all" } else { "rem-stack" },
            onpointerenter: move |e| if mouse(&e) { app.banners_hovered(true) },
            onpointerleave: move |e| if mouse(&e) { app.banners_hovered(false) },
            for b in shown {
                ReminderCard { key: "{b.seq}", b }
            }
            if more > 0 {
                button {
                    class: "rem-more glass",
                    onclick: move |_| {
                        let mut s = app.banner;
                        for b in s.write().iter_mut() {
                            b.all = true;
                        }
                        app.banners_changed();
                    },
                    "{more_label}"
                }
            }
        }
    }
}

/// One reminder of the stack: click it to see the event, × to dismiss it.
#[component]
fn ReminderCard(b: crate::state::Banner) -> Element {
    let app = use_app();
    let (id, date, seq) = (b.id, b.date, b.seq);
    let dismiss = move || {
        let mut s = app.banner;
        crate::state::drop_banner(&mut s.write(), seq);
        // The next one folded into "+N" moves up and starts its time.
        app.banners_changed();
    };
    rsx! {
        div {
            class: "reminder glass",
            onclick: move |_| {
                dismiss();
                let v = app.ui.peek().view;
                let v = if v.is_grid() { v } else { crate::model::View::Day };
                app.go(date, v);
                app.select(id, date);
            },
            span { class: "rem-ic", Icon { i: I::Bell, size: 16.0 } }
            div { class: "rem-text",
                div { class: "rem-title", "{b.title}" }
                div { class: "rem-when", "{b.when}" }
            }
            button {
                class: "icon-btn sm",
                title: "{app.t().close}",
                onclick: move |e: MouseEvent| { e.stop_propagation(); dismiss(); },
                Icon { i: I::Close, size: 13.0 }
            }
        }
    }
}
