//! The `--mcp` process's end of the connection to the running Mono (`bridge` is the other
//! end): TCP to 127.0.0.1 on the port in the token file, opened with the token, then one JSON
//! line per call and one per answer.
//!
//! When Mono isn't running it is started in the background — but only while the user allows
//! assistants (read from the saved settings), so an assistant never brings up a Mono that
//! would only refuse it.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{json, Value};

/// Connecting to a port on this computer is instant; this only bounds a stuck one.
const CONNECT: Duration = Duration::from_millis(600);
/// The longest a call may take (a call is milliseconds; this is for a Mono that hangs).
const CALL: Duration = Duration::from_secs(30);
/// How long a freshly started Mono may take until it answers.
const START: Duration = Duration::from_secs(25);
/// An answer is never this long (a year of events is well under it).
const MAX_LINE: u64 = 64 << 20;

/// The token file's contents (see `bridge::write_ticket`).
#[derive(Deserialize)]
struct Ticket {
    port: u16,
    token: String,
}

fn ticket() -> Option<Ticket> {
    let raw = std::fs::read_to_string(crate::platform::data_dir().join(super::TOKEN_FILE)).ok()?;
    serde_json::from_str(&raw).ok()
}

/// An open connection to the running Mono.
pub struct Link {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
    next: u64,
}

impl Link {
    fn open(t: &Ticket, client: &str) -> Result<Link, String> {
        let addr = SocketAddr::from(([127, 0, 0, 1], t.port));
        let s = TcpStream::connect_timeout(&addr, CONNECT).map_err(|e| e.to_string())?;
        let _ = s.set_nodelay(true);
        s.set_read_timeout(Some(Duration::from_secs(3))).map_err(|e| e.to_string())?;
        let reader = BufReader::new(s.try_clone().map_err(|e| e.to_string())?);
        let mut l = Link { reader, writer: s, next: 1 };
        l.send(&json!({ "hello": 1, "token": t.token, "client": client, "pid": std::process::id() })).map_err(|e| e.to_string())?;
        let r = l.recv().map_err(|e| e.to_string())?;
        if r.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(r.get("error").and_then(|e| e.as_str()).unwrap_or("Mono didn't accept the connection").to_string());
        }
        l.writer.set_read_timeout(Some(CALL)).map_err(|e| e.to_string())?;
        Ok(l)
    }

    /// Does Mono still answer on this connection?
    pub fn alive(&mut self) -> bool {
        let _ = self.writer.set_read_timeout(Some(Duration::from_secs(2)));
        let ok = self.send(&json!({ "ping": 1 })).is_ok() && self.recv().is_ok_and(|r| r.get("pong").is_some());
        let _ = self.writer.set_read_timeout(Some(CALL));
        ok
    }

    /// Run `tool(args)` in Mono: its answer, `{"ok": …, "result" | "error": …, "tasks": …}`.
    pub fn call(&mut self, tool: &str, args: &Value) -> std::io::Result<Value> {
        let id = self.next;
        self.next += 1;
        self.send(&json!({ "id": id, "tool": tool, "args": args }))?;
        loop {
            let r = self.recv()?;
            if r.get("id").and_then(|v| v.as_u64()) == Some(id) {
                return Ok(r);
            }
        }
    }

    fn send(&mut self, v: &Value) -> std::io::Result<()> {
        writeln!(self.writer, "{v}")?;
        self.writer.flush()
    }

    fn recv(&mut self) -> std::io::Result<Value> {
        let mut line = Vec::new();
        let n = self.reader.by_ref().take(MAX_LINE).read_until(b'\n', &mut line)?;
        if n == 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "Mono closed the connection"));
        }
        serde_json::from_slice(&line).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }
}

/// Connect to Mono if it is running (never starts it): an assistant shows as connected in
/// Settings from the moment its app starts, not only after its first request.
pub fn existing(client: &str) -> Option<Link> {
    Link::open(&ticket()?, if client.is_empty() { "AI assistant" } else { client }).ok()
}

/// Connect to the running Mono, starting it in the background first when it isn't running
/// and the user allows assistants. The error is a sentence for the assistant.
pub fn connect(client: &str) -> Result<Link, String> {
    let client = if client.is_empty() { "AI assistant" } else { client };
    if let Some(t) = ticket() {
        if let Ok(l) = Link::open(&t, client) {
            return Ok(l);
        }
    }
    match crate::platform::load() {
        None => return Err("Mono has no calendar on this computer yet. The user should open Mono once and allow AI assistants in Settings → Data → AI assistants.".into()),
        Some(d) if !d.settings.mcp_enabled => return Err(super::OFF.into()),
        Some(_) => {}
    }
    eprintln!("mono --mcp: Mono isn't running; starting it in the background");
    start_app()?;
    let until = Instant::now() + START;
    let mut last = String::new();
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(250));
        if let Some(t) = ticket() {
            match Link::open(&t, client) {
                Ok(l) => return Ok(l),
                Err(e) => last = e,
            }
        }
    }
    Err(format!("Mono didn't answer after starting{}. The user can open Mono and ask again.", if last.is_empty() { String::new() } else { format!(" ({last})") }))
}

/// The app bundle this binary is in (…/Mono.app/Contents/MacOS/Mono → …/Mono.app).
#[cfg(target_os = "macos")]
fn bundle_of(exe: &std::path::Path) -> Option<std::path::PathBuf> {
    let app = exe.parent()?.parent()?.parent()?;
    (app.extension().is_some_and(|x| x == "app") && exe.parent()?.ends_with("Contents/MacOS")).then(|| app.to_path_buf())
}

/// No stdin / stdout / stderr: the client's pipes must never be held by Mono (the client
/// would wait for them to close).
fn quiet(c: &mut Command) -> &mut Command {
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
}

/// Start Mono in the background: no window, no focus (`--background`).
fn start_app() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Mono can't find itself to start ({e})."))?;
    let exe = exe.canonicalize().unwrap_or(exe);
    #[cfg(target_os = "macos")]
    if let Some(app) = bundle_of(&exe) {
        // Through Launch Services, like a click in the Finder: Mono runs as itself (its own
        // notifications, Dock icon), not as a child of the assistant. -g: not to the front.
        let mut c = Command::new("/usr/bin/open");
        c.arg("-g");
        // A test copy with its own data folder starts with that folder too.
        if let Some(dir) = std::env::var_os("MONO_DATA_DIR").filter(|d| !d.is_empty()) {
            c.arg("--env").arg(format!("MONO_DATA_DIR={}", dir.to_string_lossy()));
        }
        c.arg(&app).arg("--args").arg("--background");
        let ok = quiet(&mut c).status().map(|s| s.success()).unwrap_or(false);
        return if ok { Ok(()) } else { Err("Mono couldn't be started. The user can open it and ask again.".into()) };
    }
    // Not in an app bundle (a build run from its folder), and Windows: the binary itself.
    let mut c = Command::new(&exe);
    c.arg("--background");
    quiet(&mut c);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own process group: the assistant stopping this server doesn't stop Mono.
        c.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        keep_pipes_to_ourselves();
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        // Out of the client's job, so closing the client doesn't close Mono (when the job
        // allows it; otherwise Mono still starts, inside it).
        c.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB);
        if c.spawn().is_ok() {
            return Ok(());
        }
        c.creation_flags(CREATE_NEW_PROCESS_GROUP);
    }
    c.spawn().map(|_| ()).map_err(|e| format!("Mono couldn't be started ({e}). The user can open it and ask again."))
}

/// Windows hands every inheritable handle to a new process, and the client's pipes (our
/// stdin / stdout / stderr) are inheritable: Mono would keep them open after this server
/// quits. Mark them as ours alone first.
#[cfg(windows)]
fn keep_pipes_to_ourselves() {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::{SetHandleInformation, HANDLE, HANDLE_FLAGS, HANDLE_FLAG_INHERIT};
    for h in [std::io::stdin().as_raw_handle(), std::io::stdout().as_raw_handle(), std::io::stderr().as_raw_handle()] {
        if !h.is_null() {
            // SAFETY: our own standard handles, valid for the life of the process.
            let _ = unsafe { SetHandleInformation(HANDLE(h), HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0)) };
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "macos")]
    #[test]
    fn finds_the_app_bundle() {
        use std::path::Path;
        assert_eq!(super::bundle_of(Path::new("/Applications/Mono.app/Contents/MacOS/Mono")).as_deref(), Some(Path::new("/Applications/Mono.app")));
        assert_eq!(super::bundle_of(Path::new("/Users/x/Mono/target/desktop/mono")), None);
    }
}
