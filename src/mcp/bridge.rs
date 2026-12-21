//! The running app's end of the assistants' connection (`link` is the `--mcp` end).
//!
//! A thread listens on 127.0.0.1, on a port the system picks, and writes that port and a fresh
//! token to the token file in the data folder. Each connection gets a thread that reads one
//! JSON line per call; the calls themselves run on the UI thread, in a task of the main window
//! ([`use_bridge`]), through the app's own `commit`: saved, synced, shown at once, one undo
//! step, with a toast. Nothing here wakes while no assistant talks to Mono: the threads wait
//! in accept / read, the task on its channel.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::NaiveDateTime;
use dioxus::prelude::*;
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};

use super::tools::{self, Change, Ctx, Done, Plan};
use crate::state::App;

/// What the connection threads hand to the UI thread.
enum Msg {
    Hello { conn: u64, client: String },
    Bye { conn: u64 },
    Call { conn: u64, tool: String, args: Value, reply: oneshot::Sender<Value> },
}

/// What Settings → Data → AI assistants shows.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Status {
    /// The assistants connected now: (connection, name).
    pub clients: Vec<(u64, String)>,
    /// The last call that was let through: when (Mono's clock) and from whom.
    pub last: Option<(NaiveDateTime, String)>,
}

pub static STATUS: GlobalSignal<Status> = Signal::global(Status::default);

/// At most this many assistants at once (each is a thread waiting on its connection).
const MAX_CONNS: usize = 16;
/// A call is never this long.
const MAX_LINE: u64 = 1 << 20;

/// Called once from the main window: start listening, and run the calls that come in.
pub fn use_bridge(app: App) {
    use_hook(move || {
        let (tx, mut rx) = mpsc::unbounded_channel::<Msg>();
        if let Err(e) = std::thread::Builder::new().name("mono-mcp".into()).spawn(move || listen(tx)) {
            eprintln!("mono: AI assistants can't connect: {e}");
        }
        spawn(async move {
            while let Some(m) = rx.recv().await {
                on_msg(app, m);
            }
        });
    });
}

fn listen(tx: mpsc::UnboundedSender<Msg>) {
    let l = match TcpListener::bind(("127.0.0.1", 0)) {
        Ok(l) => l,
        Err(e) => return eprintln!("mono: AI assistants can't connect: {e}"),
    };
    let (Ok(addr), Some(token)) = (l.local_addr(), new_token()) else { return };
    if let Err(e) = write_ticket(addr.port(), &token) {
        return eprintln!("mono: AI assistants can't connect (token file: {e})");
    }
    let token = Arc::new(token);
    static OPEN: AtomicUsize = AtomicUsize::new(0);
    for s in l.incoming() {
        let s = match s {
            Ok(s) => s,
            // Out of file handles or similar: don't spin on it.
            Err(_) => {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
        };
        if OPEN.load(Ordering::Relaxed) >= MAX_CONNS {
            continue;
        }
        OPEN.fetch_add(1, Ordering::Relaxed);
        let (tx, token) = (tx.clone(), token.clone());
        let started = std::thread::Builder::new().name("mono-mcp-conn".into()).spawn(move || {
            serve(s, &token, &tx);
            OPEN.fetch_sub(1, Ordering::Relaxed);
        });
        if started.is_err() {
            OPEN.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

/// 32 random bytes as hex.
fn new_token() -> Option<String> {
    let mut b = [0u8; 32];
    getrandom::getrandom(&mut b).ok()?;
    Some(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// Equal, in a time that doesn't depend on where they differ.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// The token file, readable by this user alone; replaced in one step (a reader never sees
/// half of it).
fn write_ticket(port: u16, token: &str) -> std::io::Result<()> {
    let dir = crate::platform::data_dir();
    let path = dir.join(super::TOKEN_FILE);
    let tmp = dir.join(format!("{}.tmp", super::TOKEN_FILE));
    let _ = std::fs::remove_file(&tmp);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(&tmp)?;
    f.write_all(json!({ "port": port, "token": token, "pid": std::process::id(), "version": crate::update::VERSION }).to_string().as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, &path)
}

/// One line of JSON, or None when the connection ends (or sends something that isn't).
fn read_json(r: &mut BufReader<TcpStream>) -> Option<Value> {
    let mut line = Vec::new();
    let n = r.by_ref().take(MAX_LINE).read_until(b'\n', &mut line).ok()?;
    if n == 0 || !line.ends_with(b"\n") {
        return None;
    }
    serde_json::from_slice(&line).ok()
}

/// One assistant's connection: the token first, then calls until it closes.
fn serve(s: TcpStream, token: &str, tx: &mpsc::UnboundedSender<Msg>) {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let _ = s.set_nodelay(true);
    // The token comes at once, or the connection goes.
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    let Ok(mut w) = s.try_clone() else { return };
    let mut r = BufReader::new(s);
    let Some(hello) = read_json(&mut r) else { return };
    if !same(hello.get("token").and_then(|t| t.as_str()).unwrap_or(""), token) {
        let _ = writeln!(w, "{}", json!({ "ok": false, "error": "This isn't Mono's token." }));
        return;
    }
    let client: String = hello.get("client").and_then(|c| c.as_str()).unwrap_or("").trim().chars().take(60).collect();
    let conn = NEXT.fetch_add(1, Ordering::Relaxed);
    if writeln!(w, "{}", json!({ "ok": true, "mono": crate::update::VERSION })).is_err() {
        return;
    }
    let _ = r.get_ref().set_read_timeout(None);
    let _ = tx.send(Msg::Hello { conn, client });
    while let Some(req) = read_json(&mut r) {
        let out = if req.get("ping").is_some() {
            json!({ "pong": 1 })
        } else {
            let tool = req.get("tool").and_then(|t| t.as_str()).unwrap_or("").to_string();
            let args = req.get("args").cloned().unwrap_or_else(|| json!({}));
            let (reply, answer) = oneshot::channel();
            if tx.send(Msg::Call { conn, tool, args, reply }).is_err() {
                break;
            }
            let mut out = answer.blocking_recv().unwrap_or_else(|_| json!({ "ok": false, "error": "Mono is quitting." }));
            out["id"] = req.get("id").cloned().unwrap_or(Value::Null);
            out
        };
        if writeln!(w, "{out}").is_err() {
            break;
        }
    }
    let _ = tx.send(Msg::Bye { conn });
}

fn on_msg(app: App, m: Msg) {
    match m {
        Msg::Hello { conn, client } => STATUS.write().clients.push((conn, client)),
        Msg::Bye { conn } => STATUS.write().clients.retain(|c| c.0 != conn),
        Msg::Call { conn, tool, args, reply } => {
            let out = handle(app, &tool, &args);
            if out.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                let who = STATUS.peek().clients.iter().find(|c| c.0 == conn).map(|c| c.1.clone()).unwrap_or_default();
                STATUS.write().last = Some((crate::platform::now(), who));
            }
            let _ = reply.send(out);
        }
    }
}

/// The time zone the clock runs in, by name ("" if unknown).
fn zone_name(app: App) -> String {
    app.data.peek().settings.time_zone.clone().or_else(crate::platform::system_time_zone).unwrap_or_default()
}

/// Run one call: `{"ok": true, "result": …}` or `{"ok": false, "error": "…"}`, and whether
/// the to-do list is on (the tools offered depend on it).
pub(crate) fn handle(app: App, tool: &str, args: &Value) -> Value {
    let (allowed, tasks, lang) = {
        let s = &app.data.peek().settings;
        (s.mcp_enabled, s.tasks_enabled, s.lang)
    };
    let fail = |e: &str| json!({ "ok": false, "error": e, "tasks": tasks });
    if !allowed {
        return fail(super::OFF);
    }
    let ctx = Ctx {
        now: crate::platform::now(),
        lang,
        default_cal: app.default_calendar(Some(crate::model::Category::Work)),
        zone: zone_name(app),
        from_utc: crate::platform::utc_to_clock,
    };
    // Round 45 — planning only reads; a request it can't cope with (a number out of every
    // range) is refused, and never takes Mono down with it.
    let planned = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| tools::plan(&app.data.peek(), &ctx, tool, args)))
        .unwrap_or_else(|_| Err("Mono couldn't read that request: check its dates and numbers, then try again.".into()));
    let result = match planned {
        Err(e) => return fail(&e),
        Ok(Plan::Answer(v)) => v,
        Ok(p) => {
            let mut done = None;
            app.commit(|d| done = tools::apply(d, p, ctx.now));
            let Some(done) = done else { return fail("That changed in Mono meanwhile. Look it up again and retry.") };
            after_change(app, &done);
            tools::answer(&app.data.peek(), &ctx, &done)
        }
    };
    json!({ "ok": true, "result": result, "tasks": app.data.peek().settings.tasks_enabled })
}

/// The change is in: show it (its calendar if hidden, the new event's arrival) and say so,
/// with Undo. No sound: the user didn't click anything.
fn after_change(app: App, done: &Done) {
    let t = crate::i18n::tr(app.data.peek().settings.lang);
    let mut title = if done.title.trim().is_empty() { t.new_event.to_string() } else { done.title.clone() };
    // Several at once (create_events, and Round 45's update_events, delete_events and bulk
    // task tools): the first one's title and how many more, "Physics +19".
    let more = done.more.len() + done.parts.len().saturating_sub(1);
    if more > 0 {
        title = format!("{title} +{more}");
    }
    let msg = match done.change {
        Change::Added | Change::AddedSeveral => t.mcp_added,
        Change::Changed => t.mcp_changed,
        Change::Deleted => t.mcp_deleted,
        Change::TaskAdded => t.mcp_task_added,
        Change::TaskDone => t.mcp_task_done,
        Change::TaskChanged => t.mcp_task_changed,
        Change::TaskDeleted => t.mcp_task_deleted,
    };
    // Every calendar the new or changed events are in shows.
    let shown: Vec<crate::model::Id> = {
        let d = app.data.peek();
        let mut v: Vec<crate::model::Id> = vec![];
        if matches!(done.change, Change::Added | Change::Changed | Change::AddedSeveral) {
            v.push(done.calendar);
        }
        v.extend(done.more.iter().filter_map(|id| d.event(*id).map(|e| e.calendar)));
        v.extend(done.parts.iter().filter(|p| p.change == Change::Changed).map(|p| p.calendar));
        v.sort_unstable();
        v.dedup();
        v
    };
    for c in shown {
        app.reveal_calendar(c);
    }
    if matches!(done.change, Change::Added | Change::AddedSeveral) {
        app.mark_born(done.id);
    }
    // A selected event that was deleted or moved: the card follows (or closes).
    app.fix_selection();
    app.notify(msg.replace("{t}", &title), true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_random_and_compared_whole() {
        let a = new_token().unwrap();
        let b = new_token().unwrap();
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
        assert!(same(&a, &a.clone()));
        assert!(!same(&a, &b));
        assert!(!same(&a, &a[..63]));
        assert!(!same("", &a));
    }
}
