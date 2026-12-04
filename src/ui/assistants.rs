//! Round 17 — Settings → Data → AI assistants (desktop apps): the switch that lets AI
//! assistants use Mono through `Mono --mcp` (src/mcp/), the setup to copy for Claude Desktop
//! and Claude Code (with this copy's real path), and who is connected. Nothing on the web,
//! where there is no app for an assistant to start.
//!
//! Round 44 — and the connector for Claude (src/mcp/connect.rs): Claude on the web and the phone
//! links to this Mono with a code; see that it's linked, unlink it.

use dioxus::prelude::*;

#[component]
pub fn AssistantsSection() -> Element {
    #[cfg(feature = "desktop")]
    {
        rsx! { imp::Section {} }
    }
    #[cfg(not(feature = "desktop"))]
    {
        rsx! {}
    }
}

/// Round 18 — Settings search (and links between tabs) asks for the folded card to open on
/// its way to one of its rows; the card takes the request when it next appears.
static UNFOLD: GlobalSignal<bool> = Signal::global(|| false);

/// Called by `settings_search::reveal`: a row of this card is about to be shown.
pub fn unfold_for(sid: &str) {
    if cfg!(feature = "desktop") && sid.starts_with("mcp") {
        *UNFOLD.write() = true;
    }
}

#[cfg(feature = "desktop")]
mod imp {
    use dioxus::prelude::*;
    use serde_json::json;

    use crate::mcp::bridge::STATUS;
    use crate::state::use_app;
    use crate::ui::icons::{Icon, I};
    use crate::ui::settings::{SRow, Switch};
    use crate::ui::share_sheet::copy_text;

    /// This copy's binary, as an assistant must start it.
    fn binary() -> String {
        let exe = std::env::current_exe().unwrap_or_default();
        exe.canonicalize().unwrap_or(exe).display().to_string()
    }

    /// A test copy's own data folder travels with the setup (`MONO_DATA_DIR`).
    fn data_dir_env() -> Option<String> {
        std::env::var("MONO_DATA_DIR").ok().filter(|d| !d.is_empty())
    }

    /// The block for claude_desktop_config.json (Cursor's mcp.json takes the same).
    pub(crate) fn claude_desktop(path: &str, data: Option<&str>) -> String {
        let mut server = json!({ "command": path, "args": ["--mcp"] });
        if let Some(d) = data {
            server["env"] = json!({ "MONO_DATA_DIR": d });
        }
        serde_json::to_string_pretty(&json!({ "mcpServers": { "mono": server } })).unwrap_or_default()
    }

    /// The one line for Claude Code.
    pub(crate) fn claude_code(path: &str, data: Option<&str>) -> String {
        let q = |s: &str| format!("\"{}\"", s.replace('\\', if cfg!(windows) { "\\" } else { "\\\\" }).replace('"', "\\\""));
        let env = data.map(|d| format!(" -e MONO_DATA_DIR={}", q(d))).unwrap_or_default();
        format!("claude mcp add mono{env} -- {} --mcp", q(path))
    }

    #[component]
    pub fn Section() -> Element {
        let app = use_app();
        let t = app.t();
        let on = app.data.read().settings.mcp_enabled;
        let h24 = app.h24();
        let path = use_hook(binary);
        // Round 18 — folded by default: one row (switch + chevron); the explanation, the setup
        // and the guide unfold under it. Settings search unfolds it (`unfold_for`).
        let mut open = use_signal(|| std::mem::take(&mut *super::UNFOLD.write()));
        // macOS ran Mono from a temporary place (straight from the download): that path won't
        // last, so the setup would break.
        let moved = path.contains("/AppTranslocation/");
        let status = STATUS.read().clone();
        let mut names: Vec<String> = status.clients.iter().map(|c| if c.1.is_empty() { "AI".to_string() } else { c.1.clone() }).collect();
        names.extend(crate::mcp::connect::LINK.read().linked.iter().cloned());
        names.sort();
        names.dedup();
        let line = if names.is_empty() { t.mcp_none.to_string() } else { t.mcp_connected.replace("{n}", &names.join(", ")) };
        let last = status.last.map(|(at, _)| t.mcp_last.replace("{t}", &crate::i18n::fmt_dt_time(at, h24)));
        let (p1, p2) = (path.clone(), path.clone());
        let is_open = open();
        rsx! {
            div { class: "set-section-title", "{t.mcp_section}" }
            div { class: if is_open { "set-card mcp-card open" } else { "set-card mcp-card" },
                // The whole row unfolds / folds; the switch works on its own.
                div {
                    class: "srow mcp-head",
                    "data-sid": "mcp",
                    onclick: move |_| open.toggle(),
                    span { class: "srow-ic t-purple", Icon { i: I::Sparkle, size: 14.0 } }
                    div { class: "srow-text",
                        div { class: "srow-title", "{t.mcp_allow}" }
                        // Who is connected, also while folded.
                        if on {
                            div { class: "srow-desc mcp-state",
                                span { class: if names.is_empty() { "mcp-dot" } else { "mcp-dot on" } }
                                span { class: "mcp-status-text",
                                    "{line}"
                                    if let Some(l) = last { span { class: "mcp-last", " · {l}" } }
                                }
                            }
                        }
                    }
                    div { class: "srow-ctl",
                        span {
                            class: "mcp-switch",
                            onclick: move |e: MouseEvent| e.stop_propagation(),
                            Switch {
                                on,
                                onflip: move |v: bool| {
                                    crate::state::user_changed();
                                    let mut data = app.data;
                                    data.write().settings.mcp_enabled = v;
                                    // Switched on: the setup to copy is what comes next.
                                    if v {
                                        open.set(true);
                                    }
                                },
                            }
                        }
                        // Keyboard: Enter / Space on the chevron clicks the row.
                        button {
                            class: "mcp-chev",
                            aria_expanded: "{is_open}",
                            aria_label: "{t.mcp_section}",
                            Icon { i: I::ChevronDown, size: 15.0 }
                        }
                    }
                }
                div { class: "mcp-fold", inert: (!is_open).then_some("true"),
                    div { class: "mcp-fold-in",
                        div { class: "srow inset mcp-about", "{t.mcp_allow_desc}" }
                        if on {
                            if moved {
                                div { class: "srow inset mcp-note", Icon { i: I::Info, size: 13.0 } span { "{t.mcp_move}" } }
                            }
                            SRow { sid: "mcp_claude", icon: I::Copy, tint: "t-orange", title: t.mcp_claude.to_string(), desc: Some(t.mcp_claude_desc.to_string()),
                                button {
                                    class: "ghost-btn small",
                                    disabled: moved,
                                    onclick: move |_| {
                                        copy_text(&claude_desktop(&p1, data_dir_env().as_deref()));
                                        app.notify(app.t().phone_copied, false);
                                    },
                                    Icon { i: I::Copy, size: 13.0 }
                                    "{t.mcp_copy}"
                                }
                            }
                            SRow { sid: "mcp_code", icon: I::Code, tint: "t-grey", title: t.mcp_code.to_string(), desc: Some(t.mcp_code_desc.to_string()),
                                button {
                                    class: "ghost-btn small",
                                    disabled: moved,
                                    onclick: move |_| {
                                        copy_text(&claude_code(&p2, data_dir_env().as_deref()));
                                        app.notify(app.t().phone_copied, false);
                                    },
                                    Icon { i: I::Copy, size: 13.0 }
                                    "{t.mcp_copy}"
                                }
                            }
                        }
                        Connector {}
                        div { class: "srow inset mcp-how",
                            span { "{t.mcp_how}" }
                            button {
                                class: "link-btn",
                                onclick: move |_| crate::links::open(&format!("{}/blob/main/docs/MCP.md", crate::links::REPO)),
                                "{t.mcp_guide}"
                            }
                        }
                    }
                }
            }
        }
    }

    /// Round 44 — the connector for Claude. One row, like its neighbours: the
    /// title, one line of state, the buttons. While linking, two short steps unfold under it
    /// (the address to paste, the code to type) and one line on where the data goes.
    #[component]
    fn Connector() -> Element {
        use crate::mcp::connect::{self, Net, LINK};
        let app = use_app();
        let t = app.t();
        let h24 = app.h24();
        let mcp_on = app.data.read().settings.mcp_enabled;
        let link = LINK.read().clone();
        let mut armed = use_signal(|| false);
        // Draw again when the code runs out.
        let mut tick = use_signal(|| 0u32);
        let exp = link.code.as_ref().map(|c| c.1);
        use_effect(use_reactive!(|exp| {
            if let Some(exp) = exp {
                let left = exp - chrono::Utc::now().timestamp_millis();
                if left > 0 {
                    spawn(async move {
                        crate::platform::sleep_ms((left as u32).saturating_add(300)).await;
                        tick += 1;
                    });
                }
            }
        }));
        let _ = tick();
        let online = link.net == Net::Online;
        let pairing = link.on && link.pairing;
        let trouble = match link.net {
            Net::Offline => Some(t.conn_offline),
            Net::Connecting | Net::Idle => Some(t.conn_connecting),
            _ => None,
        };
        // The line under the title, and its dot (none beside the plain description).
        let (dot, line): (Option<bool>, String) = if !link.on {
            (None, t.conn_desc.to_string())
        } else if pairing {
            (Some(online), trouble.unwrap_or(t.conn_waiting).to_string())
        } else if let Some(s) = trouble {
            (Some(false), s.to_string())
        } else if link.linked.is_empty() {
            (None, t.conn_desc.to_string())
        } else {
            let mut l = t.conn_linked.replace("{n}", &link.linked.join(", "));
            if let Some(at) = link.last {
                l = format!("{l} · {}", t.mcp_last.replace("{t}", &crate::i18n::fmt_dt_time(at, h24)));
            }
            (Some(true), l)
        };

        rsx! {
            div { class: "srow conn-row", "data-sid": "mcp_conn",
                span { class: "srow-ic t-blue", Icon { i: I::Globe, size: 14.0 } }
                div { class: "srow-text",
                    div { class: "srow-title", "{t.conn_title}" }
                    div { class: "srow-desc mcp-state",
                        if let Some(on) = dot {
                            span { class: if on { "mcp-dot on" } else { "mcp-dot" } }
                        }
                        span { class: "mcp-status-text", "{line}" }
                    }
                }
                div { class: "srow-ctl conn-btns",
                    if pairing {
                        button { class: "ghost-btn small", onclick: move |_| connect::stop_pairing(), "{t.conn_cancel}" }
                    } else {
                        if link.linked.is_empty() {
                            button { class: "ghost-btn small", onclick: move |_| connect::link_claude(app), "{t.conn_link}" }
                        }
                        if link.on {
                            button {
                                class: if armed() { "ghost-btn small danger armed" } else { "ghost-btn small danger" },
                                onmouseleave: move |_| armed.set(false),
                                onclick: move |_| {
                                    if *armed.peek() {
                                        armed.set(false);
                                        connect::turn_off();
                                    } else {
                                        armed.set(true);
                                    }
                                },
                                if armed() { "{t.conn_unlink_confirm}" } else { "{t.conn_unlink}" }
                            }
                        }
                    }
                }
            }
            if pairing {
                Steps {}
            }
            if !link.on && link.net == Net::Reset {
                div { class: "srow inset mcp-note", Icon { i: I::Info, size: 13.0 } span { "{t.conn_reset}" } }
            }
            if link.on && !link.linked.is_empty() && !mcp_on {
                div { class: "srow inset mcp-note", Icon { i: I::Info, size: 13.0 } span { "{t.conn_mcp_off}" } }
            }
        }
    }

    /// While linking: where to paste the address (a click copies it), the code to type.
    #[component]
    fn Steps() -> Element {
        use crate::mcp::connect::{self, LINK};
        let app = use_app();
        let t = app.t();
        let h24 = app.h24();
        let link = LINK.read().clone();
        let url = connect::mcp_url();
        let u2 = url.clone();
        let now_ms = chrono::Utc::now().timestamp_millis();
        let code = link.code.clone().filter(|c| c.1 > now_ms);
        let expired = link.code.is_some() && code.is_none();
        let until = code.as_ref().map(|c| t.conn_valid.replace("{t}", &crate::i18n::fmt_dt_time(crate::platform::now() + chrono::Duration::milliseconds(c.1 - now_ms), h24)));
        let shown = code.as_ref().map(|c| if c.0.len() == 8 { format!("{}-{}", &c.0[..4], &c.0[4..]) } else { c.0.clone() });
        let raw = shown.clone().unwrap_or_default();
        rsx! {
            div { class: "conn-steps",
                ol { class: "conn-list",
                    li {
                        // Claude's page of connectors, in the browser (no path to hunt for).
                        button { class: "link-btn conn-open", onclick: move |_| crate::links::open(crate::links::CLAUDE_CONNECTORS), "{t.conn_open}" }
                        " {t.conn_step1}"
                        button {
                            class: "conn-url",
                            title: "{t.mcp_copy}",
                            onclick: move |_| {
                                copy_text(&u2);
                                app.notify(app.t().phone_copied, false);
                            },
                            code { "{url}" }
                            Icon { i: I::Copy, size: 13.0 }
                        }
                    }
                    li {
                        "{t.conn_step2}"
                        div { class: "conn-code-row",
                            if let Some(c) = shown {
                                // A click copies it (the code page takes it with the dash too).
                                button {
                                    class: "conn-code",
                                    title: "{t.mcp_copy}",
                                    aria_live: "polite",
                                    onclick: move |_| {
                                        copy_text(&raw);
                                        app.notify(app.t().phone_copied, false);
                                    },
                                    "{c}"
                                    Icon { i: I::Copy, size: 14.0 }
                                }
                            } else if expired {
                                div { class: "conn-code gone", "{t.conn_expired}" }
                            } else {
                                div { class: "conn-code wait", "····-····" }
                            }
                            if let Some(u) = until {
                                span { class: "conn-valid", "{u}" }
                            }
                            if expired || code.is_some() {
                                button { class: "link-btn", onclick: move |_| connect::new_code(), "{t.conn_new_code}" }
                            }
                        }
                    }
                }
                // Where the data goes, before Claude links (the code page links the same).
                div { class: "conn-privacy",
                    "{t.conn_privacy} "
                    button { class: "link-btn", onclick: move |_| crate::links::open(&crate::links::site_page("privacy")), "{t.privacy}" }
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_setup_names_this_copy() {
            let j: serde_json::Value = serde_json::from_str(&claude_desktop("/Applications/Mono.app/Contents/MacOS/Mono", None)).unwrap();
            assert_eq!(j["mcpServers"]["mono"]["command"], "/Applications/Mono.app/Contents/MacOS/Mono");
            assert_eq!(j["mcpServers"]["mono"]["args"][0], "--mcp");
            assert!(j["mcpServers"]["mono"].get("env").is_none());
            let t: serde_json::Value = serde_json::from_str(&claude_desktop("/x/Mono", Some("/tmp/d"))).unwrap();
            assert_eq!(t["mcpServers"]["mono"]["env"]["MONO_DATA_DIR"], "/tmp/d");
            assert_eq!(claude_code("/Applications/Mono.app/Contents/MacOS/Mono", None), "claude mcp add mono -- \"/Applications/Mono.app/Contents/MacOS/Mono\" --mcp");
            assert_eq!(claude_code("/x/Mono", Some("/tmp/d")), "claude mcp add mono -e MONO_DATA_DIR=\"/tmp/d\" -- \"/x/Mono\" --mcp");
        }
    }
}
