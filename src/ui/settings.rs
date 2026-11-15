//! Settings sheet.

use dioxus::prelude::*;

use crate::i18n::{category_default_name, fmt_duration};
use crate::model::{Category, Data, Lang, Settings, Theme};
use crate::state::use_app;
use crate::ui::icons::{Icon, I};

#[component]
fn Seg<T: Clone + PartialEq + 'static>(options: Vec<(T, String)>, value: T, onpick: EventHandler<T>) -> Element {
    let n = options.len();
    let i = options.iter().position(|(v, _)| *v == value).unwrap_or(0);
    rsx! {
        div { class: "segmented small", style: "--n: {n}; --i: {i};",
            div { class: "seg-pill" }
            for (v, label) in options {
                {
                    let active = v == value;
                    let v2 = v.clone();
                    rsx! {
                        button {
                            class: if active { "seg active" } else { "seg" },
                            onclick: move |_| onpick.call(v2.clone()),
                            "{label}"
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn SettingsSheet() -> Element {
    let app = use_app();
    let open = app.ui.read().settings;
    rsx! {
        div {
            class: if open { "modal-wrap open" } else { "modal-wrap" },
            onclick: move |_| app.with_ui(|u| u.settings = false),
            if open { SettingsBody {} }
        }
    }
}

#[component]
fn SettingsBody() -> Element {
    let app = use_app();
    let t = app.t();
    let s = app.data.read().settings.clone();
    let lang = s.lang;
    let mut confirm_reset = use_signal(|| false);
    // Re-keying the file inputs lets the same file be picked twice in a row.
    let mut file_seq = use_signal(|| 0u32);

    let set = move |f: Box<dyn FnOnce(&mut Settings)>| {
        let mut data = app.data;
        f(&mut data.write().settings);
    };

    rsx! {
        div { class: "sheet glass", onclick: move |e: MouseEvent| e.stop_propagation(),
            div { class: "sheet-head",
                h2 { "{t.settings}" }
                button { class: "icon-btn", onclick: move |_| app.with_ui(|u| u.settings = false), Icon { i: I::Close, size: 16.0 } }
            }
            div { class: "sheet-body",
                div { class: "set-group",
                    div { class: "set-label", "{t.appearance}" }
                    Seg {
                        options: vec![(Theme::Dark, t.theme_dark.to_string()), (Theme::Light, t.theme_light.to_string()), (Theme::System, t.theme_system.to_string())],
                        value: s.theme,
                        onpick: move |v: Theme| set(Box::new(move |s| s.theme = v)),
                    }
                }
                div { class: "set-group",
                    div { class: "set-label", "{t.language}" }
                    Seg {
                        options: vec![(Lang::En, "English".to_string()), (Lang::Ru, "Русский".to_string())],
                        value: s.lang,
                        onpick: move |v: Lang| set(Box::new(move |s| s.lang = v)),
                    }
                }
                div { class: "set-row2",
                    div { class: "set-group",
                        div { class: "set-label", "{t.week_starts}" }
                        Seg {
                            options: vec![(true, t.monday.to_string()), (false, t.sunday.to_string())],
                            value: s.week_starts_monday,
                            onpick: move |v: bool| set(Box::new(move |s| s.week_starts_monday = v)),
                        }
                    }
                    div { class: "set-group",
                        div { class: "set-label", "{t.time_format}" }
                        Seg {
                            options: vec![(true, "24h".to_string()), (false, "12h".to_string())],
                            value: s.use_24h,
                            onpick: move |v: bool| set(Box::new(move |s| s.use_24h = v)),
                        }
                    }
                }
                div { class: "set-group",
                    div { class: "set-label", "{t.default_len}" }
                    Seg {
                        options: [15u32, 30, 45, 60, 90].iter().map(|m| (*m, fmt_duration(lang, *m as i64))).collect::<Vec<_>>(),
                        value: s.default_minutes,
                        onpick: move |v: u32| set(Box::new(move |s| s.default_minutes = v)),
                    }
                }
                div { class: "set-group inline",
                    div { class: "set-label", "{t.week_numbers}" }
                    button {
                        class: if s.show_week_numbers { "switch on" } else { "switch" },
                        onclick: move |_| set(Box::new(|s| s.show_week_numbers = !s.show_week_numbers)),
                        span { class: "knob" }
                    }
                }
                div { class: "set-group",
                    div { class: "set-label", "{t.categories}" }
                    div { class: "cat-edit",
                        for c in Category::ALL {
                            div { key: "{c.index()}", class: "cat-edit-row",
                                span { class: "swatch {c.class()}" }
                                input {
                                    r#type: "text",
                                    placeholder: "{category_default_name(lang, c)}",
                                    value: "{s.category_names.get(c.index()).cloned().unwrap_or_default()}",
                                    oninput: move |e| {
                                        let v = e.value();
                                        set(Box::new(move |s| {
                                            while s.category_names.len() < Category::ALL.len() { s.category_names.push(String::new()); }
                                            s.category_names[c.index()] = v;
                                        }));
                                    },
                                }
                            }
                        }
                    }
                }
                div { class: "set-group",
                    div { class: "set-label", "{t.data}" }
                    div { class: "data-btns",
                        label { class: "ghost-btn",
                            Icon { i: I::Upload, size: 15.0 }
                            "{t.import_ics}"
                            input {
                                key: "ics{file_seq}",
                                r#type: "file",
                                accept: ".ics,text/calendar",
                                class: "hidden-file",
                                onchange: move |e| {
                                    let files = e.files();
                                    spawn(async move {
                                        let mut total = 0;
                                        for f in files {
                                            if let Ok(text) = f.read_string().await {
                                                app.commit(|d| total += crate::ics::import_ics(&text, d));
                                            }
                                        }
                                        let msg = format!("{} · {total}", app.t().imported);
                                        app.notify(msg, total > 0);
                                        file_seq += 1;
                                    });
                                },
                            }
                        }
                        button {
                            class: "ghost-btn",
                            onclick: move |_| {
                                let ics = crate::ics::export_ics(&app.data.peek());
                                crate::platform::download("mono.ics", "text/calendar", &ics);
                            },
                            Icon { i: I::Download, size: 15.0 }
                            "{t.export_ics}"
                        }
                        button {
                            class: "ghost-btn",
                            onclick: move |_| {
                                if let Ok(json) = serde_json::to_string_pretty(&*app.data.peek()) {
                                    crate::platform::download("mono-backup.json", "application/json", &json);
                                }
                            },
                            Icon { i: I::Download, size: 15.0 }
                            "{t.backup}"
                        }
                        label { class: "ghost-btn",
                            Icon { i: I::Upload, size: 15.0 }
                            "{t.restore}"
                            input {
                                key: "json{file_seq}",
                                r#type: "file",
                                accept: ".json,application/json",
                                class: "hidden-file",
                                onchange: move |e| {
                                    let files = e.files();
                                    spawn(async move {
                                        for f in files {
                                            let parsed = f.read_string().await.ok().and_then(|text| {
                                                // Only accept something that looks like a Mono backup.
                                                let v: serde_json::Value = serde_json::from_str(&text).ok()?;
                                                let obj = v.as_object()?;
                                                if !(obj.contains_key("events") || obj.contains_key("tasks")) {
                                                    return None;
                                                }
                                                serde_json::from_value::<Data>(v).ok()
                                            });
                                            match parsed {
                                                Some(d) => {
                                                    app.commit(|cur| *cur = d);
                                                    app.with_ui(|u| u.sel = None);
                                                    let msg = app.t().imported;
                                                    app.notify(msg, true);
                                                }
                                                None => {
                                                    let msg = app.t().import_failed;
                                                    app.notify(msg, false);
                                                }
                                            }
                                        }
                                        file_seq += 1;
                                    });
                                },
                            }
                        }
                    }
                    button {
                        class: if confirm_reset() { "ghost-btn danger armed" } else { "ghost-btn danger" },
                        onclick: move |_| {
                            if *confirm_reset.peek() {
                                let keep = app.data.peek().settings.clone();
                                app.commit(|d| { *d = Data::default(); d.settings = keep; });
                                app.with_ui(|u| u.sel = None);
                                confirm_reset.set(false);
                                let msg = app.t().deleted;
                                app.notify(msg, true);
                            } else {
                                confirm_reset.set(true);
                            }
                        },
                        Icon { i: I::Trash, size: 15.0 }
                        if confirm_reset() { "{t.reset_confirm}" } else { "{t.reset}" }
                    }
                }
                div { class: "set-foot", "Mono · Rust + Dioxus · v0.1" }
            }
        }
    }
}
