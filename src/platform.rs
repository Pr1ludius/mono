//! Platform glue: persistence, timers, file downloads.
//! Web uses localStorage; the desktop app (macOS, Windows) a JSON file in the user's data folder.

use crate::model::Data;

#[cfg(target_arch = "wasm32")]
const KEY: &str = "mono.data.v1";

/// The user's chosen time zone (None = follow the system). Set by the UI from Settings.
static TIME_ZONE: std::sync::Mutex<Option<chrono_tz::Tz>> = std::sync::Mutex::new(None);

/// Use `name` (IANA, e.g. "Europe/Berlin") for the clock, or the system zone when None/unknown.
pub fn set_time_zone(name: Option<&str>) {
    let tz = name.and_then(|n| n.parse::<chrono_tz::Tz>().ok());
    if let Ok(mut g) = TIME_ZONE.lock() {
        *g = tz;
    }
}

/// Wall-clock time now, in the chosen time zone.
pub fn now() -> chrono::NaiveDateTime {
    let tz = TIME_ZONE.lock().ok().and_then(|g| *g);
    match tz {
        Some(tz) => chrono::Utc::now().with_timezone(&tz).naive_local(),
        None => chrono::Local::now().naive_local(),
    }
}

/// A UTC time as wall-clock time in the chosen time zone (the system zone when none is set).
pub fn utc_to_clock(utc: chrono::NaiveDateTime) -> chrono::NaiveDateTime {
    use chrono::TimeZone;
    let tz = TIME_ZONE.lock().ok().and_then(|g| *g);
    match tz {
        Some(tz) => tz.from_utc_datetime(&utc).naive_local(),
        None => chrono::Local.from_utc_datetime(&utc).naive_local(),
    }
}

/// A wall-clock time in the chosen time zone (the system zone when none is set) as UTC.
/// A time skipped by a daylight-saving jump counts as the moment right after the jump.
#[cfg_attr(not(all(feature = "desktop", target_os = "macos")), allow(dead_code))]
pub fn clock_to_utc(clock: chrono::NaiveDateTime) -> chrono::NaiveDateTime {
    use chrono::TimeZone;
    fn in_zone<Z: TimeZone>(z: &Z, t: chrono::NaiveDateTime) -> chrono::NaiveDateTime {
        z.from_local_datetime(&t)
            .earliest()
            .or_else(|| z.from_local_datetime(&(t + chrono::Duration::hours(1))).earliest())
            .map(|d| d.naive_utc())
            .unwrap_or(t)
    }
    let tz = TIME_ZONE.lock().ok().and_then(|g| *g);
    match tz {
        Some(tz) => in_zone(&tz, clock),
        None => in_zone(&chrono::Local, clock),
    }
}

/// Does the clock follow the system time zone (no zone chosen in Settings, or an unknown
/// one)? Then event times are wall-clock times that move along when the computer changes zone.
#[cfg_attr(not(all(feature = "desktop", target_os = "macos")), allow(dead_code))]
pub fn follows_system_zone() -> bool {
    TIME_ZONE.lock().ok().is_none_or(|g| g.is_none())
}

/// The system's IANA time zone name, if it can be found.
pub fn system_time_zone() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        let fmt = js_sys::Intl::DateTimeFormat::new(&js_sys::Array::new(), &js_sys::Object::new());
        let opts = fmt.resolved_options();
        js_sys::Reflect::get(&opts, &"timeZone".into()).ok()?.as_string()
    }
    #[cfg(windows)]
    {
        crate::win::system_time_zone()
    }
    #[cfg(all(not(target_arch = "wasm32"), not(windows)))]
    {
        // macOS / Linux: /etc/localtime -> …/zoneinfo/Europe/Berlin
        let target = std::fs::read_link("/etc/localtime").ok()?;
        let s = target.to_string_lossy().to_string();
        s.split("zoneinfo/").nth(1).map(|z| z.to_string())
    }
}

/// Every IANA zone name of the form Region/City (for the picker).
pub fn time_zones() -> Vec<&'static str> {
    chrono_tz::TZ_VARIANTS
        .iter()
        .map(|t| t.name())
        .filter(|n| n.contains('/') && !n.starts_with("Etc/") && !n.starts_with("SystemV/") && !n.starts_with("US/") && n.chars().next().is_some_and(|c| c.is_ascii_uppercase()))
        .collect()
}

/// Minutes the zone `name` is ahead of the clock's zone right now (None if unknown).
pub fn offset_from_clock(name: &str) -> Option<i64> {
    use chrono::Offset;
    let other: chrono_tz::Tz = name.parse().ok()?;
    let now = chrono::Utc::now();
    let theirs = now.with_timezone(&other).offset().fix().local_minus_utc() as i64;
    let tz = TIME_ZONE.lock().ok().and_then(|g| *g);
    let ours = match tz {
        Some(tz) => now.with_timezone(&tz).offset().fix().local_minus_utc() as i64,
        None => chrono::Local::now().offset().fix().local_minus_utc() as i64,
    };
    Some((theirs - ours) / 60)
}

/// A short name for a zone right now: its abbreviation ("CET", "EST", "MSK"), else its
/// offset ("UTC+4") where the zone has no letters of its own. Empty if unknown.
pub fn zone_abbr(name: &str) -> String {
    use chrono_tz::OffsetName;
    let Ok(tz) = name.parse::<chrono_tz::Tz>() else { return String::new() };
    let off = chrono::Utc::now().with_timezone(&tz);
    match off.offset().abbreviation() {
        Some(a) if a.chars().any(|c| c.is_ascii_alphabetic()) && !a.starts_with(['+', '-']) => a.to_string(),
        _ => utc_offset(name),
    }
}

/// "UTC+3" style offset of a zone right now.
pub fn utc_offset(name: &str) -> String {
    use chrono::Offset;
    let Ok(tz) = name.parse::<chrono_tz::Tz>() else { return String::new() };
    let secs = chrono::Utc::now().with_timezone(&tz).offset().fix().local_minus_utc();
    let (sign, secs) = if secs < 0 { ('−', -secs) } else { ('+', secs) };
    let (h, m) = (secs / 3600, (secs % 3600) / 60);
    if m == 0 { format!("UTC{sign}{h}") } else { format!("UTC{sign}{h}:{m:02}") }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::KEY;
    use wasm_bindgen::JsCast;

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    pub fn load_raw() -> Option<String> {
        storage()?.get_item(KEY).ok()?
    }

    /// See [`super::keep_unreadable`]: the copy goes to `localStorage["mono.data.unreadable"]`.
    pub fn keep_unreadable() -> Option<super::Unreadable> {
        let st = storage()?;
        let raw = st.get_item(KEY).ok()??;
        if raw.trim().is_empty() {
            return None;
        }
        let side = "mono.data.unreadable";
        let kept = st.get_item(side).ok().flatten().as_deref() == Some(raw.as_str()) || st.set_item(side, &raw).is_ok();
        Some(super::Unreadable { kept, copy: None })
    }

    /// All background photos together may use at most this many characters, so the
    /// browser's small storage quota (about 5 MB) always keeps room for the calendar itself.
    const ASSET_BUDGET: usize = 2_200_000;

    /// Big values (background photos) live beside the data, not inside it.
    pub fn save_asset(key: &str, value: &str) -> bool {
        let Some(st) = storage() else { return false };
        let name = format!("mono.asset.{key}");
        let others: usize = (0..st.length().unwrap_or(0))
            .filter_map(|i| st.key(i).ok().flatten())
            .filter(|k| k.starts_with("mono.asset.") && *k != name)
            .filter_map(|k| st.get_item(&k).ok().flatten())
            .map(|v| v.len())
            .sum();
        if others + value.len() > ASSET_BUDGET {
            return false;
        }
        st.set_item(&name, value).is_ok()
    }
    pub fn load_asset(key: &str) -> Option<String> {
        storage()?.get_item(&format!("mono.asset.{key}")).ok()?
    }
    pub fn remove_asset(key: &str) {
        if let Some(st) = storage() {
            let _ = st.remove_item(&format!("mono.asset.{key}"));
        }
    }

    /// Animated backgrounds and videos: the chosen file itself, stored in IndexedDB (local
    /// storage holds only a few MB). Taken straight from the page's file input, so a large
    /// video never passes through the app's own memory.
    pub async fn save_media_from_input(key: &str, input_id: &str) -> Result<(), super::MediaSaveError> {
        use dioxus::prelude::document;
        let mut ev = document::eval(&format!(
            "{}
            const [key, id] = await dioxus.recv();
            try {{
              const el = document.getElementById(id);
              // A shortened copy made from the chosen file (a long sound, see sound.js) goes in its place.
              const prep = window.__monoMediaPrep || {{}};
              const f = prep[key] || (el && el.files && el.files[0]);
              delete prep[key];
              if (!f) throw new Error('no file');
              try {{
                await monoIdb('readwrite', st => st.put(f, key));
              }} catch (e) {{
                // A private window (Safari) can't store files at all, only their bytes.
                if (!e || e.name !== 'UnknownError') throw e;
                const files = /blob|file/i.test(e.message || '');
                try {{
                  const buf = await f.arrayBuffer();
                  await monoIdb('readwrite', st => st.put({{ buf, type: f.type }}, key));
                }} catch (e2) {{
                  throw e2 && e2.name === 'QuotaExceededError' ? e2 : {{ name: files ? 'Private' : 'Failed' }};
                }}
              }}
              dioxus.send('ok');
            }} catch (e) {{
              dioxus.send(e && e.name === 'QuotaExceededError' ? 'room' : e && e.name === 'Private' ? 'private' : 'failed');
            }}",
            super::IDB_JS
        ));
        ev.send((key, input_id)).map_err(|_| super::MediaSaveError::Failed)?;
        match ev.recv::<String>().await.as_deref() {
            Ok("ok") => Ok(()),
            Ok("room") => Err(super::MediaSaveError::NoRoom),
            Ok("private") => Err(super::MediaSaveError::Private),
            _ => Err(super::MediaSaveError::Failed),
        }
    }
    pub fn remove_media(key: &str) {
        let key = serde_json::to_string(key).unwrap_or_default();
        dioxus::prelude::document::eval(&format!("{}\nmonoIdb('readwrite', st => st.delete({key})).catch(() => {{}});", super::IDB_JS));
    }

    /// False when the browser refused (storage full).
    pub fn save_raw(s: &str) -> bool {
        storage().map(|st| st.set_item(KEY, s).is_ok()).unwrap_or(false)
    }

    /// Small state beside the calendar (sync): `localStorage["mono.<name>"]`.
    pub fn save_side(name: &str, value: &str) -> bool {
        storage().map(|st| st.set_item(&format!("mono.{name}"), value).is_ok()).unwrap_or(false)
    }
    pub fn load_side(name: &str) -> Option<String> {
        storage()?.get_item(&format!("mono.{name}")).ok()?
    }
    pub fn remove_side(name: &str) {
        if let Some(st) = storage() {
            let _ = st.remove_item(&format!("mono.{name}"));
        }
    }

    pub async fn sleep_ms(ms: u32) {
        gloo_timers::future::TimeoutFuture::new(ms).await;
    }

    pub fn download(filename: &str, mime: &str, contents: &str) -> super::Saved {
        use super::Saved;
        let Some(win) = web_sys::window() else { return Saved::Failed };
        let Some(doc) = win.document() else { return Saved::Failed };
        let parts = js_sys::Array::new();
        parts.push(&wasm_bindgen::JsValue::from_str(contents));
        let opts = web_sys::BlobPropertyBag::new();
        opts.set_type(mime);
        let Ok(blob) = web_sys::Blob::new_with_str_sequence_and_options(&parts, &opts) else { return Saved::Failed };
        let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else { return Saved::Failed };
        let mut saved = Saved::Failed;
        if let Ok(el) = doc.create_element("a") {
            if let Ok(a) = el.dyn_into::<web_sys::HtmlAnchorElement>() {
                a.set_href(&url);
                a.set_download(filename);
                a.click();
                saved = Saved::Browser;
            }
        }
        let _ = web_sys::Url::revoke_object_url(&url);
        saved
    }

    /// The browser shows its own downloads.
    pub fn reveal(_path: &std::path::Path) {}
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use std::path::PathBuf;

    /// ~/Library/Application Support/Mono on a Mac, %APPDATA%\Mono on Windows (created).
    /// For testing only: `MONO_DATA_DIR=/some/folder` (when set and not empty) uses that
    /// folder instead, so a test copy never reads or writes the real calendar.
    pub fn data_dir() -> PathBuf {
        let dir = match std::env::var_os("MONO_DATA_DIR").filter(|d| !d.is_empty()) {
            Some(d) => PathBuf::from(d),
            None => dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("Mono"),
        };
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn data_path() -> PathBuf {
        data_dir().join("data.json")
    }

    fn asset_path(key: &str) -> PathBuf {
        let safe: String = key.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
        data_path().with_file_name(format!("{safe}.dataurl"))
    }
    pub fn save_asset(key: &str, value: &str) -> bool {
        std::fs::write(asset_path(key), value).is_ok()
    }
    pub fn load_asset(key: &str) -> Option<String> {
        std::fs::read_to_string(asset_path(key)).ok()
    }
    pub fn remove_asset(key: &str) {
        let _ = std::fs::remove_file(asset_path(key));
    }

    /// Animated backgrounds and videos: the chosen file itself, copied next to data.json
    /// ("bg-0" → bg-0.media). The page reads it through `ui::backdrop`'s asset handler.
    pub fn media_file(key: &str) -> PathBuf {
        let safe: String = key.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
        data_path().with_file_name(format!("{safe}.media"))
    }
    /// Copied whole or not at all.
    pub fn save_media_file(key: &str, from: &std::path::Path) -> Result<(), super::MediaSaveError> {
        copy_contents(from, &media_file(key))
    }
    /// The same, counting the bytes copied so far into `done` (a big video is copied on its
    /// own thread while the window shows how far it got).
    pub fn save_media_file_counted(key: &str, from: &std::path::Path, done: &std::sync::atomic::AtomicU64) -> Result<(), super::MediaSaveError> {
        copy_contents_counted(from, &media_file(key), Some(done))
    }

    /// Bytes made by the page (a long sound cut to what plays), written whole or not at all.
    pub fn save_media_bytes(key: &str, bytes: &[u8]) -> Result<(), super::MediaSaveError> {
        let to = media_file(key);
        let tmp = to.with_extension("media.tmp");
        if tmp.exists() {
            unlock(&tmp);
            let _ = std::fs::remove_file(&tmp);
        }
        let res = std::fs::write(&tmp, bytes).and_then(|_| {
            if to.exists() {
                unlock(&to);
            }
            std::fs::rename(&tmp, &to)
        });
        res.map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            media_error(&e)
        })
    }

    fn media_error(e: &std::io::Error) -> super::MediaSaveError {
        // ENOSPC (macOS / Linux) and ERROR_DISK_FULL / ERROR_HANDLE_DISK_FULL (Windows).
        if matches!(e.raw_os_error(), Some(28) | Some(112) | Some(39)) {
            super::MediaSaveError::NoRoom
        } else {
            super::MediaSaveError::Failed
        }
    }

    /// Only the bytes are copied, never the file's flags or attributes: `fs::copy` would carry
    /// over Finder's "Locked" (macOS) or "Read-only" (Windows), and a locked copy could then
    /// be neither put in place nor removed, blocking every later file for that look or sound.
    pub fn copy_contents(from: &std::path::Path, to: &std::path::Path) -> Result<(), super::MediaSaveError> {
        copy_contents_counted(from, to, None)
    }
    pub(super) fn copy_contents_counted(from: &std::path::Path, to: &std::path::Path, done: Option<&std::sync::atomic::AtomicU64>) -> Result<(), super::MediaSaveError> {
        use std::io::{Read, Write};
        let tmp = to.with_extension("media.tmp");
        // Left over from before (also a locked one an older version made).
        if tmp.exists() {
            unlock(&tmp);
            let _ = std::fs::remove_file(&tmp);
        }
        // On APFS (every Mac disk) a clone is instant and takes no extra space: the copy
        // shares the video's blocks until one of them changes. Other disks copy the bytes.
        #[cfg(target_os = "macos")]
        if let Some(len) = clone_file(from, &tmp) {
            if let Some(done) = done {
                done.fetch_add(len, std::sync::atomic::Ordering::Relaxed);
            }
            let res = (|| {
                if to.exists() {
                    unlock(to);
                }
                std::fs::rename(&tmp, to)
            })();
            return res.map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                media_error(&e)
            });
        }
        let res = (|| {
            let mut src = std::fs::File::open(from)?;
            let mut out = std::fs::File::create(&tmp)?;
            match done {
                None => {
                    std::io::copy(&mut src, &mut out)?;
                }
                Some(done) => {
                    let mut buf = vec![0u8; 4 << 20];
                    loop {
                        let n = match src.read(&mut buf) {
                            Ok(0) => break,
                            Ok(n) => n,
                            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                            Err(e) => return Err(e),
                        };
                        out.write_all(&buf[..n])?;
                        done.fetch_add(n as u64, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            }
            out.flush()?;
            out.sync_all()?;
            drop(out);
            if to.exists() {
                unlock(to);
            }
            std::fs::rename(&tmp, to)
        })();
        res.map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            media_error(&e)
        })
    }

    /// An APFS clone of `from` at `to` (which must not exist), made ours: no "Locked" flag,
    /// not read-only, no attributes carried over. The file's size, or None when the disk
    /// can't clone (another file system, another volume) — then nothing is left at `to`.
    #[cfg(target_os = "macos")]
    pub(super) fn clone_file(from: &std::path::Path, to: &std::path::Path) -> Option<u64> {
        use std::os::unix::ffi::OsStrExt;
        extern "C" {
            fn clonefile(src: *const std::ffi::c_char, dst: *const std::ffi::c_char, flags: u32) -> std::ffi::c_int;
            fn listxattr(path: *const std::ffi::c_char, buf: *mut std::ffi::c_char, size: usize, options: std::ffi::c_int) -> isize;
            fn removexattr(path: *const std::ffi::c_char, name: *const std::ffi::c_char, options: std::ffi::c_int) -> std::ffi::c_int;
        }
        // Only plain files: a folder clones too, and a symlink would be cloned as the link
        // itself (the byte copy reads the file it points to).
        let meta = std::fs::symlink_metadata(from).ok()?;
        if !meta.file_type().is_file() {
            return None;
        }
        let src = std::ffi::CString::new(from.as_os_str().as_bytes()).ok()?;
        let dst = std::ffi::CString::new(to.as_os_str().as_bytes()).ok()?;
        // CLONE_NOFOLLOW | CLONE_NOOWNERCOPY.
        // SAFETY: two valid NUL-terminated paths.
        if unsafe { clonefile(src.as_ptr(), dst.as_ptr(), 0x1 | 0x2) } != 0 {
            return None;
        }
        // (`from` became a link meanwhile: what it points to is never touched.)
        if !std::fs::symlink_metadata(to).is_ok_and(|m| m.file_type().is_file()) {
            let _ = std::fs::remove_file(to);
            return None;
        }
        unlock(to);
        // Quarantine, Finder info (which can hold "Locked" too) and the rest: not ours to keep.
        // SAFETY: valid path; the buffer is sized by the first call.
        unsafe {
            let n = listxattr(dst.as_ptr(), std::ptr::null_mut(), 0, 0x1);
            if n > 0 {
                let mut names = vec![0u8; n as usize];
                let n = listxattr(dst.as_ptr(), names.as_mut_ptr().cast(), names.len(), 0x1);
                if n > 0 {
                    for name in names[..n as usize].split(|b| *b == 0).filter(|s| !s.is_empty()) {
                        if let Ok(name) = std::ffi::CString::new(name) {
                            removexattr(dst.as_ptr(), name.as_ptr(), 0x1);
                        }
                    }
                }
            }
        }
        match std::fs::symlink_metadata(to) {
            Ok(m) if m.file_type().is_file() && m.len() == meta.len() && !m.permissions().readonly() => Some(m.len()),
            _ => {
                unlock(to);
                let _ = std::fs::remove_file(to);
                None
            }
        }
    }

    /// Make a file of ours removable and replaceable again: no "Locked" flag (macOS), not
    /// read-only.
    fn unlock(p: &std::path::Path) {
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::ffi::OsStrExt;
            extern "C" {
                fn chflags(path: *const std::ffi::c_char, flags: std::ffi::c_uint) -> std::ffi::c_int;
            }
            if let Ok(c) = std::ffi::CString::new(p.as_os_str().as_bytes()) {
                // SAFETY: a valid NUL-terminated path; chflags only reads it.
                unsafe {
                    chflags(c.as_ptr(), 0);
                }
            }
        }
        if let Ok(m) = std::fs::metadata(p) {
            let mut perm = m.permissions();
            if perm.readonly() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    perm.set_mode(perm.mode() | 0o600);
                }
                #[cfg(not(unix))]
                #[allow(clippy::permissions_set_readonly_false)]
                perm.set_readonly(false);
                let _ = std::fs::set_permissions(p, perm);
            }
        }
    }

    pub fn remove_media(key: &str) {
        let p = media_file(key);
        if std::fs::remove_file(&p).is_err() && p.exists() {
            unlock(&p);
            let _ = std::fs::remove_file(&p);
        }
    }
    /// A file that passed its checks under a temporary key takes the place of the old one.
    pub fn rename_media(from: &str, to: &str) -> bool {
        let to = media_file(to);
        if to.exists() {
            unlock(&to);
        }
        std::fs::rename(media_file(from), to).is_ok()
    }

    pub fn load_raw() -> Option<String> {
        std::fs::read_to_string(data_path()).ok()
    }

    /// See [`super::keep_unreadable`]: the copy is "data.unreadable-2026-11-18-093012.json"
    /// next to data.json (the same file kept before is not copied again).
    pub fn keep_unreadable() -> Option<super::Unreadable> {
        keep_unreadable_at(&data_path())
    }
    pub fn keep_unreadable_at(p: &std::path::Path) -> Option<super::Unreadable> {
        std::fs::metadata(p).ok()?;
        let Ok(bytes) = std::fs::read(p) else { return Some(super::Unreadable { kept: false, copy: None }) };
        if bytes.iter().all(|b| b.is_ascii_whitespace()) {
            return None;
        }
        let dir = p.parent().map(|d| d.to_path_buf()).unwrap_or_default();
        let earlier = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).find(|q| {
            q.file_name().is_some_and(|n| n.to_string_lossy().starts_with("data.unreadable-"))
                && std::fs::metadata(q).is_ok_and(|m| m.len() == bytes.len() as u64)
                && std::fs::read(q).is_ok_and(|b| b == bytes)
        });
        if let Some(q) = earlier {
            return Some(super::Unreadable { kept: true, copy: Some(q) });
        }
        let name = format!("data.unreadable-{}.json", chrono::Local::now().format("%Y-%m-%d-%H%M%S"));
        let copy = dir.join(&name);
        let tmp = dir.join(format!("{name}.tmp"));
        let kept = std::fs::write(&tmp, &bytes).is_ok() && std::fs::rename(&tmp, &copy).is_ok();
        if !kept {
            let _ = std::fs::remove_file(&tmp);
        }
        Some(super::Unreadable { kept, copy: kept.then_some(copy) })
    }

    pub fn data_modified() -> Option<std::time::SystemTime> {
        std::fs::metadata(data_path()).ok()?.modified().ok()
    }

    /// False when the file could not be written (disk full, no permission).
    pub fn save_raw(s: &str) -> bool {
        let p = data_path();
        let tmp = p.with_extension("json.tmp");
        std::fs::write(&tmp, s).is_ok() && std::fs::rename(tmp, p).is_ok()
    }

    /// Small state beside the calendar (sync): a file next to data.json ("sync.base" →
    /// sync-base.txt), written whole or not at all.
    fn side_path(name: &str) -> PathBuf {
        let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        data_path().with_file_name(format!("{safe}.txt"))
    }
    pub fn save_side(name: &str, value: &str) -> bool {
        let p = side_path(name);
        let tmp = p.with_extension("txt.tmp");
        std::fs::write(&tmp, value).is_ok() && std::fs::rename(tmp, p).is_ok()
    }
    pub fn load_side(name: &str) -> Option<String> {
        std::fs::read_to_string(side_path(name)).ok()
    }
    pub fn remove_side(name: &str) {
        let _ = std::fs::remove_file(side_path(name));
    }

    pub async fn sleep_ms(ms: u32) {
        tokio::time::sleep(std::time::Duration::from_millis(ms as u64)).await;
    }

    /// Saved straight into the Downloads folder, under a dated name that is not taken yet
    /// ("mono-backup-2026-11-17.json", then "…-2.json"): a second backup never replaces the first.
    pub fn download(filename: &str, _mime: &str, contents: &str) -> super::Saved {
        let dir = dirs::download_dir().or_else(|| dirs::home_dir().map(|h| h.join("Downloads"))).unwrap_or_else(|| PathBuf::from("."));
        let path = free_path(&dir, filename, super::now().date());
        match std::fs::write(&path, contents) {
            Ok(()) => super::Saved::File(path),
            Err(_) => super::Saved::Failed,
        }
    }

    fn free_path(dir: &std::path::Path, filename: &str, day: chrono::NaiveDate) -> PathBuf {
        dir.join(free_name(filename, day, |n| dir.join(n).exists()))
    }

    /// `filename` with the day added, and "-2", "-3" … while that name is `taken`.
    pub fn free_name(filename: &str, day: chrono::NaiveDate, taken: impl Fn(&str) -> bool) -> String {
        let (stem, ext) = match filename.rfind('.') {
            Some(i) if i > 0 => filename.split_at(i),
            _ => (filename, ""),
        };
        let base = format!("{stem}-{}", day.format("%Y-%m-%d"));
        (1..10_000)
            .map(|n| if n == 1 { format!("{base}{ext}") } else { format!("{base}-{n}{ext}") })
            .find(|name| !taken(name))
            .unwrap_or_else(|| filename.to_string())
    }

    /// Show a saved file in Finder / Explorer (selected).
    pub fn reveal(path: &std::path::Path) {
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // Explorer wants `/select,"<path>"` as one raw argument.
            let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        if let Some(dir) = path.parent() {
            let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
        }
    }
}

/// What became of a file handed to [`download`].
#[derive(Clone, Debug, PartialEq)]
pub enum Saved {
    /// The browser took it (and shows its own download).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    Browser,
    /// Written to this file (desktop app).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    File(std::path::PathBuf),
    Failed,
}

pub use imp::{download, reveal, sleep_ms};
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(not(windows), allow(unused_imports))]
pub use imp::data_dir;

/// Is this a Mac (or an iPhone / iPad in the browser)? Keyboard hints then use ⌘ and ⇧;
/// everywhere else they read "Ctrl+…" (the shortcuts themselves accept both keys).
pub fn is_mac() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        thread_local! {
            static MAC: bool = web_sys::window().is_some_and(|w| {
                let n = w.navigator();
                let ua = n.user_agent().unwrap_or_default();
                let platform = n.platform().unwrap_or_default();
                // iOS user agents say "like Mac OS X" too.
                !ua.contains("Android") && (platform.starts_with("Mac") || platform.starts_with("iP") || ua.contains("Mac OS X"))
            });
        }
        MAC.with(|m| *m)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        cfg!(target_os = "macos")
    }
}

/// Round 19 — a touch screen with no mouse or trackpad (a phone, a tablet): no keys to name.
/// Web only; the apps always say false.
pub fn touch_only() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.match_media("(hover: none) and (pointer: coarse)").ok().flatten())
            .is_some_and(|m| m.matches())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

/// Current viewport width in CSS px (web only).
pub fn viewport_width() -> Option<f64> {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()?.inner_width().ok()?.as_f64()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

pub fn load() -> Option<Data> {
    // Desktop: start-up reads the file several times (window colours, menu, the app itself);
    // parse it once per version of the file and hand out copies.
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::Mutex;
        static CACHE: Mutex<Option<(std::time::SystemTime, Data)>> = Mutex::new(None);
        let stamp = imp::data_modified();
        if let (Some(t), Ok(c)) = (stamp, CACHE.lock()) {
            if let Some((ct, d)) = c.as_ref() {
                if *ct == t {
                    return Some(d.clone());
                }
            }
        }
        let d = Data::from_json(&imp::load_raw()?)?;
        if let (Some(t), Ok(mut c)) = (stamp, CACHE.lock()) {
            *c = Some((t, d.clone()));
        }
        Some(d)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let raw = imp::load_raw()?;
        Data::from_json(&raw)
    }
}

/// The saved calendar is there, but this version can't read it (a newer Mono wrote it, or it
/// is damaged).
#[derive(Clone, Debug, PartialEq)]
pub struct Unreadable {
    /// A copy of it was kept beside the data.
    pub kept: bool,
    /// Desktop: where that copy is.
    pub copy: Option<std::path::PathBuf>,
}

/// For when [`load`] found nothing it could read: is there a saved calendar after all? Then a
/// copy of it is kept (desktop: "data.unreadable-<date>.json" beside data.json; web:
/// localStorage "mono.data.unreadable") before anything could write over it. None = nothing
/// saved yet (a first run).
pub use imp::keep_unreadable;

pub use imp::{load_asset, load_side, remove_asset, remove_media, remove_side, save_asset, save_side};
#[cfg(not(target_arch = "wasm32"))]
pub use imp::{media_file, rename_media, save_media_bytes, save_media_file, save_media_file_counted};
#[cfg(target_arch = "wasm32")]
pub use imp::save_media_from_input;

/// The largest video accepted as a background. What a video costs:
/// - disk: Mono keeps its own copy (desktop: next to data.json, web: IndexedDB), so a long one
///   costs its size there, once;
/// - memory: next to nothing — the desktop app streams it in byte ranges of at most 8 MB, the
///   browser reads it from IndexedDB as it plays; a frame is decoded, shown, let go;
/// - battery: resolution × frame rate × codec, not length (see `ui::backdrop::VideoInfo`).
///
/// So the cap is about disk space only: 1 GB in the apps; 500 MB on the web, where the
/// browser's storage is shared with everything else on the site and may be evicted.
#[cfg(not(target_arch = "wasm32"))]
pub const MEDIA_MAX_BYTES: u64 = 1024 * 1024 * 1024;
#[cfg(target_arch = "wasm32")]
pub const MEDIA_MAX_BYTES: u64 = 500 * 1024 * 1024;

/// The largest photo, GIF or animated WebP accepted as a background: these are decoded whole
/// (an animation frame by frame into memory), so they are kept smaller.
pub const IMAGE_MAX_BYTES: u64 = 15 * 1024 * 1024;

/// Media (big files kept beside the data) come in two families: "bg-<look>" for backgrounds
/// (`ui::backdrop`) and "snd-<sound>" for sounds of your own (`sound`).
pub fn sound_media_key(sound: &str) -> String {
    format!("snd-{sound}")
}

/// Desktop: the page reads media from `/<MEDIA_ROUTE>/<key>` (see `ui::backdrop`'s handler,
/// byte ranges included, which video players ask for).
#[cfg(not(target_arch = "wasm32"))]
pub const MEDIA_ROUTE: &str = "mono-media";

/// A focus sound recording shipped with the app (`file` = "rain" → rain.m4a): in
/// Mono.app/Contents/Resources/ambient on macOS, in `ambient\` beside Mono.exe on Windows.
/// A debug build run from the source tree reads assets/sounds/ambient.
#[cfg(not(target_arch = "wasm32"))]
pub fn ambient_file(file: &str) -> Option<std::path::PathBuf> {
    if file.is_empty() || !file.chars().all(|c| c.is_ascii_lowercase()) {
        return None;
    }
    let name = format!("{file}.m4a");
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    #[cfg_attr(not(any(target_os = "macos", debug_assertions)), allow(unused_mut))]
    let mut places = vec![dir.join("ambient").join(&name)];
    #[cfg(target_os = "macos")]
    places.insert(0, dir.parent()?.join("Resources").join("ambient").join(&name));
    // (Not in release builds: they must not carry the build machine's folder names.)
    #[cfg(debug_assertions)]
    places.push(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sounds/ambient").join(&name));
    places.into_iter().find(|p| p.is_file())
}

/// The system's curl (subscribed calendars, sync, updates), by its full path: a program
/// started by name is looked for first in the folder of Mono.exe on Windows, where anything
/// called curl.exe would then run (a portable Mono in Downloads). macOS: /usr/bin/curl;
/// Windows: curl.exe in the system folder (Windows 10 1803 and later).
#[cfg(not(target_arch = "wasm32"))]
pub fn curl() -> std::process::Command {
    #[cfg(target_os = "macos")]
    let path = std::path::PathBuf::from("/usr/bin/curl");
    #[cfg(windows)]
    let path = {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
        }
        let mut buf = [0u16; 260];
        // SAFETY: a buffer of the size passed; the answer is its length without the NUL.
        let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
        let dir = if n > 0 && n < buf.len() {
            std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n]))
        } else {
            std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32")
        };
        dir.join("curl.exe")
    };
    #[cfg(not(any(target_os = "macos", windows)))]
    let path = std::path::PathBuf::from("curl");
    std::process::Command::new(path)
}

/// Where the page fetches media `key` (desktop; the web reads IndexedDB instead). `rev`
/// changes with every new file, so the webview never shows an old one.
pub fn media_url(key: &str, rev: u32) -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        Some(format!("/{MEDIA_ROUTE}/{key}?v={rev}"))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (key, rev);
        None
    }
}

/// Why a background file could not be kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MediaSaveError {
    /// The disk / the browser's storage is full.
    NoRoom,
    /// A private browser window that keeps no files (web only).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    Private,
    Failed,
}

/// `monoIdb(mode, st => request)`: one IndexedDB transaction on the "media" store of the
/// "mono" database (background files on the web), resolving with the request's result.
pub const IDB_JS: &str = r#"const monoIdb = (mode, fn) => new Promise((resolve, reject) => {
  if (!window.indexedDB) { reject(new Error('no indexedDB')); return; }
  const open = indexedDB.open('mono', 1);
  open.onupgradeneeded = () => open.result.createObjectStore('media');
  open.onerror = () => reject(open.error);
  open.onsuccess = () => {
    const db = open.result;
    let tx;
    try { tx = db.transaction('media', mode); } catch (e) { db.close(); reject(e); return; }
    const req = fn(tx.objectStore('media'));
    tx.oncomplete = () => { db.close(); resolve(req ? req.result : undefined); };
    tx.onerror = tx.onabort = () => { db.close(); reject(tx.error || (req && req.error)); };
  };
});"#;

/// A random number (identifiers, not security).
pub fn random_u64() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        let a = (js_sys::Math::random() * 4_294_967_296.0) as u64;
        let b = (js_sys::Math::random() * 4_294_967_296.0) as u64;
        (a << 32) ^ b
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::hash::{BuildHasher, Hasher};
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        h.finish()
    }
}

/// Standard base64 (for data: URLs).
pub fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Standard base64 back to bytes (padding and line breaks allowed). None = not base64.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let digits: Vec<u8> = s.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    let body = digits.strip_suffix(b"==").or_else(|| digits.strip_suffix(b"=")).unwrap_or(&digits);
    if body.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(body.len() * 3 / 4);
    for c in body.chunks(4) {
        let mut n = 0u32;
        for (i, &d) in c.iter().enumerate() {
            n |= val(d)? << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if c.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if c.len() > 3 {
            out.push(n as u8);
        }
    }
    Some(out)
}

/// When the saved data last changed on disk (desktop; None on the web), to skip
/// re-reading an unchanged file.
pub fn data_stamp() -> Option<std::time::SystemTime> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        imp::data_modified()
    }
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
}

/// Milliseconds on a steady clock (for debouncing).
pub fn mono_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::OnceLock;
        static START: OnceLock<std::time::Instant> = OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1000.0
    }
}

/// Run `f` right away when the page is about to go away or be hidden (web only): tab
/// closed, reloaded, switched away, app sent to the background. The callback runs
/// synchronously inside the browser event, so it still happens while the page unloads.
#[cfg(target_arch = "wasm32")]
pub fn on_page_leave(f: impl Fn() + 'static) {
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast;
    let Some(win) = web_sys::window() else { return };
    let f = std::rc::Rc::new(f);
    let g = f.clone();
    let leave = Closure::<dyn Fn()>::new(move || g());
    for ev in ["pagehide", "beforeunload"] {
        let _ = win.add_event_listener_with_callback(ev, leave.as_ref().unchecked_ref());
    }
    leave.forget();
    if let Some(doc) = win.document() {
        let d2 = doc.clone();
        let hidden = Closure::<dyn Fn()>::new(move || {
            if d2.hidden() {
                f();
            }
        });
        let _ = doc.add_event_listener_with_callback("visibilitychange", hidden.as_ref().unchecked_ref());
        hidden.forget();
    }
}

/// Persist the data. False when it could not be stored (e.g. the browser's storage is full).
pub fn save(data: &Data) -> bool {
    match serde_json::to_string(data) {
        Ok(s) => imp::save_raw(&s),
        Err(_) => false,
    }
}

/// Start dragging the native window (desktop build only; no-op on the web).
pub fn drag_window() {
    #[cfg(feature = "desktop")]
    dioxus::desktop::window().drag();
}

/// Round 44 — the Windows app has no system title bar: its toolbar is the title bar and shows
/// Mono's own window buttons (ui/toolbar.rs `CaptionButtons`, the widget's ✕). On a Mac and
/// on the web, never.
pub const OWN_CAPTION: bool = cfg!(all(windows, feature = "desktop"));

/// One of the window buttons (Windows, see [`OWN_CAPTION`]).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Caption {
    Minimize,
    /// Maximize, or restore a maximized window.
    Maximize,
    Close,
}

pub fn caption(c: Caption) {
    #[cfg(all(windows, feature = "desktop"))]
    crate::desktop::caption(c);
    #[cfg(not(all(windows, feature = "desktop")))]
    let _ = c;
}

/// The operating system / browser language (BCP-47-ish tag), if known.
pub fn system_lang() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()?.navigator().language()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        // macOS: the first preferred language, e.g. "de-DE" (asked directly, no helper process).
        #[cfg(target_os = "macos")]
        {
            if let Some(first) = objc2_foundation::NSLocale::preferredLanguages().firstObject() {
                return Some(first.to_string());
            }
            if let Ok(out) = std::process::Command::new("defaults").args(["read", "-g", "AppleLanguages"]).output() {
                let s = String::from_utf8_lossy(&out.stdout);
                if let Some(tag) = s.split('"').nth(1) {
                    return Some(tag.to_string());
                }
            }
        }
        // Windows: the first display language in Settings → Time & language.
        #[cfg(windows)]
        {
            if let Some(tag) = crate::win::system_lang() {
                return Some(tag);
            }
        }
        std::env::var("LANG").ok()
    }
}

/// Show a system notification (best effort; silently does nothing if unavailable).
pub fn notify(title: &str, body: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        let js = format!(
            "try{{if(window.Notification&&Notification.permission==='granted'){{new Notification({},{{body:{},silent:true}})}}}}catch(e){{}}",
            serde_json::to_string(title).unwrap_or_default(),
            serde_json::to_string(body).unwrap_or_default()
        );
        dioxus::prelude::document::eval(&js);
    }
    #[cfg(windows)]
    crate::win::notify(title, body);
    #[cfg(all(not(target_arch = "wasm32"), not(windows)))]
    {
        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!("display notification \"{}\" with title \"{}\"", esc(body), esc(title));
        let _ = std::process::Command::new("osascript").args(["-e", &script]).spawn();
    }
}

// ---- Round 15: plugged in or on battery (Settings → Effects → Quality "Auto") ----

/// Is the computer running on battery right now? `None` = can't tell (then effects count it
/// as plugged in). A Mac or PC without a battery reports "plugged in". The web page asks the
/// browser itself (effects.js), so this is the desktop apps' side.
#[cfg(not(target_arch = "wasm32"))]
pub fn on_battery() -> Option<bool> {
    #[cfg(target_os = "macos")]
    let b = mac_power::on_battery();
    #[cfg(windows)]
    let b = crate::win::on_battery();
    #[cfg(not(any(target_os = "macos", windows)))]
    let b = None;
    b
}

/// The power source the Mac draws from (IOKit's power sources API).
#[cfg(target_os = "macos")]
mod mac_power {
    use std::ffi::{c_char, c_void, CStr};

    type CFTypeRef = *const c_void;

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOPSCopyPowerSourcesInfo() -> CFTypeRef;
        /// "AC Power", "Battery Power" or "UPS Power"; owned by the snapshot.
        fn IOPSGetProvidingPowerSourceType(snapshot: CFTypeRef) -> CFTypeRef;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: CFTypeRef);
        fn CFStringGetCString(s: CFTypeRef, buf: *mut c_char, size: isize, encoding: u32) -> u8;
    }
    const UTF8: u32 = 0x0800_0100;

    pub fn on_battery() -> Option<bool> {
        // SAFETY: the snapshot is released once read; the type string belongs to it and is
        // copied out before that.
        unsafe {
            let snap = IOPSCopyPowerSourcesInfo();
            if snap.is_null() {
                return None;
            }
            let ty = IOPSGetProvidingPowerSourceType(snap);
            let mut buf = [0 as c_char; 64];
            let ok = !ty.is_null() && CFStringGetCString(ty, buf.as_mut_ptr(), buf.len() as isize, UTF8) != 0;
            let name = if ok { CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned() } else { String::new() };
            CFRelease(snap);
            ok.then(|| from_source(&name))
        }
    }

    /// On battery for the Mac's own battery and for a UPS (the mains is out).
    pub fn from_source(name: &str) -> bool {
        name == "Battery Power" || name == "UPS Power"
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn power_source() {
            assert!(super::from_source("Battery Power"));
            assert!(super::from_source("UPS Power"));
            assert!(!super::from_source("AC Power"));
            // The real call: a Mac answers (a desktop says "AC Power"); it never crashes.
            let _ = super::on_battery();
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    /// A file locked in Finder (or read-only) is copied as plain bytes: the copy can be put
    /// in place, replaced and removed. A locked leftover from an older version is cleared.
    #[test]
    fn locked_files_are_copied_unlocked() {
        let dir = std::env::temp_dir().join(format!("mono-locked-{}-{:x}", std::process::id(), super::random_u64()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("Clip.gif");
        std::fs::write(&src, b"GIF89a-locked").unwrap();
        let mut ro = std::fs::metadata(&src).unwrap().permissions();
        ro.set_readonly(true);
        std::fs::set_permissions(&src, ro).unwrap();
        #[cfg(target_os = "macos")]
        let lock = |p: &std::path::Path, flags: u32| {
            use std::os::unix::ffi::OsStrExt;
            extern "C" {
                fn chflags(path: *const std::ffi::c_char, flags: std::ffi::c_uint) -> std::ffi::c_int;
            }
            let c = std::ffi::CString::new(p.as_os_str().as_bytes()).unwrap();
            // SAFETY: a valid NUL-terminated path.
            assert_eq!(unsafe { chflags(c.as_ptr(), flags) }, 0);
        };
        // UF_IMMUTABLE: Finder's "Locked".
        #[cfg(target_os = "macos")]
        lock(&src, 2);
        let to = dir.join("bg-0.media");
        // What an older version left behind: a locked half-made copy.
        let tmp = to.with_extension("media.tmp");
        std::fs::write(&tmp, b"old").unwrap();
        #[cfg(target_os = "macos")]
        lock(&tmp, 2);
        assert_eq!(super::imp::copy_contents(&src, &to), Ok(()));
        assert_eq!(std::fs::read(&to).unwrap(), b"GIF89a-locked");
        assert!(!tmp.exists());
        assert!(!std::fs::metadata(&to).unwrap().permissions().readonly());
        // The next file replaces it, and it can be removed.
        let next = dir.join("Other.gif");
        std::fs::write(&next, b"GIF89a-next").unwrap();
        assert_eq!(super::imp::copy_contents(&next, &to), Ok(()));
        assert_eq!(std::fs::read(&to).unwrap(), b"GIF89a-next");
        std::fs::remove_file(&to).expect("removable");
        // Picked through a link: the file itself is copied (never the link), and the original
        // keeps its lock and its read-only mode.
        #[cfg(unix)]
        {
            let link = dir.join("Link.gif");
            std::os::unix::fs::symlink(&src, &link).unwrap();
            assert!(link.is_absolute());
            #[cfg(target_os = "macos")]
            assert_eq!(super::imp::clone_file(&link, &dir.join("clone.media")), None);
            assert_eq!(super::imp::copy_contents(&link, &to), Ok(()));
            assert!(std::fs::symlink_metadata(&to).unwrap().file_type().is_file(), "a real copy");
            assert_eq!(std::fs::read(&to).unwrap(), b"GIF89a-locked");
            let orig = std::fs::metadata(&src).unwrap();
            assert!(orig.permissions().readonly(), "the original is left as it was");
            #[cfg(target_os = "macos")]
            assert_eq!(std::os::macos::fs::MetadataExt::st_flags(&orig) & 2, 2, "still locked");
            std::fs::remove_file(&to).unwrap();
            std::fs::remove_file(&link).unwrap();
        }
        #[cfg(target_os = "macos")]
        lock(&src, 0);
        let mut rw = std::fs::metadata(&src).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        rw.set_readonly(false);
        std::fs::set_permissions(&src, rw).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A big background video is copied on a thread that counts what it copied (the window
    /// shows it); the app takes videos up to 1 GB — only disk space depends on their size.
    #[test]
    fn big_videos_are_copied_counting() {
        assert_eq!(super::MEDIA_MAX_BYTES, 1 << 30, "the limit the hint text names (desktop)");
        assert!(super::MEDIA_MAX_BYTES > super::IMAGE_MAX_BYTES);
        let dir = std::env::temp_dir().join(format!("mono-counted-{}-{:x}", std::process::id(), super::random_u64()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("Clip.mp4");
        let bytes: Vec<u8> = (0..(9u32 << 20) + 123).map(|i| (i % 251) as u8).collect();
        std::fs::write(&src, &bytes).unwrap();
        // A downloaded file's quarantine mark must not come along (macOS clones carry attributes).
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("xattr").args(["-w", "com.apple.quarantine", "0081;00000000;Test;"]).arg(&src).status();
        let to = dir.join("bg-1.media");
        let done = std::sync::atomic::AtomicU64::new(0);
        assert_eq!(super::imp::copy_contents_counted(&src, &to, Some(&done)), Ok(()));
        assert_eq!(done.load(std::sync::atomic::Ordering::Relaxed), bytes.len() as u64);
        assert_eq!(std::fs::read(&to).unwrap(), bytes);
        assert!(!to.with_extension("media.tmp").exists());
        #[cfg(target_os = "macos")]
        {
            // The temp folder is on APFS: the copy really is a clone (instant, no extra space).
            let c = dir.join("clone.media");
            assert_eq!(super::imp::clone_file(&src, &c), Some(bytes.len() as u64));
            assert_eq!(std::fs::read(&c).unwrap(), bytes);
            let out = std::process::Command::new("xattr").arg(&to).output().unwrap();
            // (macOS itself puts com.apple.provenance on every new file; that one stays.)
            assert!(!String::from_utf8_lossy(&out.stdout).contains("quarantine"), "no quarantine on the copy");
        }
        // A file that went away: nothing half-made is left.
        let gone = dir.join("gone.mp4");
        assert_eq!(super::imp::copy_contents_counted(&gone, &dir.join("bg-2.media"), Some(&done)), Err(super::MediaSaveError::Failed));
        assert!(!dir.join("bg-2.media").exists() && !dir.join("bg-2.media.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn base64_both_ways() {
        for n in 0..12usize {
            let bytes: Vec<u8> = (0..n).map(|i| (i * 37 + 250) as u8).collect();
            assert_eq!(super::base64_decode(&super::base64(&bytes)).as_deref(), Some(&bytes[..]), "{n} bytes");
        }
        assert_eq!(super::base64_decode("UklG\nRg==").as_deref(), Some(&b"RIFF"[..]), "line breaks are fine");
        assert_eq!(super::base64_decode("UklGRg").as_deref(), Some(&b"RIFF"[..]), "so is no padding");
        assert_eq!(super::base64_decode("Ukl*"), None);
        assert_eq!(super::base64_decode("U"), None);
    }

    #[test]
    fn an_unreadable_calendar_is_copied_aside_once() {
        let dir = std::env::temp_dir().join(format!("mono-unreadable-{}-{:x}", std::process::id(), super::random_u64()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("data.json");
        let copies = || std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("data.unreadable-")).count();
        // Nothing saved yet, or an empty file: a first run.
        assert_eq!(super::imp::keep_unreadable_at(&p), None);
        std::fs::write(&p, " \n").unwrap();
        assert_eq!(super::imp::keep_unreadable_at(&p), None);
        // A newer version's file (here: not even text) is kept, byte for byte, beside it.
        let raw = b"{\"events\":[{\"id\":1,\"title\":\"Dentist\"}],\"settings\":{\"x\":\xff}}".to_vec();
        std::fs::write(&p, &raw).unwrap();
        let u = super::imp::keep_unreadable_at(&p).expect("there is a saved calendar");
        assert!(u.kept);
        let copy = u.copy.expect("its copy");
        assert!(copy.file_name().unwrap().to_string_lossy().ends_with(".json"));
        assert_eq!(std::fs::read(&copy).unwrap(), raw);
        assert_eq!(std::fs::read(&p).unwrap(), raw, "the file itself is left alone");
        // Opened again: the same copy, not a second one.
        assert_eq!(super::imp::keep_unreadable_at(&p).and_then(|u| u.copy), Some(copy));
        assert_eq!(copies(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn downloads_get_a_dated_name_that_is_free() {
        let day = chrono::NaiveDate::from_ymd_opt(2026, 11, 17).unwrap();
        let none = |_: &str| false;
        assert_eq!(super::imp::free_name("mono-backup.json", day, none), "mono-backup-2026-11-17.json");
        assert_eq!(super::imp::free_name("mono.ics", day, none), "mono-2026-11-17.ics");
        assert_eq!(super::imp::free_name("Work.ics", day, none), "Work-2026-11-17.ics");
        assert_eq!(super::imp::free_name("notes", day, none), "notes-2026-11-17");
        let taken = ["mono-backup-2026-11-17.json", "mono-backup-2026-11-17-2.json"];
        assert_eq!(super::imp::free_name("mono-backup.json", day, |n| taken.contains(&n)), "mono-backup-2026-11-17-3.json");
    }
}
