//! Round 16 — what an update does to files, as plain functions over folders (any system, so
//! the Windows half is tested on a Mac too): compare an install with a manifest, write the
//! changed files into a staged copy, check that copy file by file, swap it in and put
//! everything back when a step fails; and the data backups made before a new version first
//! runs.

use std::collections::HashSet;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use super::format::{self, FileEntry};

/// An io error with what it was doing.
fn ctx(what: &str, p: &Path, e: io::Error) -> String {
    format!("{what} {}: {e}", p.display())
}

/// `root` joined with a manifest path (already checked by `format::valid_path`), part by part.
pub fn join(root: &Path, rel: &str) -> PathBuf {
    let mut p = root.to_path_buf();
    for part in rel.split('/') {
        p.push(part);
    }
    p
}

/// SHA-256 and size of a file, read in pieces.
pub fn hash_file(p: &Path) -> io::Result<(u64, String)> {
    use sha2::Digest;
    let mut f = std::fs::File::open(p)?;
    let mut h = sha2::Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut n = 0u64;
    loop {
        let k = match f.read(&mut buf) {
            Ok(0) => break,
            Ok(k) => k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        h.update(&buf[..k]);
        n += k as u64;
    }
    Ok((n, format::hex(&h.finalize())))
}

/// Is the file at `p` (a plain file, not a link) exactly `f`? Sizes first: a file of another
/// size is never read.
pub fn matches(p: &Path, f: &FileEntry) -> bool {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.file_type().is_file() && m.len() == f.size => hash_file(p).is_ok_and(|(n, h)| n == f.size && h == f.sha256),
        _ => false,
    }
}

/// Every plain file and link under `root`, as manifest paths ("Contents/MacOS/Mono"), sorted.
/// Folders aren't listed; links are, and never followed.
pub fn list_tree(root: &Path) -> io::Result<Vec<String>> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, rel)) = stack.pop() {
        for e in std::fs::read_dir(&dir)? {
            let e = e?;
            let name = e.file_name().to_string_lossy().into_owned();
            let r = if rel.is_empty() { name } else { format!("{rel}/{name}") };
            if e.file_type()?.is_dir() {
                stack.push((e.path(), r));
            } else {
                out.push(r);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// What an update must download and remove, against the install as it is now.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Plan {
    /// Files that are missing or different (by path).
    pub fetch: Vec<FileEntry>,
    /// Files there that the release doesn't have (only when asked to look).
    pub remove: Vec<String>,
    /// Bytes to download: the compressed sizes of `fetch`, each content once.
    pub download: u64,
    /// The compressed sizes of the whole release (what a full download would be).
    pub full: u64,
}

/// Compare the install at `root` with a release. `extras`: also list the files the release
/// doesn't have (a Mac bundle must match the release exactly; on Windows other files in the
/// folder are left alone). `skip`: files that aren't Mono's to judge (the bundle's custom
/// icon).
pub fn plan(root: &Path, files: &[FileEntry], extras: bool, skip: &dyn Fn(&str) -> bool) -> io::Result<Plan> {
    let mut p = Plan::default();
    let mut blobs = HashSet::new();
    let mut all = HashSet::new();
    for f in files {
        if all.insert(f.sha256.as_str()) {
            p.full += f.gz;
        }
        if !matches(&join(root, &f.path), f) {
            if blobs.insert(f.sha256.as_str()) {
                p.download += f.gz;
            }
            p.fetch.push(f.clone());
        }
    }
    if extras {
        let listed: HashSet<&str> = files.iter().map(|f| f.path.as_str()).collect();
        p.remove = list_tree(root)?.into_iter().filter(|r| !listed.contains(r.as_str()) && !skip(r)).collect();
    }
    Ok(p)
}

/// The path for `rel` under `root`, with its folders made: each part on the way must be a
/// real folder inside `root` (a link there could point anywhere). Whatever is in the way at
/// the file's own place (a link, a folder) is removed — `root` is a copy of Mono's own.
pub fn place(root: &Path, rel: &str) -> Result<PathBuf, String> {
    if !format::valid_path(rel) {
        return Err(format!("bad path {rel:?}"));
    }
    let parts: Vec<&str> = rel.split('/').collect();
    std::fs::create_dir_all(root).map_err(|e| ctx("create", root, e))?;
    let mut dir = root.to_path_buf();
    for part in &parts[..parts.len() - 1] {
        dir.push(part);
        match std::fs::symlink_metadata(&dir) {
            Ok(m) if m.file_type().is_dir() => {}
            Ok(_) => {
                std::fs::remove_file(&dir).map_err(|e| ctx("remove", &dir, e))?;
                std::fs::create_dir(&dir).map_err(|e| ctx("create", &dir, e))?;
            }
            Err(_) => std::fs::create_dir(&dir).map_err(|e| ctx("create", &dir, e))?,
        }
    }
    let file = dir.join(parts[parts.len() - 1]);
    match std::fs::symlink_metadata(&file) {
        Ok(m) if m.file_type().is_dir() => std::fs::remove_dir_all(&file).map_err(|e| ctx("remove", &file, e))?,
        Ok(m) if m.file_type().is_symlink() => std::fs::remove_file(&file).map_err(|e| ctx("remove", &file, e))?,
        _ => {}
    }
    Ok(file)
}

/// Write a downloaded file into the copy at `root` (whole or not at all), executable if the
/// release says so.
pub fn write_file(root: &Path, f: &FileEntry, bytes: &[u8]) -> Result<(), String> {
    let to = place(root, &f.path)?;
    let tmp = to.with_file_name(format!(".{}.mono-part", to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
    let res = std::fs::write(&tmp, bytes).and_then(|_| {
        set_mode(&tmp, f.exec)?;
        std::fs::rename(&tmp, &to)
    });
    res.map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        ctx("write", &to, e)
    })
}

/// rwxr-xr-x for programs, rw-r--r-- for the rest (Unix; Windows has no such bits).
pub fn set_mode(p: &Path, exec: bool) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(if exec { 0o755 } else { 0o644 }))
    }
    #[cfg(not(unix))]
    {
        let _ = (p, exec);
        Ok(())
    }
}

/// Remove what the release doesn't have from the copy at `root`, then the folders left empty.
pub fn prune(root: &Path, files: &[FileEntry], skip: &dyn Fn(&str) -> bool) -> Result<(), String> {
    let listed: HashSet<&str> = files.iter().map(|f| f.path.as_str()).collect();
    for rel in list_tree(root).map_err(|e| ctx("list", root, e))? {
        if !listed.contains(rel.as_str()) && !skip(&rel) {
            let p = join(root, &rel);
            std::fs::remove_file(&p).map_err(|e| ctx("remove", &p, e))?;
        }
    }
    remove_empty_dirs(root, true);
    Ok(())
}

/// Make the copy at `root` (a clone of the running bundle) ready for the release: first
/// remove whatever the release doesn't list under exactly that name, then plan what is still
/// missing or different. In that order because of names that change only in case
/// ("notice.md" → "NOTICE.md"): on the usual Mac disk, which ignores case, the old file opens
/// under the new name, so a plan made first would fetch nothing, and pruning afterwards would
/// remove the only copy — a staged bundle missing a file at every check. Removed first, the
/// file is downloaded again under its exact new name (and a folder renamed by case is made
/// anew the same way).
pub fn prepare_copy(root: &Path, files: &[FileEntry]) -> Result<Plan, String> {
    prune(root, files, &|_| false)?;
    plan(root, files, false, &|_| false).map_err(|e| ctx("read", root, e))
}

fn remove_empty_dirs(dir: &Path, top: bool) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else { return false };
    let mut empty = true;
    for e in rd.flatten() {
        let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
        if !(is_dir && remove_empty_dirs(&e.path(), false)) {
            empty = false;
        }
    }
    empty && !top && std::fs::remove_dir(dir).is_ok()
}

/// Is the tree at `root` exactly the release — every file there, the same bytes, programs
/// executable, no links, nothing else (but what `skip` allows)?
pub fn verify_tree(root: &Path, files: &[FileEntry], skip: &dyn Fn(&str) -> bool) -> Result<(), String> {
    let on_disk = list_tree(root).map_err(|e| ctx("list", root, e))?;
    let listed: HashSet<&str> = files.iter().map(|f| f.path.as_str()).collect();
    if let Some(extra) = on_disk.iter().find(|r| !listed.contains(r.as_str()) && !skip(r)) {
        return Err(format!("{extra} is not part of the release"));
    }
    verify_files(root, files)
}

/// Is every file of `files` under `root`, a plain file with the release's bytes (and, on a
/// Mac, executable where it must be)?
pub fn verify_files(root: &Path, files: &[FileEntry]) -> Result<(), String> {
    for f in files {
        let p = join(root, &f.path);
        if !matches(&p, f) {
            return Err(format!("{} differs from the release", f.path));
        }
        #[cfg(unix)]
        if f.exec {
            use std::os::unix::fs::PermissionsExt;
            if std::fs::metadata(&p).map(|m| m.permissions().mode() & 0o111 == 0).unwrap_or(true) {
                return Err(format!("{} is not executable", f.path));
            }
        }
    }
    Ok(())
}

// ---------- swapping it in ----------

/// macOS: put the staged bundle in the running one's place (it keeps running all the same).
///
/// Where the disk can (APFS), `exchange` swaps the two names in one step (renamex_np with
/// RENAME_SWAP): Mono.app is there at every moment, even if the Mac loses power right then.
/// The old bundle, now under the staged name, then moves aside to `old`; should that rename
/// fail, it stays under the staged name, which the new version's tidying up removes too.
///
/// Where it can't (`exchange` answers `Unsupported`: HFS+), two renames: the running bundle
/// moves aside to `old`, then the staged one takes its name; if the second fails, the first
/// is undone, so Mono.app is back. `rename` is `std::fs::rename` (tests pass failing ones).
pub fn swap_bundles(
    running: &Path,
    staged: &Path,
    old: &Path,
    exchange: &mut dyn FnMut(&Path, &Path) -> io::Result<()>,
    rename: &mut dyn FnMut(&Path, &Path) -> io::Result<()>,
) -> Result<(), String> {
    if old.exists() {
        std::fs::remove_dir_all(old).map_err(|e| ctx("remove", old, e))?;
    }
    match exchange(staged, running) {
        Ok(()) => {
            let _ = rename(staged, old);
            return Ok(());
        }
        Err(e) if e.kind() == io::ErrorKind::Unsupported => {}
        Err(e) => return Err(ctx("swap in", staged, e)),
    }
    rename(running, old).map_err(|e| ctx("move aside", running, e))?;
    if let Err(e) = rename(staged, running) {
        return match rename(old, running) {
            Ok(()) => Err(ctx("move in", staged, e)),
            Err(e2) => Err(format!("{}; putting it back failed too: {e2}", ctx("move in", staged, e))),
        };
    }
    Ok(())
}

/// One file that `apply_in_place` replaced: where it is, and where the one before went.
#[derive(Clone, Debug, PartialEq)]
pub struct Replaced {
    pub path: PathBuf,
    /// The earlier file, renamed to "<name>.old" (None: there was none).
    pub old: Option<PathBuf>,
}

/// Windows: put the staged files (`staged/<path>`) into the install folder one by one. Each
/// file there is renamed to "<name>.old" first — Windows allows that even for the running
/// Mono.exe, not deleting or overwriting it — then the new one moves in (copied and checked
/// when the staging folder is on another drive). When any step fails, every step before is
/// undone, newest first. Returns the files replaced (their ".old" copies are removed later,
/// once the old Mono has quit).
pub fn apply_in_place(install: &Path, staged: &Path, files: &[FileEntry], rename: &mut dyn FnMut(&Path, &Path) -> io::Result<()>) -> Result<Vec<Replaced>, String> {
    let mut done: Vec<Replaced> = Vec::new();
    for f in files {
        if let Err(e) = apply_one(install, staged, f, rename, &mut done) {
            undo(&done, rename);
            return Err(e);
        }
    }
    Ok(done)
}

/// Is something other than a plain file or a folder where the install needs one — a folder
/// where a file goes, a file or a link where a folder goes, a link where a file goes? In
/// Mono's own staged copies `place` simply clears such things away; the install folder is
/// the user's disk, so there the update stops (and is undone) instead of deleting them.
fn in_the_way(install: &Path, rel: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = rel.split('/').collect();
    let mut p = install.to_path_buf();
    for (i, part) in parts.iter().enumerate() {
        p.push(part);
        let last = i + 1 == parts.len();
        match std::fs::symlink_metadata(&p) {
            Err(_) => return None,
            Ok(m) if m.file_type().is_symlink() => return Some(p),
            Ok(m) if last && !m.file_type().is_file() => return Some(p),
            Ok(m) if !last && !m.file_type().is_dir() => return Some(p),
            Ok(_) => {}
        }
    }
    None
}

fn apply_one(install: &Path, staged: &Path, f: &FileEntry, rename: &mut dyn FnMut(&Path, &Path) -> io::Result<()>, done: &mut Vec<Replaced>) -> Result<(), String> {
    let from = join(staged, &f.path);
    if let Some(p) = in_the_way(install, &f.path) {
        return Err(format!("{} is in the way of {}", p.display(), f.path));
    }
    let to = place(install, &f.path)?;
    let old = if to.exists() {
        let old = to.with_file_name(format!("{}.old", to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
        if old.exists() {
            std::fs::remove_file(&old).map_err(|e| ctx("remove", &old, e))?;
        }
        rename(&to, &old).map_err(|e| ctx("move aside", &to, e))?;
        Some(old)
    } else {
        None
    };
    done.push(Replaced { path: to.clone(), old });
    if rename(&from, &to).is_ok() {
        return Ok(());
    }
    // Another drive (the data folder elsewhere): copy, check, then put it in place.
    let tmp = to.with_file_name(format!("{}.new", to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
    let res = std::fs::copy(&from, &tmp).map_err(|e| ctx("copy", &from, e)).and_then(|_| {
        if !matches(&tmp, f) {
            return Err(format!("{} changed while copying", f.path));
        }
        rename(&tmp, &to).map_err(|e| ctx("move in", &tmp, e))
    });
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// Put back what `apply_in_place` did so far, newest first (best effort: each step is tried).
fn undo(done: &[Replaced], rename: &mut dyn FnMut(&Path, &Path) -> io::Result<()>) {
    for r in done.iter().rev() {
        if let Some(old) = &r.old {
            if old.exists() {
                let _ = std::fs::remove_file(&r.path);
                if rename(old, &r.path).is_err() {
                    let _ = std::fs::rename(old, &r.path);
                }
            }
        } else {
            let _ = std::fs::remove_file(&r.path);
        }
    }
}

/// Copy a folder tree (no links followed, none made), for when the disk can't clone.
pub fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir(to).map_err(|e| ctx("create", to, e))?;
    for entry in std::fs::read_dir(from).map_err(|e| ctx("list", from, e))? {
        let entry = entry.map_err(|e| ctx("list", from, e))?;
        let src = entry.path();
        let t = entry.file_type().map_err(|e| ctx("read", &src, e))?;
        let dest = to.join(entry.file_name());
        if t.is_dir() {
            copy_tree(&src, &dest)?;
        } else if t.is_file() {
            std::fs::copy(&src, &dest).map_err(|e| ctx("copy", &src, e))?;
        }
        // Links are left out: the release has none, and the check afterwards wants none.
    }
    Ok(())
}

// ---------- data backups ----------

/// The file in the data folder that holds the version that last ran there.
pub const LAST_VERSION_FILE: &str = "last-version.txt";
/// Where the backups go, inside the data folder.
pub const BACKUPS_DIR: &str = "backups";
/// How many backups are kept.
pub const KEEP_BACKUPS: usize = 3;

/// The files of the data folder a backup holds: the calendar (events, tasks, calendars,
/// templates, settings), the background photos beside it and sync's own state. Not the
/// videos and sounds of your own (big, and an update never touches them), nor what is
/// easily lost (the running focus session, update bookkeeping).
pub fn backed_up(name: &str) -> bool {
    name == "data.json" || name.ends_with(".dataurl") || (name.starts_with("sync-") && name.ends_with(".txt"))
}

/// When `version` runs for the first time in `data` (another version ran there before, or
/// one from before updates existed): copy the calendar's files into
/// `backups/before-<version>-<date>/` and keep only the newest backups. Nothing on a first
/// run (no calendar yet). Then remember `version`. Returns the new backup's folder.
pub fn backup_if_new_version(data: &Path, version: &str, today: chrono::NaiveDate) -> Result<Option<PathBuf>, String> {
    let marker = data.join(LAST_VERSION_FILE);
    let last = std::fs::read_to_string(&marker).ok().map(|s| s.trim().to_string());
    if last.as_deref() == Some(version) {
        return Ok(None);
    }
    let made = if data.join("data.json").is_file() { Some(make_backup(data, version, today)?) } else { None };
    let tmp = data.join(format!("{LAST_VERSION_FILE}.tmp"));
    std::fs::write(&tmp, version).and_then(|_| std::fs::rename(&tmp, &marker)).map_err(|e| ctx("write", &marker, e))?;
    rotate_backups(&data.join(BACKUPS_DIR), KEEP_BACKUPS);
    Ok(made)
}

fn make_backup(data: &Path, version: &str, today: chrono::NaiveDate) -> Result<PathBuf, String> {
    let root = data.join(BACKUPS_DIR);
    std::fs::create_dir_all(&root).map_err(|e| ctx("create", &root, e))?;
    let safe: String = version.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
    let base = format!("before-{safe}-{}", today.format("%Y-%m-%d"));
    let name = (1..1000).map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") }).find(|n| !root.join(n).exists()).unwrap_or(base);
    let dir = root.join(&name);
    // Made under a temporary name and renamed when complete: a half-made backup never counts.
    let tmp = root.join(format!(".{name}.tmp"));
    let _ = std::fs::remove_dir_all(&tmp);
    let res = (|| {
        std::fs::create_dir(&tmp).map_err(|e| ctx("create", &tmp, e))?;
        for e in std::fs::read_dir(data).map_err(|e| ctx("list", data, e))?.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if backed_up(&n) && e.file_type().is_ok_and(|t| t.is_file()) {
                std::fs::copy(e.path(), tmp.join(&n)).map_err(|er| ctx("copy", &e.path(), er))?;
            }
        }
        std::fs::rename(&tmp, &dir).map_err(|e| ctx("rename", &tmp, e))
    })();
    if res.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    res.map(|_| dir)
}

/// Keep the `keep` newest "before-…" backups in `dir`: newest by the date in the name, then
/// by when the folder was made.
pub fn rotate_backups(dir: &Path, keep: usize) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut all: Vec<(String, std::time::SystemTime, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            if !n.starts_with("before-") || !e.file_type().ok()?.is_dir() {
                return None;
            }
            let t = e.metadata().ok()?.modified().ok()?;
            Some((backup_date(&n), t, e.path()))
        })
        .collect();
    all.sort_by(|a, b| (&b.0, b.1).cmp(&(&a.0, a.1)));
    for (_, _, p) in all.into_iter().skip(keep) {
        let _ = std::fs::remove_dir_all(p);
    }
}

/// "before-0.2.0-2026-11-18" (or "…-18-2") → "2026-11-18". Any folder name works, also one
/// the user made ("before-über"): only whole characters are cut out of it.
fn backup_date(name: &str) -> String {
    (0..name.len().saturating_sub(9))
        .rev()
        .filter_map(|i| name.get(i..i + 10))
        .find(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok())
        .unwrap_or("")
        .to_string()
}

/// Windows: is `dir` a folder Mono was installed or unpacked into, not just a place where
/// someone put Mono.exe (the Desktop, Downloads, `cargo run`'s target folder)? An update
/// writes the release's files there and deletes the ones they replace, so only a folder
/// with what the installer and the zip put beside Mono.exe counts: NOTICE.txt, LICENSE.txt
/// and the `ambient` folder of the focus sounds.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn looks_like_mono_install(dir: &Path, exe_name: &str) -> bool {
    let is_file = |n: &str| std::fs::symlink_metadata(dir.join(n)).is_ok_and(|m| m.file_type().is_file());
    exe_name.eq_ignore_ascii_case("Mono.exe") && is_file("NOTICE.txt") && is_file("LICENSE.txt") && std::fs::symlink_metadata(dir.join("ambient")).is_ok_and(|m| m.file_type().is_dir())
}

/// A small JSON file of the updater's own (`update-state.json` in the data folder).
pub fn read_json<T: serde::de::DeserializeOwned + Default>(p: &Path) -> T {
    std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn write_json<T: serde::Serialize>(p: &Path, v: &T) {
    if let Ok(s) = serde_json::to_string_pretty(v) {
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, s).and_then(|_| std::fs::rename(&tmp, p)).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mono-upd-{name}-{}-{:x}", std::process::id(), crate::platform::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(root: &Path, rel: &str, bytes: &[u8]) {
        let p = join(root, rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }

    fn entry(rel: &str, bytes: &[u8], exec: bool) -> FileEntry {
        FileEntry { path: rel.into(), sha256: format::sha256_hex(bytes), size: bytes.len() as u64, gz: format::gzip(bytes).len() as u64, exec }
    }

    /// A small "bundle": a program, a big unchanged sound, a notice that changes.
    fn release(notice: &[u8]) -> Vec<FileEntry> {
        vec![
            entry("Contents/MacOS/Mono", b"program v2", true),
            entry("Contents/Resources/ambient/rain.m4a", &[7u8; 50_000], false),
            entry("Contents/Resources/NOTICE.md", notice, false),
        ]
    }

    fn install_v1(root: &Path) {
        put(root, "Contents/MacOS/Mono", b"program v1");
        put(root, "Contents/Resources/ambient/rain.m4a", &[7u8; 50_000]);
        put(root, "Contents/Resources/NOTICE.md", b"notice 1");
        put(root, "Contents/Resources/gone.txt", b"dropped in v2");
        put(root, "Icon\r", b"");
    }

    #[test]
    fn only_changed_files_are_fetched() {
        let root = tmp("plan");
        install_v1(&root);
        let files = release(b"notice 2");
        let icon = |r: &str| r == "Icon\r";
        let p = plan(&root, &files, true, &icon).unwrap();
        let fetched: Vec<&str> = p.fetch.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(fetched, ["Contents/MacOS/Mono", "Contents/Resources/NOTICE.md"]);
        assert_eq!(p.remove, ["Contents/Resources/gone.txt"]);
        assert_eq!(p.download, files[0].gz + files[2].gz);
        assert!(p.download < p.full, "the sound isn't downloaded again");
        // A link where a file should be counts as missing (and is never followed).
        #[cfg(unix)]
        {
            std::fs::remove_file(join(&root, "Contents/Resources/ambient/rain.m4a")).unwrap();
            std::os::unix::fs::symlink("/etc/hosts", join(&root, "Contents/Resources/ambient/rain.m4a")).unwrap();
            let p = plan(&root, &files, true, &icon).unwrap();
            assert!(p.fetch.iter().any(|f| f.path.ends_with("rain.m4a")));
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_staged_copy_becomes_the_release_exactly() {
        let root = tmp("stage");
        let running = root.join("Mono.app");
        install_v1(&running);
        let staged = root.join(".Mono-update-0.2.0");
        copy_tree(&running, &staged).unwrap();
        let _ = std::fs::remove_file(staged.join("Icon\r"));
        let files = release(b"notice 2");
        let none = |_: &str| false;
        let p = plan(&staged, &files, true, &none).unwrap();
        assert!(verify_tree(&staged, &files, &none).is_err(), "not yet");
        for f in &p.fetch {
            let bytes: &[u8] = if f.path.ends_with("Mono") { b"program v2" } else { b"notice 2" };
            write_file(&staged, f, bytes).unwrap();
        }
        prune(&staged, &files, &none).unwrap();
        verify_files(&staged, &files).unwrap();
        assert_eq!(verify_tree(&staged, &files, &none), Ok(()));
        assert!(!join(&staged, "Contents/Resources/gone.txt").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(join(&staged, "Contents/MacOS/Mono")).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o755);
            // An extra link fails the check.
            std::os::unix::fs::symlink("/tmp", join(&staged, "Contents/link")).unwrap();
            assert!(verify_tree(&staged, &files, &none).is_err());
            std::fs::remove_file(join(&staged, "Contents/link")).unwrap();
            // A link on the way to a file is replaced by a real folder, never written through.
            let outside = tmp("outside");
            std::fs::remove_dir_all(join(&staged, "Contents/Resources/ambient")).unwrap();
            std::os::unix::fs::symlink(&outside, join(&staged, "Contents/Resources/ambient")).unwrap();
            write_file(&staged, &files[1], &[7u8; 50_000]).unwrap();
            assert!(std::fs::read_dir(&outside).unwrap().next().is_none(), "nothing written outside");
            assert_eq!(verify_tree(&staged, &files, &none), Ok(()));
            let _ = std::fs::remove_dir_all(&outside);
        }
        // A changed byte anywhere fails the check.
        std::fs::write(join(&staged, "Contents/Resources/NOTICE.md"), b"notice X").unwrap();
        assert!(verify_tree(&staged, &files, &none).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn bundle_swap_and_rollback() {
        let root = tmp("swap");
        let (running, staged, old) = (root.join("Mono.app"), root.join(".Mono-update-0.2.0"), root.join(".Mono-old-0.1.0.app"));
        put(&running, "v", b"1");
        put(&staged, "v", b"2");
        // The second rename fails: Mono.app is back as it was, the staged copy untouched.
        let mut n = 0;
        let mut failing = |a: &Path, b: &Path| {
            n += 1;
            if n == 2 {
                Err(io::Error::other("disk said no"))
            } else {
                std::fs::rename(a, b)
            }
        };
        // (A disk that can't swap in one step: HFS+.)
        let mut no_swap = |_: &Path, _: &Path| Err(io::Error::from(io::ErrorKind::Unsupported));
        assert!(swap_bundles(&running, &staged, &old, &mut no_swap, &mut failing).is_err());
        assert_eq!(std::fs::read(running.join("v")).unwrap(), b"1");
        assert_eq!(std::fs::read(staged.join("v")).unwrap(), b"2");
        assert!(!old.exists());
        // For real: the new one has the name, the old one is aside.
        swap_bundles(&running, &staged, &old, &mut no_swap, &mut |a, b| std::fs::rename(a, b)).unwrap();
        assert_eq!(std::fs::read(running.join("v")).unwrap(), b"2");
        assert_eq!(std::fs::read(old.join("v")).unwrap(), b"1");
        assert!(!staged.exists());
        // In one step (APFS): the same result. Here the swap is three renames standing in for
        // renamex_np (service.rs tests the real one).
        std::fs::remove_dir_all(&old).unwrap();
        put(&staged, "v", b"3");
        let mut swap = |a: &Path, b: &Path| {
            let t = a.with_extension("swap-tmp");
            std::fs::rename(a, &t)?;
            std::fs::rename(b, a)?;
            std::fs::rename(&t, b)
        };
        swap_bundles(&running, &staged, &old, &mut swap, &mut |a, b| std::fs::rename(a, b)).unwrap();
        assert_eq!(std::fs::read(running.join("v")).unwrap(), b"3");
        assert_eq!(std::fs::read(old.join("v")).unwrap(), b"2");
        assert!(!staged.exists());
        // A swap that fails for another reason (permissions): an error, nothing moved.
        put(&staged, "v", b"4");
        let mut denied = |_: &Path, _: &Path| Err(io::Error::from(io::ErrorKind::PermissionDenied));
        assert!(swap_bundles(&running, &staged, &old, &mut denied, &mut |a, b| std::fs::rename(a, b)).is_err());
        assert_eq!(std::fs::read(running.join("v")).unwrap(), b"3");
        assert_eq!(std::fs::read(staged.join("v")).unwrap(), b"4");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A release that renames a file only by case. On the usual Mac disk (case-insensitive)
    /// the clone's "notice.md" would open as "NOTICE.md"; whatever the disk, the staged copy
    /// must end up with exactly the release's names.
    #[test]
    fn a_name_changed_only_in_case_is_staged_exactly() {
        for changed in [false, true] {
            let root = tmp("case");
            let staged = root.join(".Mono-update-0.2.0");
            put(&staged, "Contents/MacOS/Mono", b"program v2");
            put(&staged, "Contents/resources/ambient/rain.m4a", &[7u8; 50_000]);
            put(&staged, "Contents/resources/notice.md", b"notice 1");
            let files = vec![
                entry("Contents/MacOS/Mono", b"program v2", true),
                entry("Contents/Resources/ambient/rain.m4a", &[7u8; 50_000], false),
                entry("Contents/Resources/NOTICE.md", if changed { b"notice 2" } else { b"notice 1" }, false),
            ];
            let p = prepare_copy(&staged, &files).unwrap();
            let mut fetched: Vec<&str> = p.fetch.iter().map(|f| f.path.as_str()).collect();
            fetched.sort();
            assert_eq!(fetched, ["Contents/Resources/NOTICE.md", "Contents/Resources/ambient/rain.m4a"], "changed: {changed}");
            for f in &p.fetch {
                let bytes: Vec<u8> = if f.path.ends_with("rain.m4a") { vec![7u8; 50_000] } else if changed { b"notice 2".to_vec() } else { b"notice 1".to_vec() };
                write_file(&staged, f, &bytes).unwrap();
            }
            for f in &files {
                set_mode(&join(&staged, &f.path), f.exec).unwrap();
            }
            prune(&staged, &files, &|_| false).unwrap();
            assert_eq!(verify_tree(&staged, &files, &|_| false), Ok(()), "changed: {changed}");
            assert_eq!(list_tree(&staged).unwrap(), ["Contents/MacOS/Mono", "Contents/Resources/NOTICE.md", "Contents/Resources/ambient/rain.m4a"]);
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    #[test]
    fn windows_style_apply_rolls_back_half_way() {
        let root = tmp("apply");
        let (install, staged) = (root.join("Mono"), root.join("updates/0.2.0"));
        put(&install, "Mono.exe", b"exe v1");
        put(&install, "ambient/rain.m4a", b"rain");
        put(&install, "NOTICE.txt", b"notice 1");
        let files = vec![entry("Mono.exe", b"exe v2", false), entry("NOTICE.txt", b"notice 2", false), entry("new/extra.txt", b"new", false)];
        for (f, b) in files.iter().zip([&b"exe v2"[..], b"notice 2", b"new"]) {
            write_file(&staged, f, b).unwrap();
        }
        // The third file's move fails (after two files were already in): all is put back.
        let mut moves = 0;
        let mut failing = |a: &Path, b: &Path| {
            if !a.to_string_lossy().contains("updates") {
                return std::fs::rename(a, b);
            }
            moves += 1;
            if moves == 3 {
                Err(io::Error::other("in use"))
            } else {
                std::fs::rename(a, b)
            }
        };
        // (The copy fallback would succeed; make it fail too by hiding the staged file.)
        let hidden = join(&staged, "new/extra.txt");
        std::fs::rename(&hidden, root.join("aside")).unwrap();
        assert!(apply_in_place(&install, &staged, &files, &mut failing).is_err());
        assert_eq!(std::fs::read(install.join("Mono.exe")).unwrap(), b"exe v1");
        assert_eq!(std::fs::read(install.join("NOTICE.txt")).unwrap(), b"notice 1");
        assert!(!install.join("Mono.exe.old").exists() && !install.join("NOTICE.txt.old").exists());
        assert!(!install.join("new/extra.txt").exists());
        // The files that had moved in are gone with the undo: the next check downloads them
        // again, as here.
        for (f, b) in files.iter().zip([&b"exe v2"[..], b"notice 2", b"new"]) {
            write_file(&staged, f, b).unwrap();
        }
        let done = apply_in_place(&install, &staged, &files, &mut |a, b| std::fs::rename(a, b)).unwrap();
        assert_eq!(done.len(), 3);
        assert_eq!(std::fs::read(install.join("Mono.exe")).unwrap(), b"exe v2");
        assert_eq!(std::fs::read(install.join("Mono.exe.old")).unwrap(), b"exe v1");
        assert_eq!(std::fs::read(install.join("new/extra.txt")).unwrap(), b"new");
        assert_eq!(std::fs::read(install.join("ambient/rain.m4a")).unwrap(), b"rain", "unlisted files stay");
        assert_eq!(verify_files(&install, &files), Ok(()));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Windows: the install folder is the user's disk. Something unexpected where a release
    /// file goes (a folder of that name, a link) stops the update and is left as it was.
    #[test]
    fn windows_style_apply_never_clears_the_users_things_away() {
        let root = tmp("way");
        let (install, staged) = (root.join("Mono"), root.join("updates/0.2.0"));
        put(&install, "Mono.exe", b"exe v1");
        put(&install, "NOTICE.txt/mine.txt", b"a folder of the user's");
        let files = vec![entry("Mono.exe", b"exe v2", false), entry("NOTICE.txt", b"notice 2", false)];
        for (f, b) in files.iter().zip([&b"exe v2"[..], b"notice 2"]) {
            write_file(&staged, f, b).unwrap();
        }
        let err = apply_in_place(&install, &staged, &files, &mut |a, b| std::fs::rename(a, b)).unwrap_err();
        assert!(err.contains("in the way"), "{err}");
        assert_eq!(std::fs::read(install.join("Mono.exe")).unwrap(), b"exe v1", "undone");
        assert_eq!(std::fs::read(install.join("NOTICE.txt/mine.txt")).unwrap(), b"a folder of the user's");
        // A file where a folder goes.
        std::fs::remove_dir_all(install.join("NOTICE.txt")).unwrap();
        put(&install, "ambient", b"a file named ambient");
        let deep = vec![entry("ambient/rain.m4a", b"rain", false)];
        write_file(&staged, &deep[0], b"rain").unwrap();
        assert!(apply_in_place(&install, &staged, &deep, &mut |a, b| std::fs::rename(a, b)).is_err());
        assert_eq!(std::fs::read(install.join("ambient")).unwrap(), b"a file named ambient");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn only_a_real_install_folder_counts_on_windows() {
        let dir = tmp("wininst");
        put(&dir, "Mono.exe", b"exe");
        assert!(!looks_like_mono_install(&dir, "Mono.exe"), "Mono.exe alone (the Desktop, Downloads)");
        put(&dir, "NOTICE.txt", b"n");
        put(&dir, "LICENSE.txt", b"l");
        assert!(!looks_like_mono_install(&dir, "Mono.exe"), "no focus sounds");
        put(&dir, "ambient/rain.m4a", b"r");
        assert!(looks_like_mono_install(&dir, "Mono.exe"));
        assert!(looks_like_mono_install(&dir, "mono.EXE"), "Windows ignores case");
        assert!(!looks_like_mono_install(&dir, "Calendar.exe"), "renamed: the update would replace another file");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_staging_folder_on_another_drive_is_copied_and_checked() {
        let root = tmp("xdev");
        let (install, staged) = (root.join("Mono"), root.join("stage"));
        put(&install, "Mono.exe", b"exe v1");
        let files = vec![entry("Mono.exe", b"exe v2", false)];
        write_file(&staged, &files[0], b"exe v2").unwrap();
        // Renames out of the staging folder fail as across drives; inside the install they work.
        let mut cross = |a: &Path, b: &Path| if a.starts_with(&staged) { Err(io::Error::other("not same device")) } else { std::fs::rename(a, b) };
        apply_in_place(&install, &staged, &files, &mut cross).unwrap();
        assert_eq!(std::fs::read(install.join("Mono.exe")).unwrap(), b"exe v2");
        assert!(!install.join("Mono.exe.new").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn backups_before_a_new_version() {
        let data = tmp("backup");
        let day = |d: u32| chrono::NaiveDate::from_ymd_opt(2026, 11, d).unwrap();
        // A first run: nothing to keep yet, but the version is remembered.
        assert_eq!(backup_if_new_version(&data, "0.1.0", day(1)), Ok(None));
        std::fs::write(data.join("data.json"), br#"{"events":[1]}"#).unwrap();
        std::fs::write(data.join("bg-0.dataurl"), b"data:image/png;base64,AAAA").unwrap();
        std::fs::write(data.join("sync-base.txt"), b"base").unwrap();
        std::fs::write(data.join("focus-session.txt"), b"not kept").unwrap();
        std::fs::write(data.join("bg-1.media"), b"big video").unwrap();
        // The same version again: nothing.
        assert_eq!(backup_if_new_version(&data, "0.1.0", day(2)), Ok(None));
        // A new one: a backup of the calendar's files.
        let b = backup_if_new_version(&data, "0.2.0", day(3)).unwrap().expect("a backup");
        assert!(b.ends_with("backups/before-0.2.0-2026-11-03"));
        let mut names: Vec<String> = std::fs::read_dir(&b).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["bg-0.dataurl", "data.json", "sync-base.txt"]);
        assert_eq!(std::fs::read(b.join("data.json")).unwrap(), br#"{"events":[1]}"#);
        assert_eq!(std::fs::read_to_string(data.join(LAST_VERSION_FILE)).unwrap(), "0.2.0");
        // Only the three newest stay.
        for (v, d) in [("0.3.0", 4), ("0.4.0", 5), ("0.5.0", 6), ("0.4.1", 6)] {
            backup_if_new_version(&data, v, day(d)).unwrap();
        }
        let mut left: Vec<String> = std::fs::read_dir(data.join(BACKUPS_DIR)).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["before-0.4.0-2026-11-05", "before-0.4.1-2026-11-06", "before-0.5.0-2026-11-06"]);
        // Going back and forth on one day: a second name, not a replaced backup.
        backup_if_new_version(&data, "0.4.0", day(6)).unwrap();
        backup_if_new_version(&data, "0.4.1", day(6)).unwrap();
        assert!(data.join(BACKUPS_DIR).join("before-0.4.1-2026-11-06-2").is_dir());
        assert_eq!(std::fs::read_dir(data.join(BACKUPS_DIR)).unwrap().count(), KEEP_BACKUPS);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn rotation_orders_by_date_then_age() {
        let dir = tmp("rotate");
        for n in ["before-0.9.0-2026-01-02", "before-0.1.0-2026-03-01", "before-0.2.0-2025-12-31", "before-0.3.0-2026-03-01-2", "unrelated"] {
            std::fs::create_dir(dir.join(n)).unwrap();
        }
        rotate_backups(&dir, 2);
        let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["before-0.1.0-2026-03-01", "before-0.3.0-2026-03-01-2", "unrelated"]);
        assert_eq!(backup_date("before-1.0.0-rc.1-2026-03-01-2"), "2026-03-01");
        // Folders the user made, whatever their names: no date, never a crash.
        for odd in ["before-über", "before-ü-2026-03-01-ß", "before-日本語のフォルダ", "before-"] {
            let _ = backup_date(odd);
        }
        assert_eq!(backup_date("before-ü-2026-03-01-ß"), "2026-03-01");
        std::fs::create_dir(dir.join("before-über-alles")).unwrap();
        rotate_backups(&dir, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
