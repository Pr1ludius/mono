//! UI root and global behaviour (keyboard, clock, persistence, drag routing).

pub mod editor;
pub mod icons;
pub mod month;
pub mod overlays;
pub mod palette;
pub mod settings;
pub mod sidebar;
pub mod timegrid;
pub mod toolbar;
pub mod year;

use chrono::Timelike;
use dioxus::prelude::*;
use serde::Deserialize;

use crate::model::{Theme, View};
use crate::platform;
use crate::state::{use_app, Anim, App};

#[component]
pub fn Root() -> Element {
    let app = use_context_provider(App::init);

    // Persist on every change.
    use_effect(move || {
        let d = app.data.read();
        platform::save(&d);
    });

    // Keep the clock fresh (now-line, "today").
    use_future(move || async move {
        let mut now = app.now;
        loop {
            platform::sleep_ms(15_000).await;
            let n = platform::now();
            let cur = *now.peek();
            if n.minute() != cur.minute() || n.hour() != cur.hour() || n.date() != cur.date() {
                now.set(n);
            }
        }
    });

    // Reflect the theme on <html> so the page background matches (overscroll, inputs).
    use_effect(move || {
        let theme = app.data.read().settings.theme;
        let name = match theme {
            Theme::Dark => "dark",
            Theme::Light => "light",
            Theme::System => "system",
        };
        let lang = match app.data.read().settings.lang {
            crate::model::Lang::En => "en",
            crate::model::Lang::Ru => "ru",
        };
        document::eval(&format!(
            "document.documentElement.dataset.theme='{name}';document.documentElement.lang='{lang}';"
        ));
    });

    // Global keyboard shortcuts.
    use_hook(move || {
        spawn(async move {
            let mut ev = document::eval(KEY_JS);
            while let Ok(k) = ev.recv::<KeyMsg>().await {
                handle_key(app, k);
            }
        });
    });

    let ui = app.ui.read();
    let sidebar = if ui.sidebar { "" } else { "no-sidebar" };
    let insp = if ui.sel.is_some() { "has-inspector" } else { "" };
    let dragging = use_memo(move || app.drag.read().as_ref().map(|d| d.active).unwrap_or(false))();
    let drag_class = if dragging { "is-dragging" } else { "" };
    drop(ui);

    rsx! {
        div {
            class: "app {sidebar} {insp} {drag_class}",
            onpointermove: move |e: PointerEvent| {
                if app.drag.peek().is_some() {
                    if e.held_buttons().is_empty() {
                        app.drag_end();
                    } else {
                        let p = e.client_coordinates();
                        app.drag_move((p.x, p.y));
                    }
                }
            },
            onpointerup: move |_| {
                if app.drag.peek().is_some() {
                    app.drag_end();
                }
            },
            onpointercancel: move |_| app.drag_cancel(),
            div { class: "backdrop",
                div { class: "blob b1" }
                div { class: "blob b2" }
                div { class: "blob b3" }
                div { class: "grain" }
            }
            div { class: "sb-scrim", onclick: move |_| app.with_ui(|u| u.sidebar = false) }
            sidebar::Sidebar {}
            main { class: "main",
                toolbar::Toolbar {}
                Stage {}
            }
            editor::Inspector {}
            palette::Palette {}
            settings::SettingsSheet {}
            overlays::Help {}
            overlays::ChoiceDialog {}
            overlays::ToastView {}
            overlays::DragLayer {}
        }
    }
}

#[component]
fn Stage() -> Element {
    let app = use_app();
    let ui = app.ui.read();
    let view = ui.view;
    let seq = ui.nav_seq;
    let anim = match ui.anim {
        Anim::Fade => "anim-fade",
        Anim::Next => "anim-next",
        Anim::Prev => "anim-prev",
        Anim::Zoom => "anim-zoom",
    };
    drop(ui);

    // Two-finger horizontal swipe on a trackpad flips to the previous / next period.
    let mut acc = use_signal(|| 0.0f64);
    let mut locked = use_signal(|| false);
    let onwheel = move |e: WheelEvent| {
        let d = e.delta().strip_units();
        if d.x.abs() <= d.y.abs() * 1.3 || *locked.peek() {
            return;
        }
        let prev = *acc.peek();
        let a = if prev.signum() != d.x.signum() { d.x } else { prev + d.x };
        if a.abs() > 110.0 {
            app.navigate(if a > 0.0 { 1 } else { -1 });
            acc.set(0.0);
            locked.set(true);
            spawn(async move {
                platform::sleep_ms(700).await;
                locked.set(false);
            });
        } else {
            acc.set(a);
        }
    };

    rsx! {
        div { class: "stage", onwheel,
            match view {
                View::Day | View::Week => rsx! { timegrid::TimeGrid { seq, anim: anim.to_string() } },
                View::Month => rsx! { month::MonthView { key: "{seq}", anim: anim.to_string() } },
                View::Year => rsx! { year::YearView { key: "{seq}", anim: anim.to_string() } },
            }
        }
    }
}

#[derive(Deserialize, Debug)]
struct KeyMsg {
    key: String,
    meta: bool,
    shift: bool,
    #[allow(dead_code)]
    alt: bool,
    typing: bool,
}

const KEY_JS: &str = r#"
const typing = () => {
  const a = document.activeElement;
  if (!a) return false;
  const t = a.tagName;
  return t === 'INPUT' || t === 'TEXTAREA' || t === 'SELECT' || a.isContentEditable;
};
document.addEventListener('keydown', (e) => {
  const meta = e.metaKey || e.ctrlKey;
  const ty = typing();
  let k = e.key || '';
  // Non-Latin layouts (e.g. Russian): use the physical key so shortcuts still work.
  if (k.length === 1 && !/[ -~]/.test(k) && e.code) {
    if (e.code.startsWith('Key')) k = e.code.slice(3).toLowerCase();
    else if (e.code === 'Slash') k = e.shiftKey ? '?' : '/';
    else if (e.code === 'Comma') k = ',';
    else if (e.code === 'Backslash') k = '\\';
  }
  const lower = k.toLowerCase();
  if (meta && (lower === 'k' || k === ',' || k === '\\')) e.preventDefault();
  if (!ty && meta && (lower === 'z' || lower === 'y')) e.preventDefault();
  if (!ty && !meta && (k === '/' || k === 'ArrowLeft' || k === 'ArrowRight')) e.preventDefault();
  if (ty) {
    if (k === 'Escape') { document.activeElement.blur(); }
    else if (!(meta && (lower === 'k' || k === ','))) return;
  }
  dioxus.send({ key: (e.shiftKey && k.length === 1 && k !== '?') ? k.toUpperCase() : k, meta: meta, shift: e.shiftKey, alt: e.altKey, typing: ty });
});
await new Promise(() => {});
"#;

fn handle_key(app: App, k: KeyMsg) {
    let mut ui_sig = app.ui;
    let key = k.key.as_str();
    let lower = key.to_lowercase();

    // Escape closes the top-most layer.
    if key == "Escape" {
        let ui = ui_sig.peek().clone();
        if ui.palette {
            ui_sig.write().palette = false;
        } else if ui.choice.is_some() {
            ui_sig.write().choice = None;
        } else if ui.help {
            ui_sig.write().help = false;
        } else if ui.settings {
            ui_sig.write().settings = false;
        } else if app.drag.peek().is_some() {
            app.drag_cancel();
        } else if ui.sel.is_some() && !k.typing {
            app.deselect();
        }
        return;
    }

    if k.meta {
        match lower.as_str() {
            "k" => {
                let mut ui = ui_sig.write();
                ui.palette = !ui.palette;
                ui.palette_seq += 1;
            }
            "," => {
                let mut ui = ui_sig.write();
                ui.settings = !ui.settings;
            }
            "\\" => {
                let mut ui = ui_sig.write();
                ui.sidebar = !ui.sidebar;
            }
            "z" if !k.typing => {
                if k.shift {
                    app.do_redo()
                } else {
                    app.do_undo()
                }
            }
            "y" if !k.typing => app.do_redo(),
            _ => {}
        }
        return;
    }
    if k.typing {
        return;
    }
    {
        let ui = ui_sig.peek();
        if ui.palette || ui.settings || ui.choice.is_some() {
            return;
        }
        if ui.help && key != "?" {
            return;
        }
    }

    match key {
        "ArrowLeft" | "j" => app.navigate(-1),
        "ArrowRight" | "k" => app.navigate(1),
        "t" | "T" => app.go_today(),
        "d" | "1" => app.set_view(View::Day),
        "w" | "2" => app.set_view(View::Week),
        "m" | "3" => app.set_view(View::Month),
        "y" | "4" => app.set_view(View::Year),
        "n" | "c" | "/" => {
            let mut ui = ui_sig.write();
            ui.palette = true;
            ui.palette_seq += 1;
        }
        "s" | "\\" => {
            let mut ui = ui_sig.write();
            ui.sidebar = !ui.sidebar;
        }
        "?" => {
            let mut ui = ui_sig.write();
            ui.help = !ui.help;
        }
        "Backspace" | "Delete" => {
            if let Some(s) = ui_sig.peek().sel {
                app.request_delete(s.id, s.date);
            }
        }
        _ => {}
    }
}
