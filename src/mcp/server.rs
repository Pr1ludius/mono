//! The MCP side of `Mono --mcp`: JSON-RPC 2.0 over stdin / stdout, one message per line.
//! stdout carries protocol messages and nothing else; the few log lines go to stderr.
//!
//! Both protocol eras are spoken (the spec's "Versioning and Compatibility"):
//! - modern (2026-07-28): no handshake. Every request carries
//!   `_meta["io.modelcontextprotocol/protocolVersion"]` (and the client's capabilities); results
//!   carry `resultType` and our `serverInfo`; `server/discover` describes the server.
//! - legacy (2025-11-25 back to 2024-11-05): `initialize` agrees on a version — the client's
//!   when it is one of ours, else our newest — then `notifications/initialized`.
//!
//! A request without `_meta` is served the legacy way, even before `initialize` (a client that
//! skips it still gets answers). Calls run one at a time, in order.

use std::io::{BufRead, Write};

use serde_json::{json, Value};

use super::{link, tools};

/// The per-request versions, newest first.
const MODERN: &[&str] = &["2026-07-28"];
/// The handshake versions, newest first.
const LEGACY: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const META_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const META_CAPS: &str = "io.modelcontextprotocol/clientCapabilities";
const META_CLIENT: &str = "io.modelcontextprotocol/clientInfo";
const META_SERVER: &str = "io.modelcontextprotocol/serverInfo";

/// What the assistant is told about Mono once (`initialize` / `server/discover`).
const INSTRUCTIONS: &str = "Mono is the user's calendar (and to-do list) app on this computer. \
Times are wall-clock times in the user's time zone (every answer gives time_zone and now), written ISO 8601 without an offset: 2026-11-21T14:30; all-day events use dates, and their end is the last day. \
Find events with list_events (a range) or search_events (words); each has an id, and a repeating event's occurrence also a date — pass both to change or delete just that occurrence. \
Calendars that follow a subscription, the public holidays and calendars shared read-only can't be changed; two calendars may share a name, then name them by id. \
create_events, update_events and delete_events take up to 100 events in one call (all or nothing, one undo step); create_tasks, update_tasks and delete_tasks do the same for tasks. An all-day event's reminder on its own day is remind_at [\"09:00\"]. \
Every change shows in Mono at once and the user can undo it there.";

/// The same, for Claude in the browser or on a phone (through Mono's connector), which reaches
/// Mono on the user's computer only while it is open there.
const REMOTE: &str = "Mono runs on the user's computer and answers while it is open there (in the background is enough); when it isn't, a call says so — then ask the user to open Mono.";

/// The instructions; `remote`: as Claude hears them through the connector.
pub fn instructions(remote: bool) -> String {
    if remote {
        format!("{} {REMOTE}", INSTRUCTIONS.replacen(" on this computer", "", 1))
    } else {
        INSTRUCTIONS.to_string()
    }
}

fn versions() -> Vec<&'static str> {
    MODERN.iter().chain(LEGACY).copied().collect()
}

fn server_info() -> Value {
    json!({ "name": "mono", "title": "Mono", "version": crate::update::VERSION })
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn error_data(id: Value, code: i64, message: &str, data: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message, "data": data } })
}

/// One MCP session (one `--mcp` process).
pub struct Server {
    /// The client's name, for Settings ("Claude", "Cursor").
    client: String,
    /// `notifications/initialized` came: the legacy session may hear notifications.
    initialized: bool,
    /// The connection to the running Mono, once a tool was called.
    link: Option<link::Link>,
    /// Whether the to-do list was on when the tools were last listed (None: not listed yet).
    listed_tasks: Option<bool>,
    /// The to-do list's state as the app last reported it.
    tasks: Option<bool>,
    /// Notifications to send after the current answer.
    after: Vec<Value>,
    /// Looked for a running Mono to connect to early (once).
    looked: bool,
}

impl Default for Server {
    fn default() -> Self {
        Server::new()
    }
}

impl Server {
    pub fn new() -> Server {
        Server { client: String::new(), initialized: false, link: None, listed_tasks: None, tasks: None, after: vec![], looked: false }
    }

    /// The messages to write for one line read (answers first, then notifications).
    pub fn handle_line(&mut self, text: &str) -> Vec<Value> {
        let mut out = vec![];
        match serde_json::from_str::<Value>(text) {
            Err(_) => out.push(error(Value::Null, -32700, "Parse error")),
            // A batch (2025-03-26 allowed them): the answers in one array.
            Ok(Value::Array(batch)) => {
                if batch.is_empty() {
                    out.push(error(Value::Null, -32600, "Invalid Request: empty batch"));
                } else {
                    let answers: Vec<Value> = batch.iter().filter_map(|m| self.handle(m)).collect();
                    if !answers.is_empty() {
                        out.push(Value::Array(answers));
                    }
                }
            }
            Ok(m) => out.extend(self.handle(&m)),
        }
        out.append(&mut self.after);
        out
    }

    /// Once the client has said who it is: join a running Mono at once (never starting it),
    /// so Settings shows the assistant as connected before its first request.
    pub fn join_early(&mut self) {
        if !self.looked && self.link.is_none() && (!self.client.is_empty() || self.initialized) {
            self.looked = true;
            self.link = link::existing(&self.client);
        }
    }

    /// The answer to one message (None for notifications and for the client's responses).
    fn handle(&mut self, m: &Value) -> Option<Value> {
        let Some(obj) = m.as_object() else { return Some(error(Value::Null, -32600, "Invalid Request")) };
        let id = obj.get("id").filter(|v| !v.is_null()).cloned();
        let Some(method) = obj.get("method").and_then(|v| v.as_str()) else {
            // A response to us (we never ask anything) is ignored; anything else is malformed.
            let reply = obj.contains_key("result") || obj.contains_key("error");
            return (!reply).then(|| error(id.unwrap_or(Value::Null), -32600, "Invalid Request"));
        };
        let Some(id) = id else {
            if method == "notifications/initialized" {
                self.initialized = true;
            }
            return None;
        };
        let params = obj.get("params").cloned().unwrap_or_else(|| json!({}));
        let meta = params.get("_meta");
        let asked = meta.and_then(|m| m.get(META_VERSION)).and_then(|v| v.as_str());
        let modern = method == "server/discover" || (asked.is_some() && method != "initialize");
        if let Some(v) = asked.filter(|_| modern) {
            if !MODERN.contains(&v) {
                return Some(error_data(id, -32022, "Unsupported protocol version", json!({ "supported": versions(), "requested": v })));
            }
            if method.starts_with("tools/") && meta.and_then(|m| m.get(META_CAPS)).is_none() {
                return Some(error(id, -32602, "Invalid params: _meta must carry io.modelcontextprotocol/clientCapabilities"));
            }
            if let Some(name) = meta.and_then(|m| m.get(META_CLIENT)).and_then(client_name) {
                self.client = name;
            }
        }
        let result = match method {
            "initialize" => Ok(self.initialize(&params)),
            "ping" => Ok(json!({})),
            "server/discover" => Ok(json!({
                "supportedVersions": versions(),
                "capabilities": { "tools": {} },
                "instructions": INSTRUCTIONS,
            })),
            "tools/list" => Ok(self.tools_list()),
            "tools/call" => self.tools_call(&params),
            _ => Err((-32601, format!("Method not found: {method}"))),
        };
        Some(match result {
            Ok(mut r) => {
                if modern {
                    r["resultType"] = json!("complete");
                    r["_meta"] = json!({ META_SERVER: server_info() });
                }
                json!({ "jsonrpc": "2.0", "id": id, "result": r })
            }
            Err((code, msg)) => error(id, code, &msg),
        })
    }

    fn initialize(&mut self, params: &Value) -> Value {
        let asked = params.get("protocolVersion").and_then(|v| v.as_str()).unwrap_or("");
        let version = LEGACY.iter().find(|v| **v == asked).copied().unwrap_or(LEGACY[0]);
        if let Some(name) = params.get("clientInfo").and_then(client_name) {
            self.client = name;
        }
        eprintln!("mono --mcp: {} connected (protocol {version})", if self.client.is_empty() { "a client" } else { &self.client });
        json!({
            "protocolVersion": version,
            "capabilities": { "tools": { "listChanged": true } },
            "serverInfo": server_info(),
            "instructions": INSTRUCTIONS,
        })
    }

    /// Is the to-do list on? As the app last said, else as saved.
    fn tasks_on(&self) -> bool {
        self.tasks.unwrap_or_else(|| crate::platform::load().is_some_and(|d| d.settings.tasks_enabled))
    }

    fn tools_list(&mut self) -> Value {
        let tasks = self.tasks_on();
        self.listed_tasks = Some(tasks);
        json!({ "tools": tools::list(tasks) })
    }

    fn tools_call(&mut self, params: &Value) -> Result<Value, (i64, String)> {
        let Some(name) = params.get("name").and_then(|v| v.as_str()) else {
            return Err((-32602, "Invalid params: name is missing".into()));
        };
        let args = params.get("arguments").filter(|a| !a.is_null()).cloned().unwrap_or_else(|| json!({}));
        if !args.is_object() {
            return Err((-32602, "Invalid params: arguments must be an object".into()));
        }
        // The task tools are known even while the to-do list is off: the app says where to
        // turn it on.
        if !tools::known(name, true) {
            return Err((-32602, format!("Unknown tool: {name}")));
        }
        let (text, failed) = match self.call_app(name, &args) {
            Ok(reply) => {
                if let Some(t) = reply.get("tasks").and_then(|t| t.as_bool()) {
                    self.note_tasks(t);
                }
                if reply.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                    (reply.get("result").map(|r| r.to_string()).unwrap_or_else(|| "{}".into()), false)
                } else {
                    (reply.get("error").and_then(|e| e.as_str()).unwrap_or("Mono couldn't do that.").to_string(), true)
                }
            }
            Err(msg) => (msg, true),
        };
        Ok(json!({ "content": [{ "type": "text", "text": text }], "isError": failed }))
    }

    /// The to-do list was turned on or off since the tools were listed: tell a legacy client
    /// to list them again.
    fn note_tasks(&mut self, now_on: bool) {
        self.tasks = Some(now_on);
        if self.initialized && self.listed_tasks.is_some_and(|t| t != now_on) {
            self.listed_tasks = Some(now_on);
            self.after.push(json!({ "jsonrpc": "2.0", "method": "notifications/tools/list_changed" }));
        }
    }

    /// Run a tool in the running Mono (connecting, or starting it, first).
    fn call_app(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        // A connection that died with an app restart is found by a ping, not by a call that
        // might then have to be repeated.
        if self.link.as_mut().is_some_and(|l| !l.alive()) {
            self.link = None;
        }
        if self.link.is_none() {
            self.link = Some(link::connect(&self.client)?);
        }
        let Some(l) = self.link.as_mut() else { return Err("Mono isn't reachable.".into()) };
        match l.call(name, args) {
            Ok(v) => Ok(v),
            Err(e) => {
                self.link = None;
                let check = if tools::writes(name) { " Check with list_events whether the change was made before trying again." } else { " Try again." };
                Err(format!("The connection to Mono was lost ({e}).{check}"))
            }
        }
    }
}

/// "Claude" from `{"name": "claude-ai", "title": "Claude", …}`.
fn client_name(info: &Value) -> Option<String> {
    let s = info.get("title").or_else(|| info.get("name")).and_then(|v| v.as_str())?.trim();
    (!s.is_empty()).then(|| s.chars().take(60).collect())
}

/// Read stdin line by line until the client closes it; answer on stdout.
pub fn run() -> i32 {
    eprintln!("mono --mcp: Mono {} ready; data folder {}", crate::update::VERSION, crate::platform::data_dir().display());
    let mut server = Server::new();
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let stdout = std::io::stdout();
    let mut line = Vec::new();
    loop {
        line.clear();
        match input.read_until(b'\n', &mut line) {
            Ok(0) => return 0,
            Ok(_) => {}
            Err(e) => {
                eprintln!("mono --mcp: can't read stdin: {e}");
                return 1;
            }
        }
        let text = String::from_utf8_lossy(&line);
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let mut out = stdout.lock();
        for m in server.handle_line(text) {
            // Value's Display is compact JSON: one line, newlines inside strings escaped.
            if writeln!(out, "{m}").is_err() {
                return 0;
            }
        }
        if out.flush().is_err() {
            return 0;
        }
        drop(out);
        // After the answer is out, so the handshake never waits on it.
        server.join_early();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(s: &mut Server, msg: Value) -> Value {
        let mut out = s.handle_line(&msg.to_string());
        assert_eq!(out.len(), 1, "{out:?}");
        out.remove(0)
    }

    #[test]
    fn legacy_handshake_agrees_on_a_version() {
        let mut s = Server::new();
        let r = one(&mut s, json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "claude-ai", "version": "1" } } }));
        assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(r["result"]["capabilities"]["tools"]["listChanged"], true);
        assert_eq!(r["result"]["serverInfo"]["name"], "mono");
        assert!(r["result"].get("resultType").is_none());
        assert_eq!(s.client, "claude-ai");
        // A version we don't speak: our newest.
        let r = one(&mut s, json!({ "jsonrpc": "2.0", "id": 2, "method": "initialize", "params": { "protocolVersion": "2099-01-01" } }));
        assert_eq!(r["result"]["protocolVersion"], LEGACY[0]);
        // Notifications get no answer.
        assert!(s.handle_line(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string()).is_empty());
        assert!(s.initialized);
        let p = one(&mut s, json!({ "jsonrpc": "2.0", "id": "p", "method": "ping" }));
        assert_eq!(p, json!({ "jsonrpc": "2.0", "id": "p", "result": {} }));
    }

    #[test]
    fn modern_requests_carry_their_version() {
        let mut s = Server::new();
        let meta = json!({ META_VERSION: "2026-07-28", META_CAPS: {}, META_CLIENT: { "name": "x", "title": "Cursor" } });
        let d = one(&mut s, json!({ "jsonrpc": "2.0", "id": 1, "method": "server/discover", "params": { "_meta": meta } }));
        assert_eq!(d["result"]["resultType"], "complete");
        assert_eq!(d["result"]["supportedVersions"][0], "2026-07-28");
        assert_eq!(d["result"]["_meta"][META_SERVER]["name"], "mono");
        let l = one(&mut s, json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": { "_meta": meta } }));
        assert_eq!(l["result"]["resultType"], "complete");
        assert!(l["result"]["tools"].as_array().unwrap().len() >= 11);
        assert_eq!(s.client, "Cursor");
        // An unknown version is refused with ours listed; missing capabilities are invalid.
        let bad = one(&mut s, json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list", "params": { "_meta": { META_VERSION: "1900-01-01", META_CAPS: {} } } }));
        assert_eq!(bad["error"]["code"], -32022);
        assert_eq!(bad["error"]["data"]["requested"], "1900-01-01");
        let caps = one(&mut s, json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/list", "params": { "_meta": { META_VERSION: "2026-07-28" } } }));
        assert_eq!(caps["error"]["code"], -32602);
    }

    #[test]
    fn malformed_input_gets_json_rpc_errors() {
        let mut s = Server::new();
        assert_eq!(s.handle_line("{not json")[0]["error"]["code"], -32700);
        assert_eq!(s.handle_line("[]")[0]["error"]["code"], -32600);
        assert_eq!(one(&mut s, json!({ "jsonrpc": "2.0", "id": 5, "method": "resources/list" }))["error"]["code"], -32601);
        assert_eq!(one(&mut s, json!({ "jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": { "name": "nope" } }))["error"]["code"], -32602);
        // A batch: one array of answers, the notification left out.
        let out = s.handle_line(&json!([{ "jsonrpc": "2.0", "id": 7, "method": "ping" }, { "jsonrpc": "2.0", "method": "notifications/initialized" }]).to_string());
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].as_array().unwrap().len(), 1);
        // A response from the client is ignored.
        assert!(s.handle_line(&json!({ "jsonrpc": "2.0", "id": 9, "result": {} }).to_string()).is_empty());
    }

    #[test]
    fn turning_the_to_do_list_on_tells_the_client() {
        let mut s = Server::new();
        s.initialized = true;
        s.tasks = Some(false);
        let _ = s.tools_list();
        s.note_tasks(false);
        assert!(s.after.is_empty());
        s.note_tasks(true);
        assert_eq!(s.after.len(), 1);
        assert_eq!(s.after[0]["method"], "notifications/tools/list_changed");
        s.note_tasks(true);
        assert_eq!(s.after.len(), 1, "once");
    }
}
