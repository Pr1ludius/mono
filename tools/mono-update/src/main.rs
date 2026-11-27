//! mono-update — makes and checks Mono's update folders (docs/RELEASING.md).
//!
//! ```text
//! mono-update keygen [--out mono-update.key]
//!     A new signing key. The file is the secret (never commit it; it's the GitHub secret
//!     MONO_UPDATE_KEY); the public half is printed, to paste into src/links.rs.
//! mono-update pubkey --key FILE
//!     The public half of a key file again.
//! mono-update publish --version V [--notes notes.json] [--macos Mono.app] [--windows DIR]
//!                     [--key FILE] [--date YYYY-MM-DD] --out DIR
//!     DIR/stable/latest.json, its signature, and DIR/files/<sha256>.gz for every file of
//!     the release. Either system may be left out. The key: --key, else $MONO_UPDATE_KEY.
//! mono-update verify --pubkey KEY|FILE [--macos Mono.app] [--windows DIR] DIR
//!     Checks a published folder as the app would (and against the given builds).
//! mono-update verify --pubkey KEY|FILE [--macos Mono.app] [--windows DIR] --url URL
//!     The same for what the server really hands out (`UPDATES` in src/links.rs): the
//!     manifest, its signature and every file, downloaded with curl.
//! ```
//!
//! The format and every check come from Mono's own src/update/format.rs.

#[path = "../../../src/update/format.rs"]
mod format;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ed25519_dalek::{Signer, SigningKey};
use format::{FileEntry, Manifest, Release};

/// What a key file starts with (the rest of the line is the 32-byte secret, base64).
const KEY_TAG: &str = "mono-update-secret-key-v1";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let res = match args.first().map(String::as_str) {
        Some("keygen") => keygen(&args[1..]),
        Some("pubkey") => pubkey(&args[1..]),
        Some("publish") => publish(&args[1..]),
        Some("verify") => verify(&args[1..]),
        _ => Err(USAGE.to_string()),
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("mono-update: {e}");
            ExitCode::FAILURE
        }
    }
}

const USAGE: &str = "usage:
  mono-update keygen [--out mono-update.key]
  mono-update pubkey --key FILE
  mono-update publish --version V [--notes notes.json] [--macos Mono.app] [--windows DIR] [--key FILE] [--date YYYY-MM-DD] --out DIR
  mono-update verify --pubkey KEY|FILE [--macos Mono.app] [--windows DIR] DIR
  mono-update verify --pubkey KEY|FILE [--macos Mono.app] [--windows DIR] --url URL";

/// `--name value` options and the plain arguments.
struct Args {
    opts: BTreeMap<String, String>,
    plain: Vec<String>,
}

fn parse(args: &[String], known: &[&str]) -> Result<Args, String> {
    let mut opts = BTreeMap::new();
    let mut plain = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if let Some(name) = a.strip_prefix("--") {
            if !known.contains(&name) {
                return Err(format!("unknown option --{name}\n{USAGE}"));
            }
            let v = it.next().ok_or_else(|| format!("--{name} needs a value"))?;
            opts.insert(name.to_string(), v.clone());
        } else {
            plain.push(a.clone());
        }
    }
    Ok(Args { opts, plain })
}

// ---------- keys ----------

fn keygen(args: &[String]) -> Result<(), String> {
    let a = parse(args, &["out"])?;
    let out = PathBuf::from(a.opts.get("out").map(String::as_str).unwrap_or("mono-update.key"));
    if out.exists() {
        return Err(format!("{} exists already (a key is never overwritten)", out.display()));
    }
    let mut seed = [0u8; 32];
    getrandom::getrandom(&mut seed).map_err(|e| format!("no randomness: {e}"))?;
    let key = SigningKey::from_bytes(&seed);
    write_secret(&out, &format!("{KEY_TAG} {}\n", format::b64_encode(&seed)))?;
    println!("Wrote the secret key to {} — keep it private, never commit it.", out.display());
    println!("Set it as the GitHub secret MONO_UPDATE_KEY (the whole line), and put the public key in src/links.rs:");
    println!();
    println!("pub const UPDATE_KEYS: &[&str] = &[\"{}\"];", format::b64_encode(&key.verifying_key().to_bytes()));
    Ok(())
}

/// Readable by its owner only.
fn write_secret(p: &Path, text: &str) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(p).map_err(|e| format!("{}: {e}", p.display()))?;
        f.write_all(text.as_bytes()).map_err(|e| format!("{}: {e}", p.display()))
    }
    #[cfg(not(unix))]
    {
        std::fs::write(p, text).map_err(|e| format!("{}: {e}", p.display()))
    }
}

/// A key file's text (or $MONO_UPDATE_KEY's): "mono-update-secret-key-v1 <base64>", or just
/// the base64.
fn read_key(text: &str) -> Result<SigningKey, String> {
    let b64 = text.trim().strip_prefix(KEY_TAG).unwrap_or(text.trim()).trim();
    let seed: [u8; 32] = format::b64_decode(b64).and_then(|b| b.try_into().ok()).ok_or("not a mono-update key (make one with `mono-update keygen`)")?;
    Ok(SigningKey::from_bytes(&seed))
}

fn signing_key(a: &Args) -> Result<SigningKey, String> {
    match a.opts.get("key") {
        Some(p) => read_key(&std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))?),
        None => read_key(&std::env::var("MONO_UPDATE_KEY").map_err(|_| "no key: pass --key FILE or set MONO_UPDATE_KEY".to_string())?),
    }
}

fn pubkey(args: &[String]) -> Result<(), String> {
    let a = parse(args, &["key"])?;
    let key = signing_key(&a)?;
    println!("{}", format::b64_encode(&key.verifying_key().to_bytes()));
    Ok(())
}

// ---------- publishing ----------

/// Every file of a build as the manifest lists it (no hashes yet): plain files only — a
/// link in a release is an error — sorted by path. `.DS_Store` files (Finder's) are left out.
fn list_build(root: &Path) -> Result<Vec<(String, PathBuf, bool)>, String> {
    if !root.is_dir() {
        return Err(format!("{} is not a folder", root.display()));
    }
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, rel)) = stack.pop() {
        for e in std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let e = e.map_err(|e| e.to_string())?;
            let name = e.file_name().to_string_lossy().into_owned();
            let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            let t = e.file_type().map_err(|e| e.to_string())?;
            if t.is_dir() {
                stack.push((e.path(), r));
            } else if t.is_symlink() {
                return Err(format!("{r} is a link; a release must have plain files only"));
            } else if name == ".DS_Store" {
                eprintln!("note: leaving out {r}");
            } else if !format::valid_path(&r) {
                return Err(format!("{r:?} can't be part of an update (see format::valid_path)"));
            } else {
                out.push((r, e.path(), executable(&e.path())));
            }
        }
    }
    out.sort();
    Ok(out)
}

fn executable(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(p).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        false
    }
}

/// Hash and compress a build's files into `out/files`, content-addressed (a blob already
/// there and intact is kept). The manifest's file list.
fn pack(root: &Path, out: &Path, mac: bool) -> Result<Vec<FileEntry>, String> {
    let files_dir = out.join("files");
    std::fs::create_dir_all(&files_dir).map_err(|e| e.to_string())?;
    let mut list = Vec::new();
    for (rel, path, exec) in list_build(root)? {
        let data = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let sha = format::sha256_hex(&data);
        let blob = files_dir.join(format!("{sha}.gz"));
        let intact = std::fs::read(&blob).ok().and_then(|gz| format::gunzip(&gz, data.len()).ok()).is_some_and(|d| d == data);
        if !intact {
            let gz = format::gzip(&data);
            let tmp = blob.with_extension("gz.tmp");
            std::fs::write(&tmp, &gz).and_then(|_| std::fs::rename(&tmp, &blob)).map_err(|e| format!("{}: {e}", blob.display()))?;
        }
        let gz = std::fs::metadata(&blob).map_err(|e| e.to_string())?.len();
        list.push(FileEntry { path: rel, sha256: sha, size: data.len() as u64, gz, exec: mac && exec });
    }
    Ok(list)
}

/// Today (UTC) as YYYY-MM-DD, without a date library.
fn today() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let days = secs.div_euclid(86_400);
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

fn publish(args: &[String]) -> Result<(), String> {
    let a = parse(args, &["version", "notes", "macos", "windows", "key", "out", "date"])?;
    let version = a.opts.get("version").ok_or("--version is needed")?.trim_start_matches('v').to_string();
    if format::parse_version(&version).is_none() {
        return Err(format!("{version:?} is not a version like 0.2.0"));
    }
    let out = PathBuf::from(a.opts.get("out").ok_or("--out is needed")?);
    let key = signing_key(&a)?;
    let notes: BTreeMap<String, String> = match a.opts.get("notes") {
        Some(p) => {
            let text = std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))?;
            serde_json::from_str(&text).map_err(|e| format!("{p}: release notes must be {{\"en\": \"…\", \"ru\": \"…\"}}: {e}"))?
        }
        None => BTreeMap::new(),
    };
    if a.opts.get("macos").is_none() && a.opts.get("windows").is_none() {
        return Err("nothing to publish: pass --macos and/or --windows".into());
    }
    let mut m = Manifest { version: version.clone(), date: a.opts.get("date").cloned().unwrap_or_else(today), notes, macos: None, windows: None };
    if let Some(app) = a.opts.get("macos") {
        let app = Path::new(app);
        let plist = std::fs::read_to_string(app.join("Contents/Info.plist")).map_err(|_| format!("{} is not an app bundle (no Contents/Info.plist)", app.display()))?;
        // A release under another number than its program has would be offered again and
        // again: the app restarts into the same version, which finds the "newer" one anew.
        match plist_version(&plist) {
            Some(v) if v.trim_start_matches('v') != version => {
                return Err(format!("{} is version {v}, not {version} (build it with MONO_VERSION={version})", app.display()));
            }
            Some(_) => {}
            None => eprintln!("note: no CFBundleShortVersionString in {}/Contents/Info.plist: its version isn't checked", app.display()),
        }
        m.macos = Some(Release { files: pack(app, &out, true)? });
    }
    if let Some(dir) = a.opts.get("windows") {
        let dir = Path::new(dir);
        if !dir.join("Mono.exe").is_file() {
            return Err(format!("{} has no Mono.exe", dir.display()));
        }
        m.windows = Some(Release { files: pack(dir, &out, false)? });
    }
    // The app's own checks: what it would refuse is never published.
    format::validate(&m)?;
    let json = serde_json::to_vec_pretty(&m).map_err(|e| e.to_string())?;
    if json.len() > format::MAX_MANIFEST_BYTES {
        return Err("the manifest is too big".into());
    }
    let sig = format!("{}\n", format::b64_encode(&key.sign(&json).to_bytes()));
    if !format::verify_signature(&json, sig.as_bytes(), &[key.verifying_key().to_bytes()]) {
        return Err("the signature doesn't verify (this is a bug)".into());
    }
    let stable = out.join("stable");
    std::fs::create_dir_all(&stable).map_err(|e| e.to_string())?;
    for (name, bytes) in [("latest.json", json.as_slice()), ("latest.json.sig", sig.as_bytes())] {
        let p = stable.join(name);
        let tmp = stable.join(format!(".{name}.tmp"));
        std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, &p)).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    for (name, rel) in [("macOS", &m.macos), ("Windows", &m.windows)] {
        if let Some(r) = rel {
            let size: u64 = r.files.iter().map(|f| f.size).sum();
            let gz: u64 = r.files.iter().map(|f| f.gz).sum();
            println!("{name}: {} files, {size} bytes ({gz} compressed)", r.files.len());
        }
    }
    println!("Published Mono {version} to {} (signed by {})", out.display(), format::b64_encode(&key.verifying_key().to_bytes()));
    Ok(())
}

/// The version an Info.plist (XML, as build-desktop.sh writes it) gives the bundle.
fn plist_version(plist: &str) -> Option<String> {
    let after = &plist[plist.find("<key>CFBundleShortVersionString</key>")? + "<key>CFBundleShortVersionString</key>".len()..];
    let start = after.find("<string>")? + "<string>".len();
    // Only blanks between the key and its value.
    if !after[..start - "<string>".len()].trim().is_empty() {
        return None;
    }
    let end = after[start..].find("</string>")?;
    Some(after[start..start + end].trim().to_string())
}

// ---------- checking ----------

fn verify(args: &[String]) -> Result<(), String> {
    let a = parse(args, &["pubkey", "macos", "windows", "url"])?;
    let pk = a.opts.get("pubkey").ok_or("--pubkey is needed")?;
    let pk_text = if Path::new(pk).is_file() { std::fs::read_to_string(pk).map_err(|e| e.to_string())? } else { pk.clone() };
    let key = format::decode_key(pk_text.trim().trim_matches(|c| c == '"' || c == ',' || c == '[' || c == ']')).ok_or("--pubkey: not a public key (32 bytes, base64)")?;
    let Some(url) = a.opts.get("url") else {
        let dir = PathBuf::from(a.plain.first().ok_or("which folder? (the one with stable/ and files/), or --url")?);
        return verify_dir(&dir, key, &a);
    };
    // What the server hands out, into a folder of its own, checked like a local one.
    let dir = std::env::temp_dir().join(format!("mono-update-verify-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let res = download_mirror(url.trim_end_matches('/'), &dir, key).and_then(|_| verify_dir(&dir, key, &a));
    let _ = std::fs::remove_dir_all(&dir);
    res
}

/// Fetch `url/<rel>` into `to` with curl: https only (plain http just to this computer, for
/// a test server), as the app asks (no cache).
fn fetch(url: &str, rel: &str, to: &Path) -> Result<(), String> {
    let local = ["http://127.0.0.1", "http://localhost", "http://[::1]"].iter().any(|p| url.starts_with(p) && url[p.len()..].starts_with([':', '/']));
    if !url.starts_with("https://") && !local {
        return Err(format!("{url}: https only"));
    }
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let st = std::process::Command::new("curl")
        .args(["-q", "--globoff", "-fsS", "--connect-timeout", "20", "--max-time", "600", "-H", "Cache-Control: no-cache", "-o"])
        .arg(to)
        .arg(format!("{url}/{rel}"))
        .status()
        .map_err(|e| format!("curl: {e}"))?;
    if st.success() {
        Ok(())
    } else {
        Err(format!("{url}/{rel}: curl failed ({st})"))
    }
}

/// The published folder at `url`, as far as its signed manifest names files.
fn download_mirror(url: &str, dir: &Path, key: [u8; 32]) -> Result<(), String> {
    fetch(url, "stable/latest.json", &dir.join("stable/latest.json"))?;
    fetch(url, "stable/latest.json.sig", &dir.join("stable/latest.json.sig"))?;
    let json = std::fs::read(dir.join("stable/latest.json")).map_err(|e| e.to_string())?;
    let sig = std::fs::read(dir.join("stable/latest.json.sig")).map_err(|e| e.to_string())?;
    // Nothing of an unsigned manifest is read, here either.
    if !format::verify_signature(&json, &sig, &[key]) {
        return Err("the server's manifest isn't signed by this key (or its signature is another release's: a cache?)".into());
    }
    let m: Manifest = serde_json::from_slice(&json).map_err(|e| format!("latest.json: {e}"))?;
    format::validate(&m)?;
    let mut seen = std::collections::BTreeSet::new();
    for rel in [&m.macos, &m.windows].into_iter().flatten() {
        for f in &rel.files {
            if seen.insert(f.sha256.clone()) {
                let name = format!("files/{}.gz", f.sha256);
                fetch(url, &name, &dir.join(&name))?;
            }
        }
    }
    println!("Downloaded the manifest and {} files from {url}", seen.len());
    Ok(())
}

fn verify_dir(dir: &Path, key: [u8; 32], a: &Args) -> Result<(), String> {
    let json = std::fs::read(dir.join("stable/latest.json")).map_err(|e| format!("stable/latest.json: {e}"))?;
    let sig = std::fs::read(dir.join("stable/latest.json.sig")).map_err(|e| format!("stable/latest.json.sig: {e}"))?;
    if !format::verify_signature(&json, &sig, &[key]) {
        return Err("the signature doesn't match this key".into());
    }
    let m: Manifest = serde_json::from_slice(&json).map_err(|e| format!("latest.json: {e}"))?;
    format::validate(&m)?;
    let mut n = 0;
    for (name, rel, local) in [("macos", &m.macos, a.opts.get("macos")), ("windows", &m.windows, a.opts.get("windows"))] {
        let Some(rel) = rel else {
            if local.is_some() {
                return Err(format!("the manifest has no {name} release"));
            }
            continue;
        };
        for f in &rel.files {
            let blob = dir.join("files").join(format!("{}.gz", f.sha256));
            let gz = std::fs::read(&blob).map_err(|e| format!("{}: {e}", blob.display()))?;
            if gz.len() as u64 != f.gz {
                return Err(format!("{}: {} bytes, the manifest says {}", blob.display(), gz.len(), f.gz));
            }
            let data = format::gunzip(&gz, f.size as usize).map_err(|e| format!("{}: {e}", f.path))?;
            if data.len() as u64 != f.size || format::sha256_hex(&data) != f.sha256 {
                return Err(format!("{}: the blob isn't the file", f.path));
            }
            n += 1;
        }
        // The same as a build on disk? (Every file, nothing more.)
        if let Some(local) = local {
            let on_disk = list_build(Path::new(local))?;
            let listed: BTreeMap<&str, &FileEntry> = rel.files.iter().map(|f| (f.path.as_str(), f)).collect();
            if on_disk.len() != listed.len() {
                return Err(format!("{local}: {} files, the {name} release has {}", on_disk.len(), listed.len()));
            }
            for (r, p, _) in on_disk {
                let f = listed.get(r.as_str()).ok_or_else(|| format!("{r} isn't in the {name} release"))?;
                let data = std::fs::read(&p).map_err(|e| e.to_string())?;
                if format::sha256_hex(&data) != f.sha256 {
                    return Err(format!("{r} differs from the {name} release"));
                }
            }
        }
    }
    println!("OK: Mono {} ({}), {n} files, signature and every blob check out", m.version, if m.date.is_empty() { "no date" } else { &m.date });
    Ok(())
}

#[cfg(test)]
mod tool_tests {
    use super::*;

    #[test]
    fn dates() {
        let t = today();
        assert_eq!(t.len(), 10);
        assert!(t.starts_with("20"));
    }

    #[test]
    fn key_files_read_back() {
        let seed = [5u8; 32];
        let line = format!("{KEY_TAG} {}\n", format::b64_encode(&seed));
        assert_eq!(read_key(&line).unwrap().to_bytes(), seed);
        assert_eq!(read_key(&format::b64_encode(&seed)).unwrap().to_bytes(), seed);
        assert!(read_key("nonsense").is_err());
    }

    #[test]
    fn bundle_versions_are_read_from_the_plist() {
        let plist = "<dict>\n  <key>CFBundleVersion</key><string>9</string>\n  <key>CFBundleShortVersionString</key>\n  <string>0.2.0</string>\n</dict>";
        assert_eq!(plist_version(plist).as_deref(), Some("0.2.0"));
        assert_eq!(plist_version("<plist/>"), None);
        assert_eq!(plist_version("<key>CFBundleShortVersionString</key><key>x</key><string>1</string>"), None, "not its value");
    }

    #[test]
    fn publish_then_verify() {
        let root = std::env::temp_dir().join(format!("mono-update-tool-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let app = root.join("Mono.app");
        std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        std::fs::write(app.join("Contents/Info.plist"), b"<plist/>").unwrap();
        std::fs::write(app.join("Contents/MacOS/Mono"), b"program").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(app.join("Contents/MacOS/Mono"), std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let key = root.join("k.key");
        let seed = [3u8; 32];
        std::fs::write(&key, format!("{KEY_TAG} {}", format::b64_encode(&seed))).unwrap();
        let out = root.join("out");
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        publish(&s(&["--version", "0.2.0", "--macos", app.to_str().unwrap(), "--key", key.to_str().unwrap(), "--out", out.to_str().unwrap(), "--date", "2026-11-18"])).unwrap();
        let pk = format::b64_encode(&SigningKey::from_bytes(&seed).verifying_key().to_bytes());
        verify(&s(&["--pubkey", &pk, "--macos", app.to_str().unwrap(), out.to_str().unwrap()])).unwrap();
        let m: Manifest = serde_json::from_slice(&std::fs::read(out.join("stable/latest.json")).unwrap()).unwrap();
        let prog = m.macos.as_ref().unwrap().files.iter().find(|f| f.path == "Contents/MacOS/Mono").unwrap();
        assert!(prog.exec || cfg!(not(unix)));
        // Another key, a changed blob: refused.
        let other = format::b64_encode(&SigningKey::from_bytes(&[4u8; 32]).verifying_key().to_bytes());
        assert!(verify(&s(&["--pubkey", &other, out.to_str().unwrap()])).is_err());
        std::fs::write(out.join("files").join(format!("{}.gz", prog.sha256)), format::gzip(b"evil")).unwrap();
        assert!(verify(&s(&["--pubkey", &pk, out.to_str().unwrap()])).is_err());
        // A bundle whose Info.plist says another version is refused (it would be offered forever).
        std::fs::write(app.join("Contents/Info.plist"), b"<dict><key>CFBundleShortVersionString</key><string>0.1.9</string></dict>").unwrap();
        let err = publish(&s(&["--version", "0.2.0", "--macos", app.to_str().unwrap(), "--key", key.to_str().unwrap(), "--out", out.to_str().unwrap()])).unwrap_err();
        assert!(err.contains("0.1.9"), "{err}");
        std::fs::write(app.join("Contents/Info.plist"), b"<dict><key>CFBundleShortVersionString</key><string>0.2.0</string></dict>").unwrap();
        publish(&s(&["--version", "v0.2.0", "--macos", app.to_str().unwrap(), "--key", key.to_str().unwrap(), "--out", out.to_str().unwrap()])).unwrap();
        // The updater's own helper names can't be published (Windows would delete "X.old").
        std::fs::write(app.join("Contents/MacOS/Mono.old"), b"x").unwrap();
        assert!(publish(&s(&["--version", "0.2.0", "--macos", app.to_str().unwrap(), "--key", key.to_str().unwrap(), "--out", out.to_str().unwrap()])).is_err());
        std::fs::remove_file(app.join("Contents/MacOS/Mono.old")).unwrap();
        // A link in a build is refused.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc/hosts", app.join("Contents/hosts")).unwrap();
            assert!(publish(&s(&["--version", "0.2.1", "--macos", app.to_str().unwrap(), "--key", key.to_str().unwrap(), "--out", out.to_str().unwrap()])).is_err());
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
