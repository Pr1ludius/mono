//! Round 16 — the update format, shared by the app (src/update.rs) and the release tool
//! (tools/mono-update, which includes this very file): what is published, how it is signed,
//! and the checks every published file must pass. One copy, so the tool can never publish
//! something the app would refuse.
//!
//! On the server (any static host):
//!
//! ```text
//! <base>/stable/latest.json       the manifest (UTF-8 JSON, below)
//! <base>/stable/latest.json.sig   Ed25519 signature of the exact bytes of latest.json (base64)
//! <base>/files/<sha256>.gz        each file, gzip-compressed, named by the SHA-256 of the
//!                                 uncompressed file (so an unchanged file keeps its name and
//!                                 is never downloaded again)
//! ```
//!
//! The manifest lists every file of a release, per system:
//!
//! ```json
//! { "version": "0.2.0", "date": "2026-12-01", "notes": { "en": "…", "ru": "…" },
//!   "macos":   { "files": [ { "path": "Contents/MacOS/Mono", "sha256": "…", "size": 1, "gz": 1, "exec": true } ] },
//!   "windows": { "files": [ { "path": "Mono.exe", "sha256": "…", "size": 1, "gz": 1 } ] } }
//! ```
//!
//! Paths are relative to the bundle (macOS: inside Mono.app) or to the install folder
//! (Windows), with forward slashes. Fields this version doesn't know are ignored, so a later
//! release can add some without breaking older apps; a system it doesn't know ("linux") too.
//!
//! The app half uses the checks and `gunzip`, the tool half `gzip` and `b64_encode`.
#![allow(dead_code)]

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The manifest may weigh at most this much (a few hundred files take ~100 KB).
pub const MAX_MANIFEST_BYTES: usize = 1 << 20;
/// Its signature file: 88 characters of base64 and a line break.
pub const MAX_SIG_BYTES: usize = 4096;
/// The most files one system's release may have.
pub const MAX_FILES: usize = 10_000;
/// The largest single file (uncompressed). Mono's biggest is its program, ~30 MB.
pub const MAX_FILE_BYTES: u64 = 256 << 20;
/// All files of one system together (uncompressed).
pub const MAX_TOTAL_BYTES: u64 = 1 << 30;
/// Longest relative path, in bytes.
pub const MAX_PATH_BYTES: usize = 512;

/// The signed list of files of one release.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
    /// Release notes by language code ("en", "ru", …). Read leniently: anything but text
    /// is skipped, never an error.
    #[serde(default, deserialize_with = "lenient_notes", skip_serializing_if = "BTreeMap::is_empty")]
    pub notes: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub macos: Option<Release>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub windows: Option<Release>,
}

/// One system's files.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub files: Vec<FileEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    /// Relative, forward slashes ("Contents/Resources/ambient/rain.m4a").
    pub path: String,
    /// SHA-256 of the uncompressed file, lowercase hex.
    pub sha256: String,
    /// Uncompressed size in bytes.
    pub size: u64,
    /// Size of `files/<sha256>.gz` (shown as the download size).
    pub gz: u64,
    /// Must be executable (the program itself, a plug-in's program).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exec: bool,
}

fn lenient_notes<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<String, String>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    let mut out = BTreeMap::new();
    if let serde_json::Value::Object(map) = v {
        for (k, v) in map {
            if let serde_json::Value::String(s) = v {
                out.insert(k, s);
            }
        }
    }
    Ok(out)
}

impl Manifest {
    /// The notes in `lang`, else English, else none.
    pub fn notes_for(&self, lang: &str) -> Option<&str> {
        self.notes.get(lang).or_else(|| self.notes.get("en")).map(String::as_str).filter(|s| !s.trim().is_empty())
    }
}

/// Every check a manifest must pass beyond its signature: a version, and for each system
/// files that stay inside the bundle / install folder, each named once, with sane sizes.
pub fn validate(m: &Manifest) -> Result<(), String> {
    if parse_version(&m.version).is_none() {
        return Err(format!("not a version: {:?}", m.version));
    }
    for (name, rel) in [("macos", &m.macos), ("windows", &m.windows)] {
        if let Some(rel) = rel {
            validate_files(&rel.files).map_err(|e| format!("{name}: {e}"))?;
        }
    }
    Ok(())
}

fn validate_files(files: &[FileEntry]) -> Result<(), String> {
    if files.is_empty() {
        return Err("no files".into());
    }
    if files.len() > MAX_FILES {
        return Err(format!("{} files (at most {MAX_FILES})", files.len()));
    }
    let mut total = 0u64;
    // Lowercase: on the usual Mac and Windows disks "Mono" and "mono" are the same file.
    let mut seen = std::collections::HashSet::new();
    for f in files {
        if !valid_path(&f.path) {
            return Err(format!("bad path {:?}", f.path));
        }
        if !valid_sha256(&f.sha256) {
            return Err(format!("{}: bad sha256", f.path));
        }
        if f.size > MAX_FILE_BYTES {
            return Err(format!("{}: too big", f.path));
        }
        if f.gz > MAX_FILE_BYTES + (1 << 20) {
            return Err(format!("{}: compressed copy too big", f.path));
        }
        total += f.size;
        if !seen.insert(f.path.to_lowercase()) {
            return Err(format!("{} is listed twice", f.path));
        }
    }
    if total > MAX_TOTAL_BYTES {
        return Err("files too big together".into());
    }
    // A file can't also be a folder of another one ("a" and "a/b").
    for f in files {
        let mut at = 0;
        while let Some(i) = f.path[at..].find('/') {
            at += i;
            if seen.contains(&f.path[..at].to_lowercase()) {
                return Err(format!("{} is both a file and a folder", &f.path[..at]));
            }
            at += 1;
        }
    }
    Ok(())
}

/// A relative path that can only name something inside the folder it is joined to, on a Mac
/// and on Windows: forward slashes only, no leading slash, no empty, "." or ".." parts, no
/// drive letters or other colons, no control characters, no characters or names Windows
/// can't store (`<>"|?*`, CON, NUL, COM1 …, a trailing dot or space), not too long. Nor a
/// name the updater itself uses beside a file while it works (`HELPER_ENDINGS`): a release
/// file "X.old" would be taken for X's old copy on Windows and deleted after the update.
pub fn valid_path(p: &str) -> bool {
    if p.is_empty() || p.len() > MAX_PATH_BYTES || p.starts_with('/') {
        return false;
    }
    if p.chars().any(|c| c == '\\' || c == ':' || c.is_control() || matches!(c, '<' | '>' | '"' | '|' | '?' | '*')) {
        return false;
    }
    p.split('/').all(|part| {
        if part.is_empty() || part == "." || part == ".." || part.len() > 255 || part.ends_with('.') || part.ends_with(' ') {
            return false;
        }
        let lower = part.to_ascii_lowercase();
        if HELPER_ENDINGS.iter().any(|e| lower.ends_with(e)) {
            return false;
        }
        let stem = part.split('.').next().unwrap_or(part).to_ascii_uppercase();
        let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit());
        !reserved
    }) && p.split('/').count() <= 32
}

/// What the updater adds to a file's name while it works (src/update/files.rs): the old
/// copy moved aside on Windows ("Mono.exe.old"), a copy on its way in ("….new"), a download
/// being written (".….mono-part"). No release file may end like that.
pub const HELPER_ENDINGS: [&str; 3] = [".old", ".new", ".mono-part"];

/// 64 lowercase hex digits.
pub fn valid_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

// ---------- versions ----------

/// A version as semantic versioning reads it: "1.2.3", "1.2.3-beta.2" ("v1.2.3" too).
/// Build metadata ("+abc") is dropped, as semver says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub nums: [u64; 3],
    pub pre: Vec<String>,
}

pub fn parse_version(s: &str) -> Option<Version> {
    let s = s.trim();
    let s = s.strip_prefix('v').unwrap_or(s);
    let s = s.split('+').next()?;
    let (core, pre) = match s.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (s, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let mut nums = [0u64; 3];
    for (n, p) in nums.iter_mut().zip(&parts) {
        if p.is_empty() || p.len() > 18 || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *n = p.parse().ok()?;
    }
    let pre = match pre {
        None => Vec::new(),
        Some(p) => {
            let ids: Vec<String> = p.split('.').map(str::to_string).collect();
            if ids.iter().any(|i| i.is_empty() || !i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')) {
                return None;
            }
            ids
        }
    };
    Some(Version { nums, pre })
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    /// Semver precedence: numbers first; then a pre-release comes before its release; then
    /// pre-release parts one by one (numbers by value and before words, words by ASCII), and
    /// fewer parts first when all before are equal.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering::*;
        match self.nums.cmp(&other.nums) {
            Equal => {}
            o => return o,
        }
        match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, true) => return Equal,
            (true, false) => return Greater,
            (false, true) => return Less,
            _ => {}
        }
        for (a, b) in self.pre.iter().zip(&other.pre) {
            let o = match (a.parse::<u64>(), b.parse::<u64>()) {
                (Ok(x), Ok(y)) => x.cmp(&y),
                (Ok(_), Err(_)) => Less,
                (Err(_), Ok(_)) => Greater,
                _ => a.cmp(b),
            };
            if o != Equal {
                return o;
            }
        }
        self.pre.len().cmp(&other.pre.len())
    }
}

/// Is `candidate` strictly newer than `current`? False when either isn't a version.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// A pre-release ("0.3.0-beta.1")? False for anything that isn't a version.
pub fn is_prerelease(v: &str) -> bool {
    parse_version(v).is_some_and(|v| !v.pre.is_empty())
}

/// Should a copy running `current` take `candidate`? Only a newer version; and a pre-release
/// only when this copy is a pre-release itself: a beta that reached the stable folder by
/// mistake is never offered to everyone.
pub fn should_take(candidate: &str, current: &str) -> bool {
    is_newer(candidate, current) && (!is_prerelease(candidate) || is_prerelease(current))
}

// ---------- signatures ----------

/// A public key as `links::UPDATE_KEYS` and the release tool write it: 32 bytes, base64.
pub fn decode_key(s: &str) -> Option<[u8; 32]> {
    b64_decode(s.trim())?.try_into().ok()
}

/// Does `sig_text` (base64, as in latest.json.sig) sign exactly `msg` with one of `keys`?
/// Strict verification: no weak keys, no malleable signatures.
#[cfg(not(target_arch = "wasm32"))]
pub fn verify_signature(msg: &[u8], sig_text: &[u8], keys: &[[u8; 32]]) -> bool {
    let Ok(text) = std::str::from_utf8(sig_text) else { return false };
    let Some(bytes) = b64_decode(text.trim()) else { return false };
    let Ok(bytes) = <[u8; 64]>::try_from(bytes) else { return false };
    let sig = ed25519_dalek::Signature::from_bytes(&bytes);
    keys.iter().any(|k| ed25519_dalek::VerifyingKey::from_bytes(k).is_ok_and(|vk| vk.verify_strict(msg, &sig).is_ok()))
}

// ---------- hashes, gzip, base64 ----------

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    hex(&sha2::Sha256::digest(bytes))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// CRC-32 (IEEE), as gzip's trailer has it.
pub fn crc32(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut t = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                k += 1;
            }
            t[i] = c;
            i += 1;
        }
        t
    };
    let mut c = !0u32;
    for &b in bytes {
        c = TABLE[((c ^ b as u32) & 0xff) as usize] ^ (c >> 8);
    }
    !c
}

/// A standard one-member .gz of `data` (what `gzip -9` makes; `gunzip` reads it).
pub fn gzip(data: &[u8]) -> Vec<u8> {
    // No name, no time (the same file always gives the same bytes), "unknown" system.
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 2, 0xff];
    out.extend_from_slice(&miniz_oxide::deflate::compress_to_vec(data, 9));
    out.extend_from_slice(&crc32(data).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out
}

/// Unpack a one-member .gz into at most `limit` bytes; its length and CRC must match.
pub fn gunzip(gz: &[u8], limit: usize) -> Result<Vec<u8>, String> {
    if gz.len() < 18 || gz[0] != 0x1f || gz[1] != 0x8b || gz[2] != 8 {
        return Err("not gzip".into());
    }
    let flags = gz[3];
    if flags & 0xe0 != 0 {
        return Err("unknown gzip flags".into());
    }
    let mut at = 10usize;
    let need = |at: usize, n: usize| if at + n + 8 <= gz.len() { Ok(()) } else { Err("cut short".to_string()) };
    if flags & 4 != 0 {
        need(at, 2)?;
        let xlen = u16::from_le_bytes([gz[at], gz[at + 1]]) as usize;
        need(at, 2 + xlen)?;
        at += 2 + xlen;
    }
    for bit in [8u8, 16] {
        if flags & bit != 0 {
            let end = gz[at..gz.len() - 8].iter().position(|&b| b == 0).ok_or("cut short")?;
            at += end + 1;
        }
    }
    if flags & 2 != 0 {
        need(at, 2)?;
        at += 2;
    }
    let body = &gz[at..gz.len() - 8];
    let out = miniz_oxide::inflate::decompress_to_vec_with_limit(body, limit).map_err(|e| format!("bad deflate data ({:?})", e.status))?;
    let t = &gz[gz.len() - 8..];
    let crc = u32::from_le_bytes([t[0], t[1], t[2], t[3]]);
    let len = u32::from_le_bytes([t[4], t[5], t[6], t[7]]);
    if len != out.len() as u32 || crc != crc32(&out) {
        return Err("damaged (length or CRC)".into());
    }
    Ok(out)
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { B64[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// Standard base64 (padding optional). None = not base64.
pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let body = s.trim_end_matches('=');
    if body.len() % 4 == 1 || s.len() - body.len() > 2 {
        return None;
    }
    let mut out = Vec::with_capacity(body.len() * 3 / 4);
    for c in body.as_bytes().chunks(4) {
        let mut n = 0u32;
        for (i, &d) in c.iter().enumerate() {
            let v = B64.iter().position(|&x| x == d)? as u32;
            n |= v << (18 - 6 * i);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_stay_inside() {
        for ok in ["Mono.exe", "Contents/MacOS/Mono", "Contents/Resources/ambient/rain.m4a", "Contents/_CodeSignature/CodeResources", "a b/c-d_e.f"] {
            assert!(valid_path(ok), "{ok}");
        }
        for bad in [
            "", "/etc/passwd", "../x", "a/../../x", "a/./b", "a//b", "a/", ".", "..", "a\\b", "C:/Windows/x", "C:x", "x\0y", "Icon\r",
            "a/b:stream", "CON", "nul.txt", "Contents/COM1", "lpt9.log", "trailing.", "trailing ", "q?.txt", "a*b", "a|b", "<x>", "\"x\"",
            // The updater's own helper names (Windows would delete a release's "X.old").
            "Mono.exe.old", "NOTICE.TXT.OLD", "ambient/rain.m4a.new", "Contents/.Mono.mono-part", "x.old/y",
        ] {
            assert!(!valid_path(bad), "{bad:?}");
        }
        assert!(!valid_path(&"a/".repeat(40)));
        assert!(!valid_path(&"x".repeat(600)));
        assert!(valid_path("COM.txt") && valid_path("CONSOLE"), "only the device names themselves");
        assert!(valid_path("old.txt") && valid_path("news/x") && valid_path("Contents/Resources/bold"), "only the endings");
    }

    fn entry(path: &str) -> FileEntry {
        FileEntry { path: path.into(), sha256: "0".repeat(64), size: 1, gz: 21, exec: false }
    }

    fn manifest(files: Vec<FileEntry>) -> Manifest {
        Manifest { version: "0.2.0".into(), date: String::new(), notes: BTreeMap::new(), macos: Some(Release { files }), windows: None }
    }

    #[test]
    fn manifests_are_checked() {
        assert_eq!(validate(&manifest(vec![entry("Contents/Info.plist"), entry("Contents/MacOS/Mono")])), Ok(()));
        assert!(validate(&manifest(vec![entry("Contents/../../evil")])).is_err());
        assert!(validate(&manifest(vec![])).is_err());
        assert!(validate(&manifest(vec![entry("a"), entry("A")])).is_err(), "same file on a Mac disk");
        assert!(validate(&manifest(vec![entry("a"), entry("a/b")])).is_err(), "a file and a folder");
        let mut big = entry("x");
        big.size = MAX_FILE_BYTES + 1;
        assert!(validate(&manifest(vec![big])).is_err());
        let mut hexless = entry("x");
        hexless.sha256 = "Z".repeat(64);
        assert!(validate(&manifest(vec![hexless])).is_err());
        let mut m = manifest(vec![entry("x")]);
        m.version = "soon".into();
        assert!(validate(&m).is_err());
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let json = r#"{"version":"1.0.0","channel":"x","notes":{"en":"Hi","ru":"Привет","de":3},
            "macos":{"files":[{"path":"Contents/MacOS/Mono","sha256":"0000000000000000000000000000000000000000000000000000000000000000","size":1,"gz":2,"exec":true,"mode":"0755"}],"delta":[]},
            "linux":{"files":[]}}"#;
        let m: Manifest = serde_json::from_str(json).unwrap();
        assert_eq!(m.version, "1.0.0");
        assert_eq!(m.notes_for("ru"), Some("Привет"));
        assert_eq!(m.notes_for("de"), Some("Hi"), "falls back to English");
        assert!(m.macos.as_ref().unwrap().files[0].exec);
        assert_eq!(validate(&m), Ok(()));
    }

    #[test]
    fn versions_compare_like_semver() {
        let order = ["0.1.0", "0.1.1", "0.2.0-alpha", "0.2.0-alpha.1", "0.2.0-alpha.beta", "0.2.0-beta", "0.2.0-beta.2", "0.2.0-beta.11", "0.2.0-rc.1", "0.2.0", "0.10.0", "1.0.0"];
        for w in order.windows(2) {
            assert!(is_newer(w[1], w[0]), "{} > {}", w[1], w[0]);
            assert!(!is_newer(w[0], w[1]), "{} < {}", w[0], w[1]);
        }
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.2.0+build.5", "0.2.0"), "build metadata doesn't count");
        assert!(is_newer("v1.0.0", "0.9.9"));
        // Pre-releases go only to copies that are pre-releases themselves.
        assert!(!should_take("0.3.0-beta.1", "0.2.0"), "a beta isn't offered to a stable copy");
        assert!(should_take("0.3.0-beta.2", "0.3.0-beta.1"));
        assert!(should_take("0.3.0", "0.3.0-beta.2"), "the release reaches the beta testers");
        assert!(should_take("0.3.0", "0.2.0") && !should_take("0.2.0", "0.2.0"));
        for bad in ["1.0", "1.0.0.0", "1.x.0", "", "1.0.0-", "1.0.0-a..b", "-1.0.0"] {
            assert!(parse_version(bad).is_none(), "{bad}");
            assert!(!is_newer(bad, "0.0.1") && !is_newer("9.9.9", bad), "{bad}");
        }
    }

    #[test]
    fn gzip_both_ways() {
        let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8 ^ (i / 1000) as u8).collect();
        let gz = gzip(&data);
        assert!(gz.len() < data.len());
        assert_eq!(gunzip(&gz, data.len()).unwrap(), data);
        assert!(gunzip(&gz, data.len() - 1).is_err(), "the limit holds");
        let mut bad = gz.clone();
        let n = bad.len();
        bad[n - 6] ^= 1;
        assert!(gunzip(&bad, data.len()).is_err(), "CRC");
        assert!(gunzip(&gz[..gz.len() - 20], data.len()).is_err(), "cut short");
        assert!(gunzip(b"plain text, not gzip at all", 100).is_err());
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        // What the system's gzip makes (a name in the header) reads too.
        let mut named = vec![0x1f, 0x8b, 8, 8, 0, 0, 0, 0, 0, 3];
        named.extend_from_slice(b"rain.m4a\0");
        named.extend_from_slice(&gz[10..]);
        assert_eq!(gunzip(&named, data.len()).unwrap(), data);
    }

    #[test]
    fn base64_both_ways() {
        for n in 0..10usize {
            let b: Vec<u8> = (0..n as u8).map(|i| i.wrapping_mul(97)).collect();
            assert_eq!(b64_decode(&b64_encode(&b)).unwrap(), b);
        }
        assert!(b64_decode("a").is_none());
        assert!(b64_decode("ab!d").is_none());
        assert!(decode_key("YOUR-UPDATE-KEY").is_none());
        assert!(decode_key(&b64_encode(&[7u8; 32])).is_some());
        assert!(decode_key(&b64_encode(&[7u8; 31])).is_none());
    }

    #[test]
    fn signatures() {
        use ed25519_dalek::{Signer, SigningKey};
        let key = SigningKey::from_bytes(&[42u8; 32]);
        let public = key.verifying_key().to_bytes();
        let other = SigningKey::from_bytes(&[43u8; 32]).verifying_key().to_bytes();
        let msg = br#"{"version":"0.2.0"}"#;
        let sig = b64_encode(&key.sign(msg).to_bytes());
        assert!(verify_signature(msg, sig.as_bytes(), &[public]));
        assert!(verify_signature(msg, format!("{sig}\n").as_bytes(), &[other, public]), "any pinned key");
        assert!(!verify_signature(msg, sig.as_bytes(), &[other]), "a key that didn't sign it");
        assert!(!verify_signature(br#"{"version":"9.9.9"}"#, sig.as_bytes(), &[public]), "other bytes");
        assert!(!verify_signature(msg, b"", &[public]));
        assert!(!verify_signature(msg, b"not base64!", &[public]));
        assert!(!verify_signature(msg, sig.as_bytes(), &[]));
    }
}
