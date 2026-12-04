//! Round 16 — the updater at work in the desktop apps: when to look, how it downloads, what
//! Settings → About shows, and "Restart to update".
//!
//! * About 60 s after start, then every 24 h while Mono runs (an hour after a check that
//!   couldn't reach the server; wall clock, checked from the minute clock that runs anyway —
//!   nothing new wakes up for it), while "Check for updates automatically" is on. "Check now"
//!   any time. One check, or the restart, at a time (`BUSY`).
//! * Downloads happen in the background with the system's curl (as subscribed calendars do),
//!   only the files that changed, into a staged copy; nothing is installed until the user
//!   clicks "Restart to update" (the gentle toast, once per version and day, or Settings).
//! * macOS: the staged copy is a whole bundle beside the running one, cloned from it (APFS:
//!   instant, no extra space) and checked against the release file by file; the restart is
//!   two renames. Windows: the changed files wait in the data folder and are swapped in one
//!   by one, each undone if a later one fails. See `files`.
//!
//! While `links::UPDATES` or `links::UPDATE_KEYS` is still the placeholder, Settings says
//! updates aren't set up yet and nothing ever goes to the network.
//!
//! Testing (Cargo feature "update-test", never in a release): MONO_UPDATE_URL (also
//! http://127.0.0.1) and MONO_UPDATE_PUBKEY take the place of the server and the key;
//! MONO_UPDATE_AUTOTEST=1 checks, downloads and restarts without clicks, and writes each
//! step to `update-test.log` in the data folder. Such a build refuses to start without
//! MONO_DATA_DIR, so a test never touches the real calendar.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use dioxus::prelude::*;

use super::files;
use super::format::{self, FileEntry, Manifest};
use super::VERSION;
use crate::state::App;

// ---------- what Settings shows ----------

/// Where the updater is (Settings → About, the toast).
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// The server address or key is still the placeholder.
    Off,
    /// Not checked yet in this run.
    Idle,
    Checking,
    UpToDate { at: chrono::NaiveDateTime },
    Downloading { version: String, done: u64, total: u64 },
    /// Downloaded and checked: "Restart to update".
    Ready { version: String, notes: BTreeMap<String, String> },
    /// A newer version is out, but this copy can't replace itself.
    Cant { version: String, why: Cant },
    Failed { why: Why },
    Restarting,
}

/// Why a check or a download didn't work (said in a few words).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// No connection, the name didn't resolve, curl isn't there.
    Network,
    Timeout,
    /// The server answered, but not with the files (an HTTP error, a broken manifest).
    Server,
    /// The secure connection failed (certificates).
    Secure,
    /// The manifest isn't signed with Mono's key.
    Signature,
    /// A downloaded file wasn't what the manifest says.
    Damaged,
    /// Writing the files failed (disk full, permissions).
    Disk,
    /// The restart couldn't swap the new version in (everything was put back).
    Install,
}

/// Why this copy can't update itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cant {
    /// Not running from Mono.app / an install folder (e.g. `cargo run`).
    NotApp,
    /// macOS runs it from a temporary read-only copy (App Translocation): it was opened
    /// straight from the download without being moved to Applications.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Translocated,
    /// Its folder (or disk) can't be written to.
    ReadOnly,
}

fn chan() -> &'static tokio::sync::watch::Sender<Status> {
    static C: OnceLock<tokio::sync::watch::Sender<Status>> = OnceLock::new();
    C.get_or_init(|| tokio::sync::watch::channel(if source().is_none() { Status::Off } else { Status::Idle }).0)
}

pub fn status() -> Status {
    chan().borrow().clone()
}

/// The status as it changes (for the card and the toast).
pub fn subscribe() -> tokio::sync::watch::Receiver<Status> {
    chan().subscribe()
}

fn set(s: Status) {
    chan().send_replace(s);
}

// ---------- the log (tests) ----------

/// Note a step: in an "update-test" build to `update-test.log` in the data folder, else to
/// stderr (seen when Mono runs from a terminal).
pub fn note(msg: &str) {
    #[cfg(feature = "update-test")]
    {
        use std::io::Write;
        let line = format!("[{}] {msg}\n", chrono::Local::now().format("%H:%M:%S%.3f"));
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(crate::platform::data_dir().join("update-test.log")) {
            let _ = f.write_all(line.as_bytes());
        }
    }
    #[cfg(not(feature = "update-test"))]
    eprintln!("mono: update: {msg}");
}

/// Check, download and restart without clicks ("update-test" builds only).
pub fn autotest() -> bool {
    cfg!(feature = "update-test") && std::env::var("MONO_UPDATE_AUTOTEST").is_ok_and(|v| v == "1")
}

/// Round 17 — a small window in the bottom-right corner that never comes to the front: an
/// update test, or MONO_TEST_WINDOW=1 for a look at any desktop change beside the user's own
/// work ("update-test" builds only, which also need MONO_DATA_DIR).
pub fn test_window() -> bool {
    autotest() || (cfg!(feature = "update-test") && std::env::var("MONO_TEST_WINDOW").is_ok_and(|v| v == "1"))
}

/// The test window's size: 400×280, or MONO_TEST_SIZE=<w>x<h> (at most 960×720) for a look at
/// a wider layout (Round 44).
pub fn test_size() -> (f64, f64) {
    let given = std::env::var("MONO_TEST_SIZE").ok().and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some((w.trim().parse::<f64>().ok()?, h.trim().parse::<f64>().ok()?))
    });
    match given {
        Some((w, h)) if cfg!(feature = "update-test") => (w.clamp(300.0, 960.0), h.clamp(200.0, 720.0)),
        _ => (400.0, 280.0),
    }
}

// ---------- where updates come from ----------

#[derive(Clone, Debug)]
struct Source {
    base: String,
    keys: Vec<[u8; 32]>,
    /// http:// to this computer (the test server): no https, no redirects.
    local: bool,
}

/// The server and the keys, or None while they are placeholders (updates are off).
fn source() -> Option<Source> {
    #[cfg(feature = "update-test")]
    {
        let url = std::env::var("MONO_UPDATE_URL").ok().filter(|s| !s.is_empty());
        let key = std::env::var("MONO_UPDATE_PUBKEY").ok().and_then(|k| format::decode_key(&k));
        if let (Some(url), Some(key)) = (url, key) {
            let base = url.trim_end_matches('/').to_string();
            return allowed_base(&base, true).map(|local| Source { base, keys: vec![key], local });
        }
    }
    if crate::links::updates_unset() {
        return None;
    }
    let base = crate::links::UPDATES.trim_end_matches('/').to_string();
    let keys = crate::links::UPDATE_KEYS.iter().filter_map(|k| format::decode_key(k)).collect();
    allowed_base(&base, false).map(|local| Source { base, keys, local })
}

/// Is `base` a server address the updater may use? https only; with `test`, also plain
/// http to this computer. Some(true) = that local http. No spaces, quotes, queries or
/// fragments (the file names are added after it).
fn allowed_base(base: &str, test: bool) -> Option<bool> {
    if base.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '\\' | '?' | '#' | '`')) {
        return None;
    }
    if let Some(rest) = base.strip_prefix("https://") {
        let host = rest.split('/').next().unwrap_or("");
        return (!host.is_empty() && !host.starts_with(':') && !host.contains('@')).then_some(false);
    }
    if test {
        if let Some(rest) = base.strip_prefix("http://") {
            let host = rest.split('/').next().unwrap_or("");
            let name = host.rsplit_once(':').map(|(h, port)| (h, port.bytes().all(|b| b.is_ascii_digit()) && !port.is_empty())).unwrap_or((host, true));
            if name.1 && matches!(name.0, "127.0.0.1" | "localhost" | "[::1]") {
                return Some(true);
            }
        }
    }
    None
}

// ---------- downloading ----------

/// Download `url` with the system's curl into memory, at most `max` bytes, telling
/// `progress` how many bytes came in so far. Only https, also after a redirect (the local
/// test server: http, no redirects); timeouts for a dead connection and for one that stalls.
fn curl(url: &str, max: u64, local: bool, progress: &mut dyn FnMut(u64)) -> Result<Vec<u8>, Why> {
    use std::io::Read;
    use std::process::Stdio;
    let mut cmd = crate::platform::curl();
    cmd.args(["-q", "--globoff", "-fsS", "--connect-timeout", "20", "--max-time", "1800", "--speed-limit", "512", "--speed-time", "60"]);
    if local {
        cmd.args(["--proto", "=http"]);
    } else {
        cmd.args(["-L", "--max-redirs", "5", "--proto", "=https", "--proto-redir", "=https"]);
    }
    cmd.args(["--max-filesize", &max.to_string(), "-A", &format!("Mono/{VERSION}"), "-H", "Cache-Control: no-cache", "--url", url])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Windows: no console window flashing up for each file.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|_| Why::Network)?;
    let errors = child.stderr.take().map(|mut e| {
        std::thread::spawn(move || {
            let mut head = Vec::new();
            let _ = e.by_ref().take(16 * 1024).read_to_end(&mut head);
            let _ = std::io::copy(&mut e, &mut std::io::sink());
            String::from_utf8_lossy(&head).into_owned()
        })
    });
    let mut body = Vec::new();
    let mut too_big = false;
    if let Some(mut out) = child.stdout.take() {
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            match out.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if body.len() as u64 + n as u64 > max {
                        too_big = true;
                        break;
                    }
                    body.extend_from_slice(&buf[..n]);
                    progress(body.len() as u64);
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
    }
    if too_big {
        let _ = child.kill();
        let _ = child.wait();
        return Err(Why::Damaged);
    }
    let status = child.wait().map_err(|_| Why::Network)?;
    let err = errors.and_then(|t| t.join().ok()).unwrap_or_default();
    if status.success() {
        Ok(body)
    } else {
        note(&format!("curl {url}: exit {:?}: {}", status.code(), err.trim()));
        Err(curl_why(status.code(), &err))
    }
}

/// What a failed curl run means.
fn curl_why(code: Option<i32>, stderr: &str) -> Why {
    if stderr.contains("returned error:") {
        return Why::Server;
    }
    match code {
        Some(28) => Why::Timeout,
        Some(63) => Why::Damaged,
        Some(35 | 51 | 53 | 54 | 58 | 59 | 60 | 64 | 66 | 77 | 80 | 82 | 83 | 90 | 91) => Why::Secure,
        Some(1 | 3 | 22 | 47) => Why::Server,
        _ => Why::Network,
    }
}

fn get(src: &Source, rel: &str, max: usize) -> Result<Vec<u8>, Why> {
    curl(&format!("{}/{rel}", src.base), max as u64, src.local, &mut |_| {})
}

/// One file of the release: downloaded, unpacked and checked against the manifest.
fn blob(src: &Source, f: &FileEntry, progress: &mut dyn FnMut(u64)) -> Result<Vec<u8>, Why> {
    // `gz` is the size published with the manifest; the content is what is checked (a blob
    // compressed again by another tool version may be a little bigger or smaller).
    let limit = f.gz.max(f.size + f.size / 16 + 65_536);
    let gz = curl(&format!("{}/files/{}.gz", src.base, f.sha256), limit, src.local, progress)?;
    let data = format::gunzip(&gz, f.size as usize).map_err(|_| Why::Damaged)?;
    if data.len() as u64 != f.size || format::sha256_hex(&data) != f.sha256 {
        return Err(Why::Damaged);
    }
    Ok(data)
}

// ---------- this copy of Mono ----------

/// Where the running Mono is, as an update sees it.
#[derive(Clone, Debug, PartialEq)]
enum Install {
    /// macOS: …/Mono.app.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Bundle(PathBuf),
    /// Windows: the folder of Mono.exe.
    #[cfg_attr(not(windows), allow(dead_code))]
    Folder(PathBuf),
    Cant(Cant),
}

/// The bundle a macOS program runs from: …/X.app/Contents/MacOS/X → …/X.app.
#[cfg_attr(windows, allow(dead_code))]
fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let app = contents.parent()?;
    let named = |p: &Path, n: &str| p.file_name().is_some_and(|x| x == n);
    (named(macos, "MacOS") && named(contents, "Contents") && app.extension().is_some_and(|e| e == "app")).then(|| app.to_path_buf())
}

fn locate() -> Install {
    let Ok(exe) = std::env::current_exe() else { return Install::Cant(Cant::NotApp) };
    #[cfg(target_os = "macos")]
    {
        let Some(app) = bundle_of(&exe) else { return Install::Cant(Cant::NotApp) };
        if app.to_string_lossy().contains("/AppTranslocation/") {
            return Install::Cant(Cant::Translocated);
        }
        let Some(dir) = app.parent() else { return Install::Cant(Cant::NotApp) };
        if !writable(dir) || !writable(&app) {
            return Install::Cant(Cant::ReadOnly);
        }
        Install::Bundle(app)
    }
    #[cfg(windows)]
    {
        let Some(dir) = exe.parent() else { return Install::Cant(Cant::NotApp) };
        // Only the folder Mono was installed or unpacked into, never wherever Mono.exe was
        // put (the Desktop): the update writes and replaces files there.
        let name = exe.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !files::looks_like_mono_install(dir, &name) {
            return Install::Cant(Cant::NotApp);
        }
        // Can a file be made there (Program Files without admin rights can't)?
        let probe = dir.join(format!(".mono-write-test-{}", std::process::id()));
        if std::fs::write(&probe, b"").is_err() {
            return Install::Cant(Cant::ReadOnly);
        }
        let _ = std::fs::remove_file(&probe);
        Install::Folder(dir.to_path_buf())
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (exe, bundle_of);
        Install::Cant(Cant::NotApp)
    }
}

/// May this process write to `p` (also false on a read-only disk)?
#[cfg(target_os = "macos")]
fn writable(p: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    extern "C" {
        fn access(path: *const std::ffi::c_char, mode: std::ffi::c_int) -> std::ffi::c_int;
    }
    let Ok(c) = std::ffi::CString::new(p.as_os_str().as_bytes()) else { return false };
    // SAFETY: a valid NUL-terminated path; W_OK = 2.
    unsafe { access(c.as_ptr(), 2) == 0 }
}

/// The release for this system.
fn release(m: &Manifest) -> Option<&[FileEntry]> {
    #[cfg(target_os = "macos")]
    let r = m.macos.as_ref();
    #[cfg(windows)]
    let r = m.windows.as_ref();
    #[cfg(not(any(target_os = "macos", windows)))]
    let r: Option<&format::Release> = None;
    r.map(|r| r.files.as_slice())
}

/// The bundle's custom icon ("Icon\r", the light one Mono gives itself in light mode,
/// `desktop::app_icon`) isn't part of the release: never compared, never kept in the staged
/// copy (the new version puts it back).
fn is_custom_icon(rel: &str) -> bool {
    rel == "Icon\r"
}

/// The bundle's name without ".app" ("Mono").
fn stem(app: &Path) -> String {
    app.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Mono".into())
}

/// Where a new bundle is put together, beside the running one (so the restart is a rename on
/// the same disk). Without ".app": macOS doesn't take it for an app of its own (LaunchServices
/// would otherwise know it as the newer Mono and could open it, e.g. from a notification).
fn staged_path(app: &Path, version: &str) -> PathBuf {
    app.with_file_name(format!(".{}-update-{}", stem(app), safe_name(version)))
}

/// Where the running bundle goes during the restart (removed by the new version).
fn old_path(app: &Path) -> PathBuf {
    app.with_file_name(format!(".{}-old-{}.app", stem(app), safe_name(VERSION)))
}

fn safe_name(v: &str) -> String {
    v.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect()
}

/// Windows: where the changed files wait (%LOCALAPPDATA%\Mono\updates, the same disk as the
/// usual install folder; a test's MONO_DATA_DIR wins).
fn staging_root() -> PathBuf {
    #[cfg(windows)]
    if std::env::var_os("MONO_DATA_DIR").is_none_or(|d| d.is_empty()) {
        if let Some(local) = dirs::data_local_dir() {
            return local.join("Mono").join("updates");
        }
    }
    crate::platform::data_dir().join("updates")
}

// ---------- checking and staging ----------

/// A downloaded, checked update, waiting for "Restart to update".
#[derive(Clone, Debug)]
struct Prepared {
    version: String,
    notes: BTreeMap<String, String>,
    files: Vec<FileEntry>,
    how: How,
}

#[derive(Clone, Debug)]
enum How {
    Bundle { app: PathBuf, staged: PathBuf },
    Folder { dir: PathBuf, staged: PathBuf, changed: Vec<FileEntry> },
}

static READY: Mutex<Option<Prepared>> = Mutex::new(None);
/// A check or the restart is under way. One at a time: a check started while the restart
/// swaps the staged copy in would clear that very copy away (and a restart during a check
/// would swap in a copy still being written).
static BUSY: AtomicBool = AtomicBool::new(false);
/// When the last check ran (wall clock: a Mac asleep overnight still counts the night).
static LAST_CHECK: Mutex<Option<SystemTime>> = Mutex::new(None);
/// The last check was started from Settings (no toast then: the card says it).
static MANUAL: AtomicBool = AtomicBool::new(false);

/// Look for an update now, in the background. `manual`: from "Check now" (also when an
/// update is already waiting — it may have been followed by a newer one).
pub fn check_now(manual: bool) {
    let Some(src) = source() else {
        set(Status::Off);
        return;
    };
    if !manual && READY.lock().is_ok_and(|r| r.is_some()) {
        return;
    }
    if BUSY.swap(true, Ordering::SeqCst) {
        // Another check, or the restart, is under way.
        return;
    }
    MANUAL.store(manual, Ordering::Relaxed);
    if let Ok(mut l) = LAST_CHECK.lock() {
        *l = Some(SystemTime::now());
    }
    set(Status::Checking);
    let spawned = std::thread::Builder::new().name("mono-update".into()).spawn(move || {
        let s = run(&src);
        note(&format!("check: {s:?}"));
        // "Check now" while an update was waiting, and this check went wrong: the one downloaded
        // before is still good (signed, checked, staged), so it stays on offer.
        let kept = match &s {
            Status::Ready { .. } => None,
            _ => READY.lock().ok().and_then(|r| r.clone()).filter(|p| match &p.how {
                How::Bundle { staged, .. } | How::Folder { staged, .. } => staged.is_dir(),
            }),
        };
        if kept.is_none() && !matches!(s, Status::Ready { .. }) {
            // Whatever was waiting is gone (replaced by a staging that then failed): nothing
            // to restart into, and the next automatic check may look again.
            if let Ok(mut r) = READY.lock() {
                *r = None;
            }
        }
        // Free before the news goes out: "Ready" may start the restart at once (a test).
        BUSY.store(false, Ordering::SeqCst);
        set(match kept {
            Some(p) => Status::Ready { version: p.version, notes: p.notes },
            None => s,
        });
    });
    if spawned.is_err() {
        BUSY.store(false, Ordering::SeqCst);
        set(Status::Failed { why: Why::Disk });
    }
}

/// The whole check, on its own thread: the signed manifest, then the files that changed.
fn run(src: &Source) -> Status {
    note(&format!("check: Mono {VERSION} asks {}", src.base));
    // `fresh`: past any cache on the way (a query the server ignores).
    let fetch = |fresh: Option<u64>| -> Result<(Vec<u8>, Vec<u8>), Why> {
        let q = fresh.map(|n| format!("?v={n:x}")).unwrap_or_default();
        let json = get(src, &format!("stable/latest.json{q}"), format::MAX_MANIFEST_BYTES)?;
        Ok((json, get(src, &format!("stable/latest.json.sig{q}"), format::MAX_SIG_BYTES)?))
    };
    let (json, sig) = match fetch(None) {
        Ok(x) => x,
        Err(why) => return Status::Failed { why },
    };
    let mut checked = super::check_manifest(&json, &sig, &src.keys, VERSION);
    if checked == Err(super::Refused::Signature) {
        // The manifest and its signature are two files, cached apart: for a few minutes after a
        // release a cache can hand out the new one with the old other. Once more, fresh.
        note("check: the signature doesn't match; asking again past the caches");
        checked = match fetch(Some(crate::platform::random_u64())) {
            Ok((json, sig)) => super::check_manifest(&json, &sig, &src.keys, VERSION),
            Err(why) => return Status::Failed { why },
        };
    }
    let m = match checked {
        Ok(Some(m)) => m,
        Ok(None) => return Status::UpToDate { at: crate::platform::now() },
        Err(super::Refused::Signature) => return Status::Failed { why: Why::Signature },
        Err(super::Refused::Invalid(e)) => {
            note(&format!("manifest refused: {e}"));
            return Status::Failed { why: Why::Server };
        }
    };
    note(&format!("check: {} is out", m.version));
    let Some(rel) = release(&m) else { return Status::UpToDate { at: crate::platform::now() } };
    let rel = rel.to_vec();
    let res = match locate() {
        Install::Cant(why) => return Status::Cant { version: m.version.clone(), why },
        Install::Bundle(app) => stage_bundle(src, &m.version, &rel, &app),
        Install::Folder(dir) => stage_folder(src, &m.version, &rel, &dir),
    };
    match res {
        Ok(Some(how)) => {
            if let Ok(mut r) = READY.lock() {
                *r = Some(Prepared { version: m.version.clone(), notes: m.notes.clone(), files: rel, how });
            }
            Status::Ready { version: m.version.clone(), notes: m.notes.clone() }
        }
        // Every file is already the release's: a release published under another number than
        // its program has (or a build without MONO_VERSION). Offering it would restart into the
        // same Mono, which would find it again: up to date instead.
        Ok(None) => {
            note(&format!("check: {} has exactly the files of this copy: nothing to install", m.version));
            Status::UpToDate { at: crate::platform::now() }
        }
        Err(why) => Status::Failed { why },
    }
}

/// Download the files in `fetch` (each content once), writing each into `root`, and keep
/// the status line's "Downloading 3.1 of 5.2 MB" current.
fn download_into(src: &Source, version: &str, root: &Path, fetch: &[FileEntry], total: u64) -> Result<(), Why> {
    let started = std::time::Instant::now();
    let mut done = 0u64;
    let mut shown = 0u64;
    let mut written: BTreeMap<String, PathBuf> = BTreeMap::new();
    set(Status::Downloading { version: version.into(), done: 0, total });
    for f in fetch {
        let bytes = match written.get(&f.sha256) {
            // The same content under a second name: copied, not downloaded again.
            Some(p) => std::fs::read(p).map_err(|_| Why::Disk)?,
            None => {
                let base = done;
                let mut got = 0u64;
                let data = blob(src, f, &mut |n| {
                    got = n;
                    // A new status every 256 KB, not every packet.
                    if base + n >= shown + (256 << 10) {
                        shown = base + n;
                        set(Status::Downloading { version: version.into(), done: (base + n).min(total), total });
                    }
                })?;
                done += got;
                note(&format!("download: {} ({} bytes compressed, {} unpacked)", f.path, got, f.size));
                data
            }
        };
        files::write_file(root, f, &bytes).map_err(|e| {
            note(&e);
            Why::Disk
        })?;
        written.entry(f.sha256.clone()).or_insert_with(|| files::join(root, &f.path));
    }
    set(Status::Downloading { version: version.into(), done: total, total });
    note(&format!("download: {} files, {done} bytes in {:.1} s", written.len(), started.elapsed().as_secs_f64()));
    Ok(())
}

/// macOS: a complete new bundle beside the running one, checked file by file (and by
/// codesign) against the release. None: this copy already is the release.
fn stage_bundle(src: &Source, version: &str, rel: &[FileEntry], app: &Path) -> Result<Option<How>, Why> {
    let staged = staged_path(app, version);
    let none = |_: &str| false;
    // Staged by an earlier check (Mono wasn't restarted since): ready if still whole.
    if staged.is_dir() && files::verify_tree(&staged, rel, &none).is_ok() {
        note("stage: the copy staged before is complete");
        return Ok(Some(How::Bundle { app: app.to_path_buf(), staged }));
    }
    let running = files::plan(app, rel, true, &is_custom_icon).map_err(|_| Why::Disk)?;
    if running.fetch.is_empty() && running.remove.is_empty() {
        return Ok(None);
    }
    remove_stale_staging(app);
    let res = (|| {
        let t = std::time::Instant::now();
        copy_bundle(app, &staged).map_err(|e| {
            note(&e);
            Why::Disk
        })?;
        note(&format!("stage: copied the running bundle in {} ms", t.elapsed().as_millis()));
        // What the release doesn't have goes first, then the plan (`files::prepare_copy`).
        let plan = files::prepare_copy(&staged, rel).map_err(|e| {
            note(&e);
            Why::Disk
        })?;
        note(&format!(
            "plan: {} of {} files changed, download {} of {} bytes (compressed), {} removed",
            plan.fetch.len(),
            rel.len(),
            plan.download,
            plan.full,
            running.remove.len()
        ));
        download_into(src, version, &staged, &plan.fetch, plan.download)?;
        for f in rel {
            let _ = files::set_mode(&files::join(&staged, &f.path), f.exec);
        }
        files::verify_tree(&staged, rel, &none).map_err(|e| {
            note(&format!("stage: {e}"));
            Why::Damaged
        })?;
        if !codesign_ok(&staged) {
            note("stage: codesign doesn't accept the staged copy");
            return Err(Why::Damaged);
        }
        note("stage: the staged bundle matches the release");
        Ok(())
    })();
    match res {
        Ok(()) => Ok(Some(How::Bundle { app: app.to_path_buf(), staged })),
        Err(why) => {
            let _ = std::fs::remove_dir_all(&staged);
            Err(why)
        }
    }
}

/// Earlier, unfinished staged bundles beside `app` (another version, a check cut short).
fn remove_stale_staging(app: &Path) {
    let prefix = format!(".{}-update-", stem(app));
    let Some(dir) = app.parent() else { return };
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with(&prefix) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// The running bundle as the start of the new one: an APFS clone (instant, shares the
/// blocks), else a copy. Then made the release's: without the custom icon and without any
/// file attributes (Finder info and resource forks make codesign refuse a bundle; a
/// downloaded copy's quarantine mark isn't carried over either — the files are checked
/// against Mono's own signed manifest instead, as Sparkle does).
fn copy_bundle(app: &Path, staged: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let cloned = clone_dir(app, staged);
    #[cfg(not(target_os = "macos"))]
    let cloned = false;
    if !cloned {
        let _ = std::fs::remove_dir_all(staged);
        files::copy_tree(app, staged)?;
    }
    let _ = std::fs::remove_file(staged.join("Icon\r"));
    #[cfg(target_os = "macos")]
    strip_attributes(staged);
    Ok(())
}

#[cfg(target_os = "macos")]
fn c_path(p: &Path) -> Option<std::ffi::CString> {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(p.as_os_str().as_bytes()).ok()
}

/// clonefile(2) of a whole folder (APFS). False when the disk can't (nothing is left).
#[cfg(target_os = "macos")]
fn clone_dir(from: &Path, to: &Path) -> bool {
    extern "C" {
        fn clonefile(src: *const std::ffi::c_char, dst: *const std::ffi::c_char, flags: u32) -> std::ffi::c_int;
    }
    let (Some(a), Some(b)) = (c_path(from), c_path(to)) else { return false };
    // CLONE_NOFOLLOW | CLONE_NOOWNERCOPY. SAFETY: two valid NUL-terminated paths.
    unsafe { clonefile(a.as_ptr(), b.as_ptr(), 0x1 | 0x2) == 0 }
}

/// Remove every extended attribute from `root` and everything in it (links not followed).
/// The ones macOS protects (com.apple.provenance) stay; codesign accepts those.
#[cfg(target_os = "macos")]
fn strip_attributes(root: &Path) {
    extern "C" {
        fn listxattr(path: *const std::ffi::c_char, buf: *mut std::ffi::c_char, size: usize, options: std::ffi::c_int) -> isize;
        fn removexattr(path: *const std::ffi::c_char, name: *const std::ffi::c_char, options: std::ffi::c_int) -> std::ffi::c_int;
    }
    let mut stack = vec![root.to_path_buf()];
    while let Some(p) = stack.pop() {
        if let Some(c) = c_path(&p) {
            // SAFETY: valid path; the buffer is sized by the first call. XATTR_NOFOLLOW = 1.
            unsafe {
                let n = listxattr(c.as_ptr(), std::ptr::null_mut(), 0, 1);
                if n > 0 {
                    let mut names = vec![0u8; n as usize];
                    let n = listxattr(c.as_ptr(), names.as_mut_ptr().cast(), names.len(), 1);
                    if n > 0 {
                        for name in names[..n as usize].split(|b| *b == 0).filter(|s| !s.is_empty()) {
                            if let Ok(name) = std::ffi::CString::new(name) {
                                removexattr(c.as_ptr(), name.as_ptr(), 1);
                            }
                        }
                    }
                }
            }
        }
        if std::fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir()) {
            stack.extend(std::fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()));
        }
    }
}

/// Does macOS accept the staged bundle's signature (`codesign --verify --deep --strict`)? A
/// program with a broken signature isn't allowed to run on Apple silicon. True where
/// codesign can't be asked.
fn codesign_ok(bundle: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("/usr/bin/codesign").args(["--verify", "--deep", "--strict"]).arg(bundle).output();
        match out {
            Ok(o) => {
                if !o.status.success() {
                    note(&format!("codesign: {}", String::from_utf8_lossy(&o.stderr).trim()));
                }
                o.status.success()
            }
            Err(_) => true,
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = bundle;
        true
    }
}

/// Windows: the changed files, downloaded into the staging folder and checked. None: this
/// copy already is the release.
fn stage_folder(src: &Source, version: &str, rel: &[FileEntry], dir: &Path) -> Result<Option<How>, Why> {
    let root = staging_root();
    let staged = root.join(safe_name(version));
    let plan = files::plan(dir, rel, false, &|_| false).map_err(|_| Why::Disk)?;
    if plan.fetch.is_empty() {
        return Ok(None);
    }
    note(&format!("plan: {} of {} files changed, download {} of {} bytes (compressed)", plan.fetch.len(), rel.len(), plan.download, plan.full));
    // Other versions' leftovers go.
    for e in std::fs::read_dir(&root).into_iter().flatten().flatten() {
        if e.path() != staged {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    if staged.is_dir() && files::verify_files(&staged, &plan.fetch).is_ok() {
        return Ok(Some(How::Folder { dir: dir.to_path_buf(), staged, changed: plan.fetch }));
    }
    let _ = std::fs::remove_dir_all(&staged);
    let res = std::fs::create_dir_all(&staged).map_err(|_| Why::Disk).and_then(|_| download_into(src, version, &staged, &plan.fetch, plan.download)).and_then(|_| {
        files::verify_files(&staged, &plan.fetch).map_err(|e| {
            note(&e);
            Why::Damaged
        })
    });
    match res {
        Ok(()) => Ok(Some(How::Folder { dir: dir.to_path_buf(), staged, changed: plan.fetch })),
        Err(why) => {
            let _ = std::fs::remove_dir_all(&staged);
            Err(why)
        }
    }
}

// ---------- restart to update ----------

/// What the restart did, for the new version to tidy up (Windows: the ".old" files).
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Cleanup {
    #[serde(default)]
    files: Vec<PathBuf>,
    #[serde(default)]
    dirs: Vec<PathBuf>,
}

const CLEANUP_FILE: &str = "update-cleanup.json";

/// "Restart to update": save everything, swap the new version in, start it, quit. If the
/// save fails, nothing happens but the message (Mono keeps running, the update stays ready);
/// if the swap fails, everything is put back and the error is shown; Mono keeps running.
pub fn restart(app: App) {
    let Some(p) = READY.lock().ok().and_then(|r| r.clone()) else { return };
    // Not while a check runs (it may be replacing the staged copy), nor twice.
    if BUSY.swap(true, Ordering::SeqCst) {
        note("restart: a check (or the restart) is under way: not now");
        return;
    }
    // Everything unsaved goes to disk first, as quitting does. If it can't (a full disk —
    // likelier right after a download), Mono stays: quitting now would lose those changes.
    if !crate::ui::flush_save(app) {
        crate::ui::mark_unsaved();
        BUSY.store(false, Ordering::SeqCst);
        note("restart: the calendar couldn't be saved: not restarting");
        let msg = app.t().upd_save_failed;
        app.notify(msg, false);
        return;
    }
    set(Status::Restarting);
    note(&format!("restart: to {}", p.version));
    // Round 19 — the new version's notes, for its "What's new" card.
    super::whats_new::save_downloaded(&p.version, &p.notes);
    #[cfg(target_os = "macos")]
    crate::mac_notify::flush_on_quit(app);
    dioxus::core::spawn_forever(async move {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let q = p.clone();
        let started = std::thread::Builder::new().name("mono-update-apply".into()).spawn(move || {
            let _ = tx.send(apply(&q));
        });
        let res = match started {
            Ok(_) => rx.await.unwrap_or_else(|_| Err("the update stopped".into())),
            Err(e) => Err(e.to_string()),
        };
        match res {
            Ok(target) => {
                note(&format!("restart: swapped in, starting {}", target.display()));
                if let Err(e) = relaunch(&target) {
                    // The new version is in place: it starts the next time Mono is opened.
                    note(&format!("restart: couldn't start it: {e}"));
                }
                quit();
            }
            Err(e) => {
                note(&format!("restart: failed, everything put back: {e}"));
                if let Ok(mut r) = READY.lock() {
                    *r = None;
                }
                BUSY.store(false, Ordering::SeqCst);
                set(Status::Failed { why: Why::Install });
                let msg = app.t().upd_install_failed;
                app.notify(msg, false);
            }
        }
    });
}

/// Put the prepared version in place (blocking). The path to start afterwards.
fn apply(p: &Prepared) -> Result<PathBuf, String> {
    match &p.how {
        How::Bundle { app, staged } => {
            files::verify_tree(staged, &p.files, &|_| false)?;
            let old = old_path(app);
            let mut one_step = false;
            let mut swap = |a: &Path, b: &Path| {
                let r = exchange(a, b);
                one_step = r.is_ok();
                r
            };
            files::swap_bundles(app, staged, &old, &mut swap, &mut |a, b| std::fs::rename(a, b))?;
            note(if one_step { "restart: swapped in one step (APFS)" } else { "restart: swapped in by two renames" });
            Ok(app.clone())
        }
        How::Folder { dir, staged, changed } => {
            files::verify_files(staged, changed)?;
            let done = files::apply_in_place(dir, staged, changed, &mut |a, b| std::fs::rename(a, b))?;
            // The old files can go once the old Mono has quit (the new one does it); the
            // ones that aren't in use go now.
            let mut left = Cleanup { files: Vec::new(), dirs: vec![staged.clone()] };
            for old in done.into_iter().filter_map(|r| r.old) {
                if std::fs::remove_file(&old).is_err() {
                    left.files.push(old);
                }
            }
            files::write_json(&crate::platform::data_dir().join(CLEANUP_FILE), &left);
            let exe = std::env::current_exe().ok().and_then(|e| e.file_name().map(|n| dir.join(n))).unwrap_or_else(|| dir.join("Mono.exe"));
            Ok(exe)
        }
    }
}

/// Swap two folders' names in one step (macOS: renamex_np with RENAME_SWAP, APFS). Answers
/// `Unsupported` where the disk can't (HFS+) or the system has no such call: `swap_bundles`
/// then renames twice.
fn exchange(a: &Path, b: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        extern "C" {
            fn renamex_np(from: *const std::ffi::c_char, to: *const std::ffi::c_char, flags: u32) -> std::ffi::c_int;
        }
        let (Some(x), Some(y)) = (c_path(a), c_path(b)) else { return Err(std::io::ErrorKind::InvalidInput.into()) };
        // RENAME_SWAP = 2. SAFETY: two valid NUL-terminated paths.
        if unsafe { renamex_np(x.as_ptr(), y.as_ptr(), 2) } == 0 {
            return Ok(());
        }
        let e = std::io::Error::last_os_error();
        // ENOTSUP (45), EINVAL (22): this disk can't swap.
        match e.raw_os_error() {
            Some(45 | 22) => Err(std::io::ErrorKind::Unsupported.into()),
            _ => Err(e),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (a, b);
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

/// Start the new version once this process has gone.
fn relaunch(target: &Path) -> std::io::Result<()> {
    let pid = std::process::id();
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::process::CommandExt;
        use std::process::{Command, Stdio};
        // A tiny shell waits for this process to end (at most two minutes), then opens the
        // app again the usual way. Its own process group: it outlives Mono's quitting.
        let mut args: Vec<String> = Vec::new();
        if autotest() {
            // A test copy must not come to the front.
            args.push("-g".into());
        }
        // A test copy's own data folder and server go along (`open` starts apps with a fresh
        // environment).
        for k in ["MONO_DATA_DIR", "MONO_UPDATE_URL", "MONO_UPDATE_PUBKEY", "MONO_UPDATE_AUTOTEST"] {
            if let Some(v) = std::env::var(k).ok().filter(|v| !v.is_empty()) {
                if k == "MONO_DATA_DIR" || cfg!(feature = "update-test") {
                    args.push("--env".into());
                    args.push(format!("{k}={v}"));
                }
            }
        }
        args.push(target.to_string_lossy().into_owned());
        Command::new("/bin/sh")
            .arg("-c")
            .arg(r#"pid=$1; shift; n=0; while kill -0 "$pid" 2>/dev/null && [ $n -lt 600 ]; do sleep 0.2; n=$((n+1)); done; exec /usr/bin/open "$@""#)
            .arg("mono-relaunch")
            .arg(pid.to_string())
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map(|_| ())
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // The new copy waits for this one to quit before its one-copy check (main.rs).
        std::process::Command::new(target)
            .arg("--after-update")
            .arg(pid.to_string())
            .creation_flags(0x0000_0008 | 0x0000_0200) // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
            .spawn()
            .map(|_| ())
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (target, pid);
        Ok(())
    }
}

/// Quit Mono the way its Quit command does (the data was saved just before). If the app
/// hasn't gone a few seconds later, the process ends anyway.
fn quit() {
    let _ = std::thread::Builder::new().name("mono-update-exit".into()).spawn(|| {
        std::thread::sleep(Duration::from_secs(8));
        std::process::exit(0);
    });
    #[cfg(target_os = "macos")]
    {
        use objc2::rc::Retained;
        use objc2::runtime::AnyObject;
        use objc2::{class, msg_send, sel};
        // `terminate:` on the next turn of the run loop, as the Quit menu item sends it: called
        // straight from here (inside tao's event handler) the app's own quitting would wait on
        // that very handler.
        // SAFETY: called from the UI (main) thread, as AppKit requires; nil sender.
        unsafe {
            let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
            let _: () = msg_send![&*app, performSelector: sel!(terminate:), withObject: None::<&AnyObject>, afterDelay: 0.0f64];
        }
    }
    #[cfg(windows)]
    // SAFETY: plain Win32 call on the UI thread: ends its message loop (tao's event loop).
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::PostQuitMessage(0);
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    std::process::exit(0);
}

// ---------- start-up and tidying up ----------

/// Before anything else reads the data (main.rs): a test build's safety check, Windows'
/// wait for the copy that started this one, and the backup of the calendar when this
/// version runs for the first time.
pub fn at_start() {
    if cfg!(feature = "update-test") && std::env::var_os("MONO_DATA_DIR").is_none_or(|d| d.is_empty()) {
        eprintln!("mono: an update-test build needs MONO_DATA_DIR (it must never touch the real calendar)");
        std::process::exit(2);
    }
    #[cfg(windows)]
    {
        let args: Vec<String> = std::env::args().collect();
        if let Some(pid) = args.iter().position(|a| a == "--after-update").and_then(|i| args.get(i + 1)).and_then(|p| p.parse::<u32>().ok()) {
            crate::win::wait_for_exit(pid, 30_000);
        }
    }
    let data = crate::platform::data_dir();
    // Round 19 — the version that ran here before, for "What's new" (read before the backup
    // below writes this one's).
    let prev = std::fs::read_to_string(data.join(files::LAST_VERSION_FILE)).ok();
    super::whats_new::started(prev.as_deref().map(str::trim));
    if super::whats_new::due() {
        note(&format!("whats-new: updated from {} to {VERSION}: the card is due", prev.as_deref().unwrap_or("").trim()));
    }
    match files::backup_if_new_version(&data, VERSION, chrono::Local::now().date_naive()) {
        Ok(Some(b)) => note(&format!("start: Mono {VERSION}, data backed up to {}", b.display())),
        Ok(None) => note(&format!("start: Mono {VERSION}")),
        Err(e) => note(&format!("start: Mono {VERSION}, backup failed: {e}")),
    }
}

fn cleaned() -> &'static tokio::sync::Notify {
    static N: OnceLock<tokio::sync::Notify> = OnceLock::new();
    N.get_or_init(tokio::sync::Notify::new)
}

/// What an update leaves beside `app` that can go once this version runs: the bundle it
/// replaced (".Mono-old-<version>.app"), and staged copies of this version or older — the
/// one just installed is this version; one staged for a version that was later installed by
/// hand, or before automatic checks were turned off, would stay forever (and its clone's
/// blocks count in full once the bundle it shared them with is gone). A copy staged for a
/// newer version stays for the next check to use.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn leftovers(app: &Path) -> Vec<PathBuf> {
    let old = format!(".{}-old-", stem(app));
    let staged = format!(".{}-update-", stem(app));
    let Some(dir) = app.parent() else { return Vec::new() };
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let gone = if n.starts_with(&old) {
            n.ends_with(".app")
        } else if let Some(v) = n.strip_prefix(&staged) {
            !format::is_newer(v, VERSION)
        } else {
            false
        };
        if gone {
            out.push(e.path());
        }
    }
    out.sort();
    out
}

/// Once the window is up: 20 s later, what an update left behind goes (the old bundle on a
/// Mac, the ".old" files on Windows), on a thread of its own.
fn tidy_up_later() {
    let _ = std::thread::Builder::new().name("mono-update-tidy".into()).spawn(|| {
        std::thread::sleep(Duration::from_secs(20));
        #[cfg(target_os = "macos")]
        if let Install::Bundle(app) = locate() {
            for p in leftovers(&app) {
                let ok = std::fs::remove_dir_all(&p).is_ok();
                note(&format!("tidy: {} {}", if ok { "removed" } else { "couldn't remove" }, p.display()));
            }
        }
        let record = crate::platform::data_dir().join(CLEANUP_FILE);
        if record.exists() {
            let c: Cleanup = files::read_json(&record);
            // What can't go yet (a virus scanner still has the old Mono.exe open) is tried
            // again at the next start.
            let left = Cleanup {
                files: c.files.into_iter().filter(|f| std::fs::remove_file(f).is_err() && f.exists()).collect(),
                dirs: c.dirs.into_iter().filter(|d| std::fs::remove_dir_all(d).is_err() && d.exists()).collect(),
            };
            // Windows: an update has just replaced Mono.exe in place, perhaps with another
            // icon; Explorer would keep the old one for this path until the next sign-in.
            #[cfg(windows)]
            crate::win::refresh_shell_icons();
            if left.files.is_empty() && left.dirs.is_empty() {
                let _ = std::fs::remove_file(&record);
                note("tidy: removed the old files");
            } else {
                note(&format!("tidy: {} old files and {} folders stay until the next start", left.files.len(), left.dirs.len()));
                files::write_json(&record, &left);
            }
        }
        // Windows: Settings → Apps shows the version that now runs, not the one installed.
        #[cfg(windows)]
        if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
            crate::win::note_installed_version(&dir, VERSION);
        }
        cleaned().notify_one();
    });
}

/// The updater's own small state beside the data (not part of the calendar or its backups).
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct Saved {
    /// The version whose toast was shown, and the day ("0.2.0 2026-11-18").
    #[serde(default)]
    toasted: String,
    /// The newer version this copy said it can't install itself ("0.2.0"; said once).
    #[serde(default)]
    told: String,
}

const STATE_FILE: &str = "update-state.json";

/// `Saved`, read from its file once, then kept here (the minute clock asks it).
static SAVED: Mutex<Option<Saved>> = Mutex::new(None);

/// Change the saved state (and write it when something changed). `f` says whether it did.
fn with_saved(f: impl FnOnce(&mut Saved) -> bool) -> bool {
    let Ok(mut guard) = SAVED.lock() else { return false };
    let path = crate::platform::data_dir().join(STATE_FILE);
    let saved = guard.get_or_insert_with(|| files::read_json(&path));
    let changed = f(saved);
    if changed {
        files::write_json(&path, &*saved);
    }
    changed
}

/// The toast's key for today: "0.2.0 2026-11-18".
fn today_key(version: &str) -> String {
    format!("{version} {}", chrono::Local::now().date_naive())
}

/// The main window's part (ui::Root): the first check a minute after start, the toast, the
/// tidying up. Hooks only.
pub fn use_updates(app: App) {
    use_hook(move || {
        tidy_up_later();
        let test = autotest();
        if test {
            note(&format!("autotest: Mono {VERSION} up, data in {}", crate::platform::data_dir().display()));
            // The card is on screen through the whole test (and its text goes to the log).
            app.open_settings_tab(crate::ui::settings::TAB_ABOUT);
        }
        if source().is_none() {
            set(Status::Off);
            return;
        }
        spawn(async move {
            crate::platform::sleep_ms(if test { 3_000 } else { 60_000 }).await;
            if test || app.data.peek().settings.auto_update {
                check_now(false);
            }
        });
        // An update is ready: the toast (once per version and day), or, in a test, the restart.
        spawn(async move {
            let mut rx = subscribe();
            while rx.changed().await.is_ok() {
                let s = rx.borrow_and_update().clone();
                if test {
                    log_card().await;
                }
                match s {
                    // A new check may replace the copy the toast's "Restart" would install.
                    Status::Checking => {
                        if app.toast.peek().as_ref().is_some_and(|t| t.action == Some(crate::state::ToastAction::Restart)) {
                            let mut toast = app.toast;
                            toast.set(None);
                        }
                    }
                    Status::Ready { version, .. } => {
                        if test {
                            restart(app);
                        } else if MANUAL.load(Ordering::Relaxed) {
                            // Found from "Check now": the card says it, the toast waits for tomorrow.
                            let key = today_key(&version);
                            with_saved(|s| std::mem::replace(&mut s.toasted, key.clone()) != key);
                        } else {
                            offer(app, &version);
                        }
                    }
                    Status::Cant { version, .. } if !test => tell_cant(app, &version),
                    _ => {}
                }
            }
        });
        if test {
            // A test copy that is up to date and has tidied up has done its part.
            spawn(async move {
                cleaned().notified().await;
                let mut rx = subscribe();
                loop {
                    let s = rx.borrow_and_update().clone();
                    if matches!(s, Status::UpToDate { .. } | Status::Failed { .. } | Status::Cant { .. }) {
                        note(&format!("autotest: done ({s:?}), quitting"));
                        let _ = crate::ui::flush_save(app);
                        quit();
                        break;
                    }
                    if rx.changed().await.is_err() {
                        break;
                    }
                }
            });
        }
    });
}

/// A test: what Settings → About → Updates shows right now, into the log.
async fn log_card() {
    // One frame for the card to catch up with the status.
    crate::platform::sleep_ms(120).await;
    let js = "const c = document.querySelector('.upd-card'); return c ? c.innerText.replace(/\\s*\\n\\s*/g, ' | ') : '(no card)';";
    if let Ok(text) = document::eval(js).join::<String>().await {
        note(&format!("card: {text}"));
    }
}

/// The toast "Mono 0.2.0 is ready · Restart", unless it was shown for this version today.
/// Only while the window is visible: a Mono closed to the menu bar or the tray would show it
/// to no one. The minute clock offers it again (and does at once when the window comes back).
fn offer(app: App, version: &str) {
    if !crate::ui::page_visible() {
        return;
    }
    let key = today_key(version);
    if !with_saved(|s| std::mem::replace(&mut s.toasted, key.clone()) != key) {
        return;
    }
    let msg = app.t().upd_ready.replace("{v}", version);
    app.notify_action(msg, crate::state::ToastAction::Restart, 12_000);
}

/// A newer version is out, but this copy can't install it (run from the download, a folder
/// it may not change): said once per version, with the website's Download button.
fn tell_cant(app: App, version: &str) {
    if !crate::ui::page_visible() {
        return;
    }
    if !with_saved(|s| std::mem::replace(&mut s.told, version.to_string()) != version) {
        return;
    }
    let msg = app.t().upd_out.replace("{v}", version);
    app.notify_action(msg, crate::state::ToastAction::Download, 12_000);
}

/// How long after a check the next automatic one is due: a day, or an hour when the last one
/// couldn't reach the server or read what it sent (offline at start, a captive portal, a
/// cache mid-release) — not a whole day of "no connection".
fn next_check_after(last: &Status) -> Duration {
    match last {
        Status::Failed { why: Why::Network | Why::Timeout | Why::Server | Why::Secure | Why::Signature } => Duration::from_secs(3600),
        _ => Duration::from_secs(24 * 3600),
    }
}

/// From the minute clock (`ui::clock_tick`): a toast not seen yet (the window was hidden),
/// and a check when the next one is due. Only comparisons: nothing wakes up for it.
pub fn tick(app: App) {
    let s = status();
    match &s {
        Status::Ready { version, .. } => offer(app, version),
        Status::Cant { version, .. } => tell_cant(app, version),
        _ => {}
    }
    let after = next_check_after(&s);
    let due = LAST_CHECK.lock().ok().and_then(|l| *l).is_some_and(|t| t.elapsed().is_ok_and(|e| e >= after));
    if due && app.data.peek().settings.auto_update && !BUSY.load(Ordering::Relaxed) {
        check_now(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_servers_and_the_local_test_one() {
        assert_eq!(allowed_base("https://updates.example.org/mono", false), Some(false));
        assert_eq!(allowed_base("https://u.example.org", false), Some(false));
        for bad in ["http://updates.example.org/mono", "ftp://x/y", "file:///etc", "https://", "https://:443/x", "https://a b/c", "https://u.example.org/m?x=1", "https://user@host/x"] {
            assert_eq!(allowed_base(bad, false), None, "{bad}");
            assert_eq!(allowed_base(bad, true), None, "{bad} (test)");
        }
        // The test override: plain http only to this computer.
        assert_eq!(allowed_base("http://127.0.0.1:8765/upd", true), Some(true));
        assert_eq!(allowed_base("http://localhost:8765", true), Some(true));
        assert_eq!(allowed_base("http://127.0.0.1:8765/upd", false), None);
        assert_eq!(allowed_base("http://127.0.0.2:8765/upd", true), None);
        assert_eq!(allowed_base("http://localhost.evil.com/upd", true), None);
        assert_eq!(allowed_base("http://127.0.0.1:x/upd", true), None);
    }

    #[test]
    fn the_running_bundle_is_found_from_the_program() {
        assert_eq!(bundle_of(Path::new("/Applications/Mono.app/Contents/MacOS/Mono")), Some(PathBuf::from("/Applications/Mono.app")));
        assert_eq!(bundle_of(Path::new("/Users/me/Projects/Mono/target/debug/mono")), None);
        assert_eq!(bundle_of(Path::new("/x/Mono/Contents/MacOS/Mono")), None);
        let app = Path::new("/Applications/Mono.app");
        assert_eq!(staged_path(app, "0.2.0"), PathBuf::from("/Applications/.Mono-update-0.2.0"));
        assert!(old_path(app).to_string_lossy().starts_with("/Applications/.Mono-old-"));
        assert!(old_path(app).to_string_lossy().ends_with(".app"));
        assert_eq!(safe_name("1.0.0-rc/1"), "1.0.0-rc_1");
    }

    #[test]
    fn a_failed_check_is_tried_again_within_the_hour() {
        let at = chrono::NaiveDate::from_ymd_opt(2026, 11, 18).unwrap().and_hms_opt(10, 0, 0).unwrap();
        let hour = Duration::from_secs(3600);
        for why in [Why::Network, Why::Timeout, Why::Server, Why::Secure, Why::Signature] {
            assert_eq!(next_check_after(&Status::Failed { why }), hour, "{why:?}");
        }
        // Up to date, or a failure that an hour won't change: tomorrow.
        for s in [Status::UpToDate { at }, Status::Failed { why: Why::Install }, Status::Failed { why: Why::Disk }, Status::Idle] {
            assert_eq!(next_check_after(&s), 24 * hour, "{s:?}");
        }
    }

    /// The tidying up removes the replaced bundle and staged copies of this version or older,
    /// and keeps one staged for a newer version.
    #[test]
    fn leftovers_beside_the_app() {
        let dir = std::env::temp_dir().join(format!("mono-upd-left-{}-{:x}", std::process::id(), crate::platform::random_u64()));
        let app = dir.join("Mono.app");
        let newer = format!("9{VERSION}");
        for n in ["Mono.app", ".Mono-old-0.0.1.app", ".Mono-update-0.0.1", &format!(".Mono-update-{VERSION}"), &format!(".Mono-update-{newer}"), ".Mono-update-junk", ".Other-update-0.0.1", "Notes.app"] {
            std::fs::create_dir_all(dir.join(n)).unwrap();
        }
        let names: Vec<String> = leftovers(&app).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        let mut want = vec![".Mono-old-0.0.1.app".to_string(), ".Mono-update-0.0.1".into(), format!(".Mono-update-{VERSION}"), ".Mono-update-junk".into()];
        want.sort();
        assert_eq!(names, want);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The real one-step swap of two folders (APFS, where the tests run on a Mac).
    #[cfg(target_os = "macos")]
    #[test]
    fn folders_swap_names_in_one_step() {
        let dir = std::env::temp_dir().join(format!("mono-upd-xchg-{}-{:x}", std::process::id(), crate::platform::random_u64()));
        let (a, b) = (dir.join("Mono.app"), dir.join(".Mono-update-0.2.0"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("v"), b"old").unwrap();
        std::fs::write(b.join("v"), b"new").unwrap();
        match exchange(&b, &a) {
            Ok(()) => {
                assert_eq!(std::fs::read(a.join("v")).unwrap(), b"new");
                assert_eq!(std::fs::read(b.join("v")).unwrap(), b"old");
            }
            // Not APFS (the temporary folder on another disk): the two-rename way is tested in files.
            Err(e) => assert_eq!(e.kind(), std::io::ErrorKind::Unsupported, "{e}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn curl_failures_in_a_few_words() {
        assert_eq!(curl_why(Some(22), "curl: (22) The requested URL returned error: 404"), Why::Server);
        assert_eq!(curl_why(Some(6), "curl: (6) Could not resolve host"), Why::Network);
        assert_eq!(curl_why(Some(28), ""), Why::Timeout);
        assert_eq!(curl_why(Some(60), ""), Why::Secure);
        assert_eq!(curl_why(None, ""), Why::Network);
    }

    /// The real curl against a small local server: the manifest, its signature and a blob,
    /// a tampered blob, a blob bigger than announced.
    #[test]
    fn downloads_are_checked() {
        use std::io::{Read, Write};
        if crate::platform::curl().arg("--version").output().is_err() {
            return;
        }
        let good = b"the real file".repeat(1000);
        let entry = FileEntry { path: "NOTICE.md".into(), sha256: format::sha256_hex(&good), size: good.len() as u64, gz: format::gzip(&good).len() as u64, exec: false };
        let gz = format::gzip(&good);
        let evil = format::gzip(&b"the evil file".repeat(1000));
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let sha = entry.sha256.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(3) {
                let Ok(mut s) = stream else { continue };
                let mut req = [0u8; 2048];
                let n = s.read(&mut req).unwrap_or(0);
                let req = String::from_utf8_lossy(&req[..n]).to_string();
                let body: Vec<u8> = if req.starts_with(&format!("GET /good/files/{sha}.gz ")) {
                    gz.clone()
                } else if req.starts_with(&format!("GET /evil/files/{sha}.gz ")) {
                    evil.clone()
                } else {
                    vec![0u8; 3_000_000]
                };
                let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes());
                let _ = s.write_all(&body);
            }
        });
        let src = |dir: &str| Source { base: format!("http://127.0.0.1:{port}/{dir}"), keys: vec![], local: true };
        let mut seen = 0u64;
        assert_eq!(blob(&src("good"), &entry, &mut |n| seen = n).unwrap(), good);
        assert_eq!(seen, entry.gz);
        assert_eq!(blob(&src("evil"), &entry, &mut |_| {}), Err(Why::Damaged), "another file under the name");
        assert_eq!(blob(&src("big"), &entry, &mut |_| {}), Err(Why::Damaged), "more than the limit");
    }
}
