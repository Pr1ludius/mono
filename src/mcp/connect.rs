//! Round 44 — Claude in the browser and on the phone: this Mono's link to Mono's connector
//! (connect.monocalendar.app, the Worker in connect/).
//!
//! The user adds https://connect.monocalendar.app/mcp to Claude once (Settings → Connectors)
//! and types the code Mono shows. From then on a thread here keeps one WebSocket open to the
//! connector; a tool call from Claude — on claude.ai, in the Claude apps, on a phone — arrives
//! on it and runs in the window exactly like a call from `Mono --mcp` ([`bridge::handle`]: the
//! same tools, the same Settings switch, the same toast and undo), and the answer goes back.
//! Nothing listens here: the connection goes out, as the sync's does.
//!
//! The socket waits in a blocking read: nothing wakes while Claude is quiet but a ping every
//! 40 s (Cloudflare closes a WebSocket that carries nothing for about 100 s). Its pong also
//! tells a dead connection (a network gone to sleep) from a quiet one. What Mono has to tell
//! the connector — "show me a pairing code", "forget me" — goes in the hello it sends; the UI
//! changes what the hello says and "kicks" the socket (shuts it down; the thread connects again
//! at once and says hello), so there is one writer and one channel.
//!
//! Per device, never synced: `connector.json` in the data folder (readable by this user alone)
//! holds the account id and the key this Mono proves itself with. The connector keeps only
//! hashes of them, and no calendar data.

use std::io::ErrorKind;
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use chrono::NaiveDateTime;
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};
use tungstenite::client::IntoClientRequest;
use tungstenite::handshake::HandshakeError;
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::Message;

use super::{bridge, server, tools};
use crate::state::App;

/// The file in the data folder.
const FILE: &str = "connector.json";
/// A ping this often; a connection whose last ping got no pong by the next one is dead.
const PING: Duration = Duration::from_secs(40);
/// Waits between failed attempts (then the last one again).
const BACKOFF: [u64; 8] = [1, 2, 5, 10, 30, 60, 120, 300];

/// The connector's address: Mono's own, or `MONO_CONNECT_URL` (a test server, e.g.
/// http://127.0.0.1:8787 from `npx wrangler dev`).
pub fn base() -> String {
    std::env::var("MONO_CONNECT_URL").ok().filter(|u| u.starts_with("http")).map(|u| u.trim_end_matches('/').to_string()).unwrap_or_else(|| crate::links::CONNECT.to_string())
}

/// What the user pastes into Claude.
pub fn mcp_url() -> String {
    format!("{}/mcp", base())
}

/// Who this Mono is to the connector.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Creds {
    acct: String,
    key: String,
    /// The user turned the link off; the connector hasn't heard yet.
    #[serde(default)]
    forget: bool,
}

impl Creds {
    fn new() -> Option<Creds> {
        let mut b = [0u8; 16 + 43];
        getrandom::getrandom(&mut b).ok()?;
        const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        Some(Creds {
            acct: b[..16].iter().map(|x| format!("{x:02x}")).collect(),
            // 43 characters of 6 random bits each (258 bits).
            key: b[16..].iter().map(|x| B64[(x & 63) as usize] as char).collect(),
            forget: false,
        })
    }
}

fn load() -> Option<Creds> {
    let text = std::fs::read_to_string(crate::platform::data_dir().join(FILE)).ok()?;
    serde_json::from_str::<Creds>(&text).ok().filter(|c| c.acct.len() == 32 && c.key.len() == 43)
}

/// Readable by this user alone; replaced in one step.
fn save(c: &Creds) -> bool {
    use std::io::Write;
    let dir = crate::platform::data_dir();
    let tmp = dir.join(format!("{FILE}.tmp"));
    let _ = std::fs::remove_file(&tmp);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let ok = o.open(&tmp).and_then(|mut f| {
        f.write_all(serde_json::to_string(c).unwrap_or_default().as_bytes())?;
        f.sync_all()
    });
    ok.is_ok() && std::fs::rename(&tmp, dir.join(FILE)).is_ok()
}

fn remove(acct: &str) {
    if load().is_some_and(|c| c.acct == acct) {
        let _ = std::fs::remove_file(crate::platform::data_dir().join(FILE));
    }
}

/// What Settings shows.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Link {
    /// Set up on this device (and not being turned off).
    pub on: bool,
    pub net: Net,
    /// The clients linked now ("Claude").
    pub linked: Vec<String>,
    /// The same with when each was (last) linked, as the connector says: a new one in a hello's
    /// answer while pairing means Claude was linked while the connection was down.
    pub since: Vec<(String, i64)>,
    /// Waiting for the user to link Claude: the code to type, and until when (Unix ms).
    pub pairing: bool,
    pub code: Option<(String, i64)>,
    /// The last call that went through.
    pub last: Option<NaiveDateTime>,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Net {
    #[default]
    Idle,
    Connecting,
    Online,
    /// The last attempt failed; the thread tries again.
    Offline,
    /// The connector didn't know this Mono's key any more: set it up again.
    Reset,
}

pub static LINK: GlobalSignal<Link> = Signal::global(Link::default);

/// What the thread tells the window.
enum Event {
    Net(Net),
    Hi { linked: Vec<(String, i64)>, code: Option<(String, i64)> },
    /// The linked clients now; `joined`: one was linked just now.
    Linked { clients: Vec<(String, i64)>, joined: bool },
    Call { tool: String, args: Value, reply: oneshot::Sender<Value> },
    Reset(String),
    Forgotten(String),
}

/// What the next hello says.
#[derive(Clone, Default)]
struct Want {
    creds: Option<Creds>,
    /// Version, tools, instructions.
    hello: Value,
    /// Show a pairing code: "keep" (the current one if it has time left) or "new".
    pair: Option<&'static str>,
    /// Changed each time the above changes: a live connection says hello again.
    gen: u64,
}

struct Shared {
    want: Mutex<Want>,
    wake: Condvar,
    /// The live connection's socket, to shut down (a kick).
    sock: Mutex<Option<TcpStream>>,
    /// A call is running: a kick waits (the answer must get out), the thread re-hellos after.
    busy: AtomicBool,
}

fn shared() -> &'static Arc<Shared> {
    static S: OnceLock<Arc<Shared>> = OnceLock::new();
    S.get_or_init(|| Arc::new(Shared { want: Mutex::new(Want::default()), wake: Condvar::new(), sock: Mutex::new(None), busy: AtomicBool::new(false) }))
}

/// Change what the hello says and get it to the connector now.
fn change(f: impl FnOnce(&mut Want)) {
    let s = shared();
    if let Ok(mut w) = s.want.lock() {
        f(&mut w);
        w.gen += 1;
    }
    s.wake.notify_all();
    if !s.busy.load(Ordering::SeqCst) {
        if let Some(sock) = s.sock.lock().ok().and_then(|mut g| g.take()) {
            let _ = sock.shutdown(Shutdown::Both);
        }
    }
}

/// The hello's fixed part: this Mono, its tools (the task tools only while the to-do list
/// is on), every tool name it knows, and what Claude should know.
fn hello_for(tasks: bool) -> Value {
    let names: Vec<Value> = tools::list(true).iter().map(|t| t["name"].clone()).collect();
    json!({
        "app": crate::update::VERSION,
        "device": if cfg!(windows) { "Windows" } else { "Mac" },
        "tools": tools::list(tasks),
        "names": names,
        "instructions": server::instructions(true),
        "tasks": tasks,
    })
}

/// Called once from the main window: the link runs while it is set up.
pub fn use_connector(app: App) {
    use_hook(move || {
        let creds = load();
        let tasks = app.data.peek().settings.tasks_enabled;
        if let Ok(mut w) = shared().want.lock() {
            w.hello = hello_for(tasks);
            w.creds = creds.clone();
        }
        LINK.write().on = creds.as_ref().is_some_and(|c| !c.forget);
        let (tx, mut rx) = mpsc::unbounded_channel::<Event>();
        if let Err(e) = std::thread::Builder::new().name("mono-connect".into()).spawn(move || run(shared().clone(), tx)) {
            eprintln!("mono: Claude can't reach Mono: {e}");
        }
        spawn(async move {
            while let Some(e) = rx.recv().await {
                on_event(app, e);
            }
        });
    });
    // The tools Claude sees follow the to-do list switch.
    use_effect(move || {
        let tasks = app.data.read().settings.tasks_enabled;
        let now = shared().want.lock().ok().map(|w| w.hello["tasks"] == tasks);
        if now == Some(false) {
            change(|w| w.hello = hello_for(tasks));
        }
    });
}

fn on_event(app: App, e: Event) {
    match e {
        Event::Net(n) => {
            if LINK.peek().net != n {
                LINK.write().net = n;
            }
        }
        Event::Hi { linked, code } => {
            // Linked while the connection was down (the "joined" message went nowhere).
            let joined = {
                let l = LINK.peek();
                l.pairing && linked.iter().any(|c| !l.since.contains(c))
            };
            {
                let mut l = LINK.write();
                l.net = Net::Online;
                if l.pairing && !joined {
                    l.code = code;
                }
            }
            if let Ok(mut w) = shared().want.lock() {
                // One new code was asked for; a reconnect keeps it.
                if w.pair == Some("new") {
                    w.pair = Some("keep");
                }
            }
            // (The connector made a code for this hello: it has to hear that none is shown.)
            on_linked(app, linked, joined, true);
        }
        Event::Linked { clients, joined } => on_linked(app, clients, joined, false),
        Event::Call { tool, args, reply } => {
            let out = bridge::handle(app, &tool, &args);
            if out.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                LINK.write().last = Some(crate::platform::now());
            }
            let _ = reply.send(out);
        }
        Event::Reset(acct) => {
            remove(&acct);
            *LINK.write() = Link { net: Net::Reset, ..Link::default() };
        }
        Event::Forgotten(acct) => {
            remove(&acct);
            if !LINK.peek().on {
                *LINK.write() = Link::default();
            }
        }
    }
}

/// Who is linked now; `joined`: Claude was linked just now, and the pairing ends. The connector
/// forgot the code Claude used; with `tell`, a hello says no code is shown any more (it forgets
/// one it made since).
fn on_linked(app: App, clients: Vec<(String, i64)>, joined: bool, tell: bool) {
    let done = joined && LINK.peek().pairing;
    {
        let mut l = LINK.write();
        l.linked = clients.iter().map(|(c, _)| c.clone()).collect();
        l.since = clients;
        if done {
            l.pairing = false;
            l.code = None;
        }
    }
    if done {
        if tell {
            change(|w| w.pair = None);
        } else if let Ok(mut w) = shared().want.lock() {
            w.pair = None;
        }
        app.notify(app.t().conn_linked_toast, false);
    }
}

/// "Link Claude": set up (the first time) and show a pairing code. AI assistants must be
/// allowed for Claude's calls to go through, so this allows them.
pub fn link_claude(app: App) {
    let already = LINK.peek().on;
    if !app.data.peek().settings.mcp_enabled {
        crate::state::user_changed();
        let mut data = app.data;
        data.write().settings.mcp_enabled = true;
    }
    if already {
        change(|w| w.pair = Some("keep"));
    } else {
        let Some(c) = Creds::new().filter(save) else {
            app.notify(app.t().conn_failed, false);
            return;
        };
        change(|w| {
            w.creds = Some(c);
            w.pair = Some("keep");
        });
    }
    let mut l = LINK.write();
    l.on = true;
    l.pairing = true;
    if l.net == Net::Reset || l.net == Net::Idle {
        l.net = Net::Connecting;
    }
}

/// The code ran out, or the user wants another.
pub fn new_code() {
    LINK.write().code = None;
    change(|w| w.pair = Some("new"));
}

/// Stop showing the code (Claude was linked before, or the user changed their mind).
pub fn stop_pairing() {
    if LINK.peek().linked.is_empty() {
        turn_off();
        return;
    }
    let mut l = LINK.write();
    l.pairing = false;
    l.code = None;
    drop(l);
    // The hello without "pair" makes the connector forget the code at once.
    change(|w| w.pair = None);
}

/// Unlink: the connector forgets this Mono and Claude's tokens; Claude hears it's unlinked.
pub fn turn_off() {
    let creds = shared().want.lock().ok().and_then(|w| w.creds.clone());
    if let Some(mut c) = creds {
        c.forget = true;
        let _ = save(&c);
        change(|w| {
            w.creds = Some(c);
            w.pair = None;
        });
    }
    *LINK.write() = Link::default();
}

// ---------------------------------------------------------------------------------------------
// The thread

/// How one connection ended.
enum Ended {
    /// Failed before it was up (unreachable, refused for now): wait, then again.
    Failed,
    /// It was up and went down after `lasted`.
    Lost(Duration),
    /// What to say changed: connect again at once.
    Kicked,
    /// The connector doesn't know this key (a room forgotten, or someone else's).
    Refused,
    /// The connector forgot this Mono, as asked.
    Forgotten,
}

fn run(s: Arc<Shared>, tx: mpsc::UnboundedSender<Event>) {
    let mut tries = 0usize;
    let mut was_online = false;
    loop {
        let want = {
            let Ok(mut w) = s.want.lock() else { return };
            while w.creds.is_none() {
                let Ok(next) = s.wake.wait(w) else { return };
                w = next;
            }
            w.clone()
        };
        let Some(creds) = want.creds.clone() else { continue };
        if tries == 0 && !was_online && tx.send(Event::Net(Net::Connecting)).is_err() {
            return;
        }
        let ended = session(&s, &tx, &want, &creds, &mut was_online);
        match ended {
            Ended::Kicked => {
                tries = 0;
                continue;
            }
            Ended::Refused | Ended::Forgotten => {
                if let Ok(mut w) = s.want.lock() {
                    if w.creds.as_ref().is_some_and(|c| c.acct == creds.acct) {
                        w.creds = None;
                        w.pair = None;
                    }
                }
                was_online = false;
                tries = 0;
                let acct = creds.acct.clone();
                let e = if matches!(ended, Ended::Forgotten) || creds.forget { Event::Forgotten(acct) } else { Event::Reset(acct) };
                if tx.send(e).is_err() {
                    return;
                }
                continue;
            }
            Ended::Lost(lasted) => {
                // A long, good connection that dropped: try again at once.
                if lasted > Duration::from_secs(60) {
                    tries = 0;
                }
            }
            Ended::Failed => {
                was_online = false;
                if tx.send(Event::Net(Net::Offline)).is_err() {
                    return;
                }
            }
        }
        // Wait, unless what to say changes (or the user asks to try again) meanwhile.
        let secs = BACKOFF[tries.min(BACKOFF.len() - 1)];
        tries += 1;
        let jitter = crate::platform::random_u64() % (secs * 250 + 1);
        let until = Instant::now() + Duration::from_millis(secs * 1000 + jitter);
        let Ok(mut w) = s.want.lock() else { return };
        while w.gen == want.gen {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let Ok((next, _)) = s.wake.wait_timeout(w, left) else { return };
            w = next;
        }
        if w.gen != want.gen {
            tries = 0;
        }
    }
}

/// The first of `host:port`'s addresses that answers.
fn dial(host: &str, port: u16) -> Option<TcpStream> {
    let addrs = (host, port).to_socket_addrs().ok()?;
    addrs.into_iter().find_map(|a| TcpStream::connect_timeout(&a, Duration::from_secs(10)).ok())
}

fn session(s: &Shared, tx: &mpsc::UnboundedSender<Event>, want: &Want, creds: &Creds, was_online: &mut bool) -> Ended {
    let base = base();
    let tls = base.starts_with("https://");
    let rest = base.split_once("://").map(|x| x.1).unwrap_or("");
    let (host, port) = match rest.rsplit_once(':') {
        Some((h, p)) if p.parse::<u16>().is_ok() => (h.to_string(), p.parse().unwrap_or(443)),
        _ => (rest.to_string(), if tls { 443 } else { 80 }),
    };
    let Some(sock) = dial(&host, port) else { return Ended::Failed };
    let _ = sock.set_nodelay(true);
    let _ = sock.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = sock.set_write_timeout(Some(Duration::from_secs(15)));
    let Ok(handle) = sock.try_clone() else { return Ended::Failed };
    let url = format!("{}/link?acct={}", if tls { base.replacen("https", "wss", 1) } else { base.replacen("http", "ws", 1) }, creds.acct);
    let Ok(mut req) = url.as_str().into_client_request() else { return Ended::Failed };
    let Ok(protocols) = format!("mono-link-1, key.{}", creds.key).parse() else { return Ended::Failed };
    req.headers_mut().insert("Sec-WebSocket-Protocol", protocols);
    let mut ws = match tungstenite::client_tls_with_config(req, sock, None, None) {
        Ok((ws, _)) => ws,
        Err(HandshakeError::Failure(tungstenite::Error::Http(r))) if r.status() == 403 => return Ended::Refused,
        Err(_) => return Ended::Failed,
    };
    // From now on a quiet interval ends a read (time to ping), and a kick shuts the socket
    // down; one that came while connecting is seen below.
    let _ = handle.set_read_timeout(Some(PING));
    if let Ok(mut g) = s.sock.lock() {
        *g = Some(handle);
    }
    let up = Instant::now();
    let mut said = want.gen;
    let hello = |w: &Want| -> Message {
        if w.creds.as_ref().is_some_and(|c| c.forget) {
            return Message::text(json!({ "hello": { "forget": true } }).to_string());
        }
        let mut h = w.hello.clone();
        if let Some(p) = w.pair {
            h["pair"] = if p == "new" { json!("new") } else { json!(true) };
        }
        Message::text(json!({ "hello": h }).to_string())
    };
    if ws.send(hello(want)).is_err() {
        return Ended::Failed;
    }
    let mut pinged = false;
    let ended = loop {
        // What to say changed while a call ran: say hello again on this connection.
        if let Ok(w) = s.want.lock() {
            if w.gen != said {
                if w.creds.as_ref().map(|c| &c.acct) != Some(&creds.acct) {
                    break Ended::Kicked;
                }
                said = w.gen;
                let m = hello(&w);
                drop(w);
                if ws.send(m).is_err() {
                    break Ended::Kicked;
                }
            }
        }
        match ws.read() {
            Ok(Message::Text(t)) => {
                pinged = false;
                let Ok(m) = serde_json::from_str::<Value>(t.as_str()) else { continue };
                if let Some(hi) = m.get("hi") {
                    *was_online = true;
                    let code = hi.get("pair").filter(|p| !p.is_null()).and_then(|p| Some((p.get("code")?.as_str()?.to_string(), p.get("exp")?.as_i64()?)));
                    if tx.send(Event::Hi { linked: clients(hi.get("linked")), code }).is_err() {
                        break Ended::Kicked;
                    }
                } else if let Some(l) = m.get("linked") {
                    let joined = m.get("joined").and_then(|j| j.as_str()).is_some();
                    let _ = tx.send(Event::Linked { clients: clients(Some(l)), joined });
                } else if let Some(c) = m.get("call") {
                    let id = c.get("id").cloned().unwrap_or(Value::Null);
                    let tool = c.get("tool").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let args = c.get("args").cloned().unwrap_or_else(|| json!({}));
                    let (reply, answer) = oneshot::channel();
                    s.busy.store(true, Ordering::SeqCst);
                    let sent = tx.send(Event::Call { tool, args, reply }).is_ok();
                    let mut out = if sent { answer.blocking_recv().unwrap_or_else(|_| json!({ "ok": false, "error": "Mono is quitting." })) } else { json!({ "ok": false, "error": "Mono is quitting." }) };
                    s.busy.store(false, Ordering::SeqCst);
                    out["id"] = id;
                    if ws.send(Message::text(json!({ "reply": out }).to_string())).is_err() {
                        break Ended::Lost(up.elapsed());
                    }
                }
            }
            Ok(Message::Close(frame)) => {
                break match frame.map(|f| f.code) {
                    Some(CloseCode::Library(4100)) => Ended::Forgotten,
                    _ => Ended::Lost(up.elapsed()),
                };
            }
            Ok(Message::Ping(_)) => {
                // tungstenite queued the pong; send it now.
                pinged = false;
                let _ = ws.flush();
            }
            Ok(_) => pinged = false,
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                // Quiet for a whole interval: ping; a ping still unanswered means it's dead.
                if pinged || ws.send(Message::Ping(Default::default())).is_err() {
                    break Ended::Lost(up.elapsed());
                }
                pinged = true;
            }
            Err(_) => {
                let kicked = s.want.lock().map(|w| w.gen != said).unwrap_or(false);
                break if kicked { Ended::Kicked } else { Ended::Lost(up.elapsed()) };
            }
        }
    };
    if let Ok(mut g) = s.sock.lock() {
        *g = None;
    }
    ended
}

/// [("Claude", since), …] from `[{ "client": "Claude", "since": … }]`.
fn clients(v: Option<&Value>) -> Vec<(String, i64)> {
    v.and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|c| Some((c.get("client")?.as_str()?.chars().take(60).collect(), c.get("since").and_then(|s| s.as_i64()).unwrap_or(0)))).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_are_random_and_well_formed() {
        let a = Creds::new().unwrap();
        let b = Creds::new().unwrap();
        assert_eq!(a.acct.len(), 32);
        assert!(a.acct.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert_eq!(a.key.len(), 43);
        assert!(a.key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_'));
        assert_ne!(a.acct, b.acct);
        assert_ne!(a.key, b.key);
        assert!(!a.forget);
    }

    #[test]
    fn the_hello_names_every_tool() {
        let h = hello_for(false);
        let names: Vec<&str> = h["names"].as_array().unwrap().iter().filter_map(|n| n.as_str()).collect();
        assert!(names.contains(&"create_event") && names.contains(&"create_task"));
        let offered: Vec<&str> = h["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
        assert!(!offered.contains(&"create_task"), "the to-do tools only while the list is on");
        assert!(hello_for(true)["tools"].as_array().unwrap().iter().any(|t| t["name"] == "create_task"));
        assert!(h["instructions"].as_str().unwrap().contains("Mono"));
    }

    #[test]
    fn linked_clients_are_read_leniently() {
        assert_eq!(clients(Some(&json!([{ "client": "Claude", "since": 1 }, { "nope": 1 }]))), vec![("Claude".to_string(), 1)]);
        assert!(clients(None).is_empty());
        assert!(clients(Some(&json!("x"))).is_empty());
    }
}
