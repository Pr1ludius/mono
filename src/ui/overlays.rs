//! Toast, recurring-event choice dialog, shortcuts help, drag layer.

use dioxus::prelude::*;

use crate::model::Lang;
use crate::state::{use_app, Choice, DragKind, Preview};
use crate::ui::icons::{Icon, I};

#[component]
pub fn ToastView() -> Element {
    let app = use_app();
    let toast = app.toast.read().clone();
    let t = app.t();
    let (cls, msg, undo, seq) = match &toast {
        Some(x) => ("toast glass show", x.msg.clone(), x.undo, x.seq),
        None => ("toast glass", String::new(), false, 0),
    };
    rsx! {
        div { class: "{cls}", key: "{seq}",
            span { class: "toast-msg", "{msg}" }
            if undo {
                button {
                    class: "toast-undo",
                    onclick: move |_| app.do_undo(),
                    "{t.undo}"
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
                                    Some(Choice::Resize { id, date, delta }) => app.resize_occurrence(id, date, delta),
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
                                    Some(Choice::Resize { id, delta, .. }) => app.resize_series(id, delta),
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
    let ru = app.lang() == Lang::Ru;
    let t = app.t();
    let rows: Vec<(&str, &str)> = if ru {
        vec![
            ("⌘ K", "Быстрый ввод и поиск"),
            ("N", "Новое событие или задача"),
            ("D  W  M  Y", "День · Неделя · Месяц · Год"),
            ("← →", "Назад / вперёд"),
            ("T", "Сегодня"),
            ("S", "Боковая панель"),
            ("⌫", "Удалить выбранное"),
            ("⌘ Z  ⇧⌘ Z", "Отменить / повторить"),
            ("⌘ ,", "Настройки"),
            ("Esc", "Закрыть"),
            ("?", "Эта шпаргалка"),
        ]
    } else {
        vec![
            ("⌘ K", "Quick add & search"),
            ("N", "New event or task"),
            ("D  W  M  Y", "Day · Week · Month · Year"),
            ("← →", "Previous / next"),
            ("T", "Today"),
            ("S", "Toggle sidebar"),
            ("⌫", "Delete selection"),
            ("⌘ Z  ⇧⌘ Z", "Undo / redo"),
            ("⌘ ,", "Settings"),
            ("Esc", "Close"),
            ("?", "This cheat sheet"),
        ]
    };
    let mouse: Vec<&str> = if ru {
        vec![
            "Протяните по сетке — новое событие",
            "Тяните событие — перенос, нижний край — длительность",
            "Двойной клик по дню в месяце — событие",
            "Перетащите задачу в календарь — блок времени",
        ]
    } else {
        vec![
            "Drag on the grid to create an event",
            "Drag an event to move it, its bottom edge to resize",
            "Double-click a day in Month view to add an event",
            "Drop a task on the calendar to time-block it",
        ]
    };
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
                                        for part in k.split("  ") { kbd { "{part}" } }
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
