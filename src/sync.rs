//! Sync between your own devices (the Mac app, the web app on a phone…) without accounts.
//!
//! **Pairing.** One device makes a secret of 32 random bytes and shows it as a QR code /
//! pairing link (`<web app>#sync=<secret>&r=<relay>`); the other device scans or pastes it.
//! Everything else is derived from the secret with HKDF-SHA256:
//! * `box_id` (16 bytes, hex) — where the calendar is kept on the relay ("mono-sync box");
//! * `write_token` (32 bytes, base64url) — lets a device replace the box ("mono-sync write");
//! * `key` (32 bytes) — encrypts it ("mono-sync key").
//!
//! So whoever has the code can read and change the calendar — the UI says so — and the relay
//! never can: it only ever sees `box_id`, `write_token` and ciphertext.
//!
//! **What is stored on the relay.** One [`Doc`] per box: calendars, events, tasks,
//! "Recently deleted" and event templates, as JSON, deflated, then sealed with AES-256-GCM (a fresh random
//! 96-bit nonce per upload, prepended; associated data "mono-sync v1"). The body is text —
//! `m1.<base64url(nonce ‖ ciphertext)>` — so the same bytes travel unchanged through fetch,
//! curl, a Worker and the Python test relay. Not synced: settings (each device has its own
//! theme, language, hidden calendars…), the generated holidays calendar and the events that
//! subscribed calendars read from their feed (every device makes / reads those itself, so
//! they never fight over ids); a subscribed calendar itself (name, colour, link) is synced.
//!
//! **Merging.** Each device keeps the last version both sides agreed on (the "base", with
//! the relay's ETag; web: `localStorage["mono.sync.base"]`, desktop: a file next to
//! data.json) and merges item by item ([`merge`]): changed on one side → that side; changed
//! on both → the relay's copy (the device that synced first wins) unless both are equal;
//! deleted on one side and untouched on the other → deleted (an edit beats a delete); created
//! on both sides under the same id → the relay's copy keeps the id, the local one gets a fresh
//! id above both `next_id`s (references to it are rewritten). Events left without their
//! calendar (deleted on the other device) go to "Recently deleted". The first sync of a
//! device that joins ([`join`]) has no base: it is a union — built-in calendars (Work,
//! Personal…) are matched by kind, identical items are kept once, and the untouched example
//! events of a first run ([`starter_marks`]) are dropped instead of being copied everywhere.
//! Turning sync off keeps the base for that box (only the last box left; `sync.kept`): joining
//! it again with the same code merges from there, so what the other devices deleted or edited
//! meanwhile stays deleted / edited. Erasing the calendar or restoring a backup drops it (the
//! replaced calendar would read as "everything deleted"). Without it, an item deleted there
//! and unchanged here stays deleted ([`join`]).
//!
//! **When.** After local changes (2 s after they were saved), every minute while the window is
//! visible, on focus, at start and from "Sync now". GET with If-None-Match (a 304 costs no
//! data), merge, apply (outside undo history — the undo steps are rebased onto the result so
//! ⌘Z doesn't undo the other device's changes), then PUT with If-Match; a 412 (someone wrote
//! in between) starts over once from a fresh GET. While an event is open in the editor the
//! sync waits, so text being typed is never replaced underneath.
//!
//! **Network.** Web: `fetch()` through `document::eval`. Desktop: the system's curl on a
//! background thread (as for subscribed calendars) — it works while the window is hidden,
//! and the write token goes to curl through stdin, never on its command line.
//!
//! **Format versions.** [`DOC_V`] is written into every upload. A device that finds a newer
//! version stops syncing (and says "update Mono") instead of rewriting data whose new fields
//! it would silently drop.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use chrono::NaiveDateTime;
use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use crate::model::{Calendar, Data, Event, Id, Task, Trashed};

/// Version of [`Doc`]. Bump it when a change would lose data in older apps.
pub const DOC_V: u32 = 1;
/// The secret: 32 random bytes.
pub const SECRET_LEN: usize = 32;
/// The most the relay keeps per box (it refuses more with 413; relay/worker.js MAX_BYTES).
/// The calendar is compressed before it is encrypted: tens of thousands of events fit.
pub const MAX_BODY: usize = 2 * 1024 * 1024;
/// Ciphertext prefix (format of the body).
const BODY_PREFIX: &str = "m1.";
/// Associated data of every seal: binds the ciphertext to this purpose and format.
const AAD: &[u8] = b"mono-sync v1";
/// The most a decrypted document may inflate to.
const MAX_JSON: usize = 64 * 1024 * 1024;

// ---------- encodings ----------

const B64URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Base64url without padding.
pub fn b64url(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..=c.len() {
            out.push(B64URL[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

/// Base64url back to bytes; also takes the standard alphabet and padding (a code copied
/// through some other app may have been "fixed" on the way). None on anything else.
pub fn b64url_decode(s: &str) -> Option<Vec<u8>> {
    let s = s.trim().trim_end_matches('=');
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for ch in s.bytes() {
        let v = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a' + 26,
            b'0'..=b'9' => ch - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        } as u32;
        acc = acc << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    // A lone trailing character (6 bits) can't be the end of any byte string.
    (bits < 6).then_some(out)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Percent-encode everything but unreserved characters (for the relay in the pairing link).
fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let digit = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (digit(b[i + 1]), digit(b[i + 2])) {
                out.push(h << 4 | l);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A stable fingerprint of a value (FNV-1a over its JSON): same value, same number, on every
/// device and build. (Round 18: also `Data::relabel_starter`.)
pub(crate) fn fingerprint<T: Serialize>(x: &T) -> u64 {
    let json = serde_json::to_vec(x).unwrap_or_default();
    json.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x0100_0000_01b3))
}

// ---------- the secret and what comes from it ----------

/// Why syncing didn't work. Kept as a [`SyncError::code`] in the status (shown in the
/// current language).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SyncError {
    /// No relay address yet (the built-in one is still a placeholder).
    NoRelay,
    /// The relay address isn't an http(s) URL.
    BadRelay,
    Network,
    Timeout,
    /// The relay answered with this status.
    Http(u16),
    /// 401 / 403: the relay didn't take this device's write token.
    Denied,
    /// 413, or more than [`MAX_BODY`] to upload.
    TooBig,
    /// The box can't be opened with this key (another code, or damaged data).
    Key,
    /// Another device wrote a newer format.
    Newer,
    /// The relay's answer made no sense (no ETag, not a Mono box…).
    Relay,
    /// No randomness for a secret / nonce (shouldn't happen).
    Random,
}

impl SyncError {
    pub fn code(self) -> String {
        match self {
            SyncError::NoRelay => "no_relay".into(),
            SyncError::BadRelay => "bad_relay".into(),
            SyncError::Network => "network".into(),
            SyncError::Timeout => "timeout".into(),
            SyncError::Http(s) => format!("http:{s}"),
            SyncError::Denied => "denied".into(),
            SyncError::TooBig => "too_big".into(),
            SyncError::Key => "key".into(),
            SyncError::Newer => "newer".into(),
            SyncError::Relay => "relay".into(),
            SyncError::Random => "random".into(),
        }
    }

    /// Back from [`SyncError::code`] (unknown codes read as a network problem).
    pub fn from_code(code: &str) -> SyncError {
        match code {
            "no_relay" => SyncError::NoRelay,
            "bad_relay" => SyncError::BadRelay,
            "timeout" => SyncError::Timeout,
            "denied" => SyncError::Denied,
            "too_big" => SyncError::TooBig,
            "key" => SyncError::Key,
            "newer" => SyncError::Newer,
            "relay" => SyncError::Relay,
            "random" => SyncError::Random,
            c => c.strip_prefix("http:").and_then(|s| s.parse().ok()).map(SyncError::Http).unwrap_or(SyncError::Network),
        }
    }

    /// What went wrong, in plain words.
    pub fn message(self, t: &crate::i18n::Tr) -> String {
        match self {
            SyncError::NoRelay => t.sync_err_unset.into(),
            SyncError::BadRelay => t.sync_err_bad_server.into(),
            SyncError::Network => t.sync_err_network.into(),
            SyncError::Timeout => t.sync_err_timeout.into(),
            SyncError::Http(s) => t.sync_err_server.replace("{code}", &s.to_string()),
            SyncError::Denied => t.sync_err_denied.into(),
            SyncError::TooBig => t.sync_err_too_big.into(),
            SyncError::Key => t.sync_err_key.into(),
            SyncError::Newer => t.sync_err_newer.into(),
            SyncError::Relay | SyncError::Random => t.sync_err_relay.into(),
        }
    }
}

/// A new secret from the system's secure random generator, base64url.
pub fn new_secret() -> Result<String, SyncError> {
    let mut s = [0u8; SECRET_LEN];
    getrandom::getrandom(&mut s).map_err(|_| SyncError::Random)?;
    Ok(b64url(&s))
}

/// The secret's bytes, if `code` is one.
pub fn secret_bytes(code: &str) -> Option<[u8; SECRET_LEN]> {
    b64url_decode(code)?.try_into().ok()
}

/// What a device derives from the secret.
pub struct Keys {
    pub box_id: String,
    pub write_token: String,
    key: [u8; 32],
}

impl Keys {
    pub fn from_secret(secret: &[u8; SECRET_LEN]) -> Keys {
        let hk = Hkdf::<Sha256>::new(None, secret);
        let mut box_id = [0u8; 16];
        let mut token = [0u8; 32];
        let mut key = [0u8; 32];
        // Lengths up to 255 × 32 bytes are always valid for HKDF-SHA256.
        hk.expand(b"mono-sync box", &mut box_id).expect("valid HKDF length");
        hk.expand(b"mono-sync write", &mut token).expect("valid HKDF length");
        hk.expand(b"mono-sync key", &mut key).expect("valid HKDF length");
        Keys { box_id: hex(&box_id), write_token: b64url(&token), key }
    }

    /// Seal a document for the relay: JSON → deflate → AES-256-GCM.
    pub fn seal(&self, doc: &Doc) -> Result<String, SyncError> {
        let json = serde_json::to_vec(doc).map_err(|_| SyncError::Relay)?;
        let packed = miniz_oxide::deflate::compress_to_vec(&json, 6);
        let mut nonce = [0u8; 12];
        getrandom::getrandom(&mut nonce).map_err(|_| SyncError::Random)?;
        let cipher = Aes256Gcm::new_from_slice(&self.key).map_err(|_| SyncError::Key)?;
        let ct = cipher.encrypt(Nonce::from_slice(&nonce), Payload { msg: &packed, aad: AAD }).map_err(|_| SyncError::Key)?;
        let mut all = Vec::with_capacity(12 + ct.len());
        all.extend_from_slice(&nonce);
        all.extend_from_slice(&ct);
        Ok(format!("{BODY_PREFIX}{}", b64url(&all)))
    }

    /// Open what [`Keys::seal`] made. A wrong key or any change to the body fails.
    pub fn open(&self, body: &str) -> Result<Doc, SyncError> {
        let Some(rest) = body.trim().strip_prefix(BODY_PREFIX) else {
            // "m2." and later: written by a newer Mono.
            let newer = body.starts_with('m') && body.get(1..).and_then(|r| r.split('.').next()).is_some_and(|v| v.parse::<u32>().is_ok_and(|v| v > 1));
            return Err(if newer { SyncError::Newer } else { SyncError::Relay });
        };
        let all = b64url_decode(rest).ok_or(SyncError::Key)?;
        if all.len() < 12 + 16 {
            return Err(SyncError::Key);
        }
        let cipher = Aes256Gcm::new_from_slice(&self.key).map_err(|_| SyncError::Key)?;
        let packed = cipher.decrypt(Nonce::from_slice(&all[..12]), Payload { msg: &all[12..], aad: AAD }).map_err(|_| SyncError::Key)?;
        let json = miniz_oxide::inflate::decompress_to_vec_with_limit(&packed, MAX_JSON).map_err(|_| SyncError::Key)?;
        let v: serde_json::Value = serde_json::from_slice(&json).map_err(|_| SyncError::Relay)?;
        if v.get("v").and_then(|x| x.as_u64()).unwrap_or(1) > DOC_V as u64 {
            return Err(SyncError::Newer);
        }
        let mut doc: Doc = serde_json::from_value(v).map_err(|_| SyncError::Relay)?;
        doc.canonicalize();
        Ok(doc)
    }
}

/// An invitation to join: a secret and the relay it syncs through (None = this device's).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Invite {
    pub secret: String,
    pub relay: Option<String>,
}

/// The pairing link for this device's sync.
pub fn pairing_link(secret: &str, relay: &str) -> String {
    format!("{}#sync={secret}&r={}", crate::links::app_url(), url_encode(relay))
}

/// Read a pairing link (or its bare code) that was scanned, opened or pasted.
pub fn parse_invite(text: &str) -> Option<Invite> {
    let t = text.trim().trim_matches(|c: char| matches!(c, '<' | '>' | '"' | '\''));
    if let Some(i) = t.find("sync=") {
        // In the fragment (or query) of the link: sync=…&r=…
        let before = t[..i].chars().next_back();
        if before.is_some_and(|c| !matches!(c, '#' | '&' | '?')) {
            return None;
        }
        let params = &t[i..];
        let mut secret = None;
        let mut relay = None;
        for p in params.split('&') {
            if let Some(v) = p.strip_prefix("sync=") {
                secret = Some(v.to_string());
            } else if let Some(v) = p.strip_prefix("r=") {
                let r = url_decode(v);
                relay = normalize_relay(&r).ok();
            }
        }
        let secret = secret?;
        secret_bytes(&secret)?;
        return Some(Invite { secret, relay });
    }
    // Just the code (43 characters).
    secret_bytes(t).map(|_| Invite { secret: t.to_string(), relay: None })
}

/// A relay address as stored: http(s), no trailing slash, no query or fragment.
pub fn normalize_relay(input: &str) -> Result<String, SyncError> {
    let s = input.trim().trim_end_matches('/');
    if s.is_empty() {
        return Err(SyncError::NoRelay);
    }
    let lower = s.to_ascii_lowercase();
    let rest = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://")).ok_or(SyncError::BadRelay)?;
    let host = rest.split(['/', ':']).next().unwrap_or("");
    let ok = !host.is_empty()
        && !s.contains(['?', '#', ' ', '"', '\'', '\\', '\n', '\r', '<', '>'])
        && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '[' | ']'));
    if !ok {
        return Err(SyncError::BadRelay);
    }
    Ok(s.to_string())
}

/// The relay this device uses: the one typed in Settings, else Mono's own.
pub fn relay_of(s: &crate::model::Settings) -> Result<String, SyncError> {
    let typed = s.sync_relay.trim();
    if typed.is_empty() {
        if crate::links::relay_unset() {
            return Err(SyncError::NoRelay);
        }
        return normalize_relay(crate::links::SYNC_RELAY);
    }
    normalize_relay(typed)
}

// ---------- the synced document ----------

/// What is synced: everything a device shares with the others.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Doc {
    #[serde(default = "doc_v")]
    pub v: u32,
    #[serde(default)]
    pub next_id: Id,
    #[serde(default)]
    pub calendars: Vec<Calendar>,
    #[serde(default)]
    pub events: Vec<Event>,
    #[serde(default)]
    pub tasks: Vec<Task>,
    #[serde(default)]
    pub trash: Vec<Trashed>,
    /// Round 15 — event templates (`crate::templates`), always written. None: the document
    /// was written by an app that doesn't know templates (a merge then keeps this device's).
    #[serde(default, deserialize_with = "crate::templates::lenient_opt")]
    pub templates: Option<Vec<crate::templates::Template>>,
}

fn doc_v() -> u32 {
    DOC_V
}

impl Default for Doc {
    fn default() -> Self {
        Doc { v: DOC_V, next_id: 1, calendars: vec![], events: vec![], tasks: vec![], trash: vec![], templates: None }
    }
}

/// Calendars whose events each device makes or reads itself.
fn local_only_calendars(d: &Data) -> HashSet<Id> {
    d.calendars.iter().filter(|c| crate::holiday_cal::is_holidays(c) || c.is_subscribed()).map(|c| c.id).collect()
}

/// A subscribed calendar without this device's refresh state (when it was last read).
fn without_feed_state(mut c: Calendar) -> Calendar {
    if let Some(s) = c.subscription.as_mut() {
        s.refreshed = None;
        s.tried = None;
        s.error = None;
        s.fails = 0;
    }
    c
}

impl Doc {
    /// The synced part of the data (sorted, so equal content compares equal).
    pub fn from_data(d: &Data) -> Doc {
        let local = local_only_calendars(d);
        let mut doc = Doc {
            v: DOC_V,
            next_id: d.next_id,
            calendars: d.calendars.iter().filter(|c| !crate::holiday_cal::is_holidays(c)).cloned().map(without_feed_state).collect(),
            events: d.events.iter().filter(|e| !local.contains(&e.calendar)).cloned().collect(),
            tasks: d.tasks.clone(),
            trash: d.trash.iter().filter(|t| !local.contains(&t.event.calendar)).cloned().collect(),
            templates: Some(d.templates.clone()),
        };
        doc.canonicalize();
        doc
    }

    /// Everything in id order.
    fn canonicalize(&mut self) {
        self.v = DOC_V;
        self.calendars.sort_by_key(|c| c.id);
        self.events.sort_by_key(|e| e.id);
        self.tasks.sort_by_key(|t| t.id);
        self.trash.sort_by_key(|t| (t.event.id, t.deleted));
    }

    /// The highest id anything uses.
    fn max_id(&self) -> Id {
        self.calendars
            .iter()
            .map(|c| c.id)
            .chain(self.events.iter().map(|e| e.id))
            .chain(self.tasks.iter().map(|t| t.id))
            .max()
            .unwrap_or(0)
    }

    /// Without the untouched example events and tasks of a first run.
    pub fn without_starter(mut self, marks: &[(Id, u64)]) -> Doc {
        if marks.is_empty() {
            return self;
        }
        let m: HashSet<(Id, u64)> = marks.iter().copied().collect();
        self.events.retain(|e| !m.contains(&(e.id, fingerprint(e))));
        self.tasks.retain(|t| !m.contains(&(t.id, fingerprint(t))));
        self
    }
}

/// Fingerprints of the example events and tasks a first run starts with (see
/// [`Doc::without_starter`]). An item the user changed no longer matches its mark.
#[cfg_attr(not(test), allow(dead_code))] // the examples are only built in tests now
pub fn starter_marks(d: &Data) -> Vec<(Id, u64)> {
    d.events.iter().map(|e| (e.id, fingerprint(e))).chain(d.tasks.iter().map(|t| (t.id, fingerprint(t)))).collect()
}

/// Is there nothing of the user's own on this device yet (only the examples)?
pub fn only_starter(d: &Data) -> bool {
    let doc = Doc::from_data(d).without_starter(&d.settings.starter);
    doc.events.is_empty() && doc.tasks.is_empty() && doc.calendars.iter().all(|c| c.kind.is_some() && c.name.is_empty())
}

/// What "Erase all data" leaves on this device: no calendar content, this device's settings
/// — but never sync (the UI turns it off first: synced, the empty calendar would erase every
/// paired device) — and ids that carry on above the old ones (undo and the other devices
/// still know those).
pub fn erased(d: &Data) -> Data {
    let mut fresh = Data { settings: d.settings.clone(), next_id: d.next_id, ..Data::default() };
    fresh.settings.sync = None;
    fresh.settings.starter.clear();
    fresh.migrate(&HashMap::new());
    fresh
}

// ---------- merging ----------

/// Ids that a merge gave to local items (they collided with the other device's).
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Renames {
    pub calendars: HashMap<Id, Id>,
    pub events: HashMap<Id, Id>,
    pub tasks: HashMap<Id, Id>,
}

impl Renames {
    pub fn is_empty(&self) -> bool {
        self.calendars.is_empty() && self.events.is_empty() && self.tasks.is_empty()
    }
}

/// The result of a merge.
#[derive(Clone, PartialEq, Debug)]
pub struct Merged {
    pub doc: Doc,
    pub renamed: Renames,
}

/// Where a merged item came from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Side {
    /// The relay's copy (or both sides agree).
    Remote,
    /// This device's change to an item both knew.
    Local,
    /// Made on this device since the last sync: its id may need to change.
    LocalNew,
}

/// Three-way merge of one list by key.
fn merge_list<T: Clone + PartialEq, K: Hash + Eq + Ord + Copy>(base: &[T], local: &[T], remote: &[T], key: impl Fn(&T) -> K) -> Vec<(T, Side)> {
    let index = |v: &[T]| v.iter().map(|x| (key(x), x.clone())).collect::<HashMap<K, T>>();
    let (b, l, r) = (index(base), index(local), index(remote));
    let mut keys: Vec<K> = b.keys().chain(l.keys()).chain(r.keys()).copied().collect();
    keys.sort_unstable();
    keys.dedup();
    let mut out = Vec::with_capacity(keys.len());
    for k in keys {
        match (b.get(&k), l.get(&k), r.get(&k)) {
            (_, Some(lv), Some(rv)) if lv == rv => out.push((rv.clone(), Side::Remote)),
            (Some(bv), Some(lv), Some(rv)) => {
                // Changed here only → ours; anything else (theirs only, or both) → theirs.
                if rv == bv {
                    out.push((lv.clone(), Side::Local));
                } else {
                    out.push((rv.clone(), Side::Remote));
                }
            }
            // Deleted here: gone, unless the other device changed it since.
            (Some(bv), None, Some(rv)) => {
                if rv != bv {
                    out.push((rv.clone(), Side::Remote));
                }
            }
            // Deleted there: gone, unless changed here since.
            (Some(bv), Some(lv), None) => {
                if lv != bv {
                    out.push((lv.clone(), Side::Local));
                }
            }
            (Some(_), None, None) | (None, None, None) => {}
            (None, Some(lv), None) => out.push((lv.clone(), Side::LocalNew)),
            (None, None, Some(rv)) => out.push((rv.clone(), Side::Remote)),
            // Made on both devices under the same id: both stay, ours gets a new id.
            (None, Some(lv), Some(rv)) => {
                out.push((rv.clone(), Side::Remote));
                out.push((lv.clone(), Side::LocalNew));
            }
        }
    }
    out
}

/// Hands out ids above everything used.
struct Ids {
    next: Id,
    used: HashSet<Id>,
}

impl Ids {
    fn fresh(&mut self) -> Id {
        while self.used.contains(&self.next) {
            self.next += 1;
        }
        let id = self.next;
        self.used.insert(id);
        self.next += 1;
        id
    }
    /// `id` if it is still free (and now taken), else a fresh one.
    fn keep_or_fresh(&mut self, id: Id) -> Id {
        if self.used.insert(id) {
            id
        } else {
            self.fresh()
        }
    }
}

/// Merge this device's data (`local`) with the relay's (`remote`), given what both last
/// agreed on (`base`; None = this device's first sync, see [`join`]). `now` dates events that
/// lost their calendar when they go to "Recently deleted". Pure.
pub fn merge(base: Option<&Doc>, local: &Doc, remote: &Doc, now: NaiveDateTime) -> Merged {
    let Some(base) = base else { return join(local, remote, now) };
    let cals = merge_list(&base.calendars, &local.calendars, &remote.calendars, |c| c.id);
    let events = merge_list(&base.events, &local.events, &remote.events, |e| e.id);
    let tasks = merge_list(&base.tasks, &local.tasks, &remote.tasks, |t| t.id);
    let trash = merge_list(&base.trash, &local.trash, &remote.trash, |t| (t.event.id, t.deleted));

    // Ids that stay as they are; new local items move out of their way.
    let stable: HashSet<Id> = cals
        .iter()
        .filter(|x| x.1 != Side::LocalNew)
        .map(|x| x.0.id)
        .chain(events.iter().filter(|x| x.1 != Side::LocalNew).map(|x| x.0.id))
        .chain(tasks.iter().filter(|x| x.1 != Side::LocalNew).map(|x| x.0.id))
        .collect();
    let top = [base.next_id, local.next_id, remote.next_id, base.max_id() + 1, local.max_id() + 1, remote.max_id() + 1].into_iter().max().unwrap_or(1);
    let mut ids = Ids { next: top, used: stable };
    let mut renamed = Renames::default();
    let mut renumber = |v: &mut Vec<(Id, Side)>, map: &mut HashMap<Id, Id>| {
        for (id, side) in v.iter_mut() {
            if *side == Side::LocalNew {
                let new = ids.keep_or_fresh(*id);
                if new != *id {
                    map.insert(*id, new);
                    *id = new;
                }
            }
        }
    };
    // Calendars first, then tasks, then events (which refer to both).
    let mut cal_ids: Vec<(Id, Side)> = cals.iter().map(|(c, s)| (c.id, *s)).collect();
    renumber(&mut cal_ids, &mut renamed.calendars);
    let mut task_ids: Vec<(Id, Side)> = tasks.iter().map(|(t, s)| (t.id, *s)).collect();
    renumber(&mut task_ids, &mut renamed.tasks);
    let mut ev_ids: Vec<(Id, Side)> = events.iter().map(|(e, s)| (e.id, *s)).collect();
    renumber(&mut ev_ids, &mut renamed.events);

    let ours = |s: Side| s != Side::Remote;
    let mut doc = Doc {
        v: DOC_V,
        next_id: top,
        calendars: cals.into_iter().zip(cal_ids).map(|((mut c, _), (id, _))| { c.id = id; c }).collect(),
        tasks: tasks.into_iter().zip(task_ids).map(|((mut t, _), (id, _))| { t.id = id; t }).collect(),
        events: events
            .into_iter()
            .zip(ev_ids)
            .map(|((mut e, side), (id, _))| {
                e.id = id;
                // Our items refer to our calendars / tasks, wherever those moved.
                if ours(side) {
                    if let Some(c) = renamed.calendars.get(&e.calendar) {
                        e.calendar = *c;
                    }
                    if let Some(t) = e.task.and_then(|t| renamed.tasks.get(&t)) {
                        e.task = Some(*t);
                    }
                }
                e
            })
            .collect(),
        trash: trash
            .into_iter()
            .map(|(mut t, side)| {
                if ours(side) {
                    if let Some(c) = renamed.calendars.get(&t.event.calendar) {
                        t.event.calendar = *c;
                    }
                }
                t
            })
            .collect(),
        // Round 15 — templates: ours follow our calendars, wherever those moved.
        templates: crate::templates::merge_opt(base.templates.as_deref(), local.templates.as_deref(), remote.templates.as_deref(), |c| {
            renamed.calendars.get(&c).copied().unwrap_or(c)
        }),
    };
    tidy(&mut doc, now);
    doc.next_id = doc.next_id.max(ids.next).max(doc.max_id() + 1);
    Merged { doc, renamed }
}

/// Are these the same calendar on two devices that never synced? Built-in ones by kind,
/// subscriptions by link, shared copies by the sender's id, your own by name.
fn same_calendar(a: &Calendar, b: &Calendar) -> bool {
    if a == b {
        return true;
    }
    let own = |c: &Calendar| !c.other && !c.read_only && !c.is_subscribed();
    if own(a) && own(b) {
        return match (a.kind, b.kind) {
            (Some(x), Some(y)) => x == y,
            (None, None) => {
                let n = |c: &Calendar| c.name.trim().to_lowercase();
                !n(a).is_empty() && n(a) == n(b)
            }
            _ => false,
        };
    }
    if let (Some(x), Some(y)) = (&a.subscription, &b.subscription) {
        return crate::subscribe::feed_key(&x.url) == crate::subscribe::feed_key(&y.url);
    }
    a.source.is_some() && a.source == b.source && !a.is_subscribed() && !b.is_subscribed()
}

/// What makes two events "the same" across devices that never synced (e.g. one .ics file
/// imported on both).
fn event_key(e: &Event) -> (String, NaiveDateTime, NaiveDateTime, bool, Id, crate::model::Repeat) {
    (e.title.trim().to_string(), e.start, e.end, e.all_day, e.calendar, e.repeat)
}

/// The first sync of a device into a box that already has a calendar: everything of both,
/// the relay's copy first; this device's items keep their ids where those are free.
pub fn join(local: &Doc, remote: &Doc, now: NaiveDateTime) -> Merged {
    let mut doc = remote.clone();
    let used: HashSet<Id> = remote.calendars.iter().map(|c| c.id).chain(remote.events.iter().map(|e| e.id)).chain(remote.tasks.iter().map(|t| t.id)).collect();
    let top = [local.next_id, remote.next_id, local.max_id() + 1, remote.max_id() + 1].into_iter().max().unwrap_or(1);
    let mut ids = Ids { next: top, used };
    let mut renamed = Renames::default();

    // Calendars: the same one on both → theirs (with their id).
    let mut cal_map: HashMap<Id, Id> = HashMap::new();
    let mut matched: HashSet<Id> = HashSet::new();
    for c in &local.calendars {
        if let Some(r) = remote.calendars.iter().find(|r| !matched.contains(&r.id) && same_calendar(c, r)) {
            matched.insert(r.id);
            cal_map.insert(c.id, r.id);
            continue;
        }
        let id = ids.keep_or_fresh(c.id);
        cal_map.insert(c.id, id);
        doc.calendars.push(Calendar { id, ..c.clone() });
    }
    // Tasks: the same title made at the same moment is the same task.
    let mut task_map: HashMap<Id, Id> = HashMap::new();
    for t in &local.tasks {
        if let Some(r) = remote.tasks.iter().find(|r| *r == t || (r.title.trim() == t.title.trim() && r.created == t.created)) {
            task_map.insert(t.id, r.id);
            continue;
        }
        let id = ids.keep_or_fresh(t.id);
        task_map.insert(t.id, id);
        doc.tasks.push(Task { id, ..t.clone() });
    }
    let keys: HashSet<_> = remote.events.iter().map(event_key).collect();
    // Deleted there and unchanged here (a device that left the box joins it again without the
    // base): it stays deleted. Changed here since, it stays (an edit beats a delete).
    let deleted: HashMap<Id, Vec<&Event>> = remote.trash.iter().fold(HashMap::new(), |mut m, t| {
        m.entry(t.event.id).or_default().push(&t.event);
        m
    });
    for e in &local.events {
        let mut e = e.clone();
        e.calendar = cal_map.get(&e.calendar).copied().unwrap_or(e.calendar);
        e.task = e.task.map(|t| task_map.get(&t).copied().unwrap_or(t));
        if keys.contains(&event_key(&e)) || deleted.get(&e.id).is_some_and(|v| v.iter().any(|d| **d == e)) {
            continue;
        }
        let id = ids.keep_or_fresh(e.id);
        if id != e.id {
            renamed.events.insert(e.id, id);
            e.id = id;
        }
        doc.events.push(e);
    }
    let seen: HashSet<(Id, NaiveDateTime)> = remote.trash.iter().map(|t| (t.event.id, t.deleted)).collect();
    for t in &local.trash {
        if seen.contains(&(t.event.id, t.deleted)) {
            continue;
        }
        let mut t = t.clone();
        t.event.calendar = cal_map.get(&t.event.calendar).copied().unwrap_or(t.event.calendar);
        doc.trash.push(t);
    }
    // Round 15 — templates: both sides' (ours follow our calendars to their ids here).
    doc.templates = crate::templates::merge_opt(None, local.templates.as_deref(), remote.templates.as_deref(), |c| cal_map.get(&c).copied().unwrap_or(c));
    renamed.calendars = cal_map.into_iter().filter(|(a, b)| a != b).collect();
    renamed.tasks = task_map.into_iter().filter(|(a, b)| a != b).collect();
    doc.next_id = top;
    tidy(&mut doc, now);
    doc.next_id = doc.next_id.max(ids.next).max(doc.max_id() + 1);
    Merged { doc, renamed }
}

/// Keep a merged document consistent: events whose calendar is gone go to "Recently
/// deleted", links to deleted tasks are dropped, a deleted entry of a living event is
/// forgotten.
fn tidy(doc: &mut Doc, now: NaiveDateTime) {
    let cals: HashSet<Id> = doc.calendars.iter().map(|c| c.id).collect();
    let tasks: HashSet<Id> = doc.tasks.iter().map(|t| t.id).collect();
    let mut trashed: HashSet<Id> = doc.trash.iter().map(|t| t.event.id).collect();
    let mut orphans = vec![];
    doc.events.retain(|e| {
        if cals.contains(&e.calendar) {
            return true;
        }
        if trashed.insert(e.id) && !e.title.trim().is_empty() {
            orphans.push(Trashed { event: e.clone(), deleted: now });
        }
        false
    });
    doc.trash.extend(orphans);
    for e in doc.events.iter_mut() {
        if e.task.is_some_and(|t| !tasks.contains(&t)) {
            e.task = None;
        }
    }
    let live: HashSet<Id> = doc.events.iter().map(|e| e.id).collect();
    doc.trash.retain(|t| !live.contains(&t.event.id));
    let mut seen = HashSet::new();
    doc.trash.retain(|t| seen.insert((t.event.id, t.deleted)));
    doc.canonicalize();
}

/// Did something you would see change from `a` to `b`: an event in a calendar shown here, a
/// calendar, or a task while the to-do list is on? Ids handed out, "Recently deleted" and
/// events of hidden calendars don't count (for the "update arrived" sound).
pub fn visible_change(a: &Doc, b: &Doc, hidden: &[Id], tasks: bool) -> bool {
    fn sorted<'a, T>(it: impl Iterator<Item = &'a T>, id: impl Fn(&T) -> Id) -> Vec<&'a T> {
        let mut v: Vec<&T> = it.collect();
        v.sort_by_key(|x| id(x));
        v
    }
    fn shown<'a>(d: &'a Doc, hidden: &[Id]) -> Vec<&'a Event> {
        sorted(d.events.iter().filter(|e| !hidden.contains(&e.calendar)), |e: &Event| e.id)
    }
    shown(a, hidden) != shown(b, hidden)
        || sorted(a.calendars.iter(), |c: &Calendar| c.id) != sorted(b.calendars.iter(), |c: &Calendar| c.id)
        || (tasks && sorted(a.tasks.iter(), |t: &Task| t.id) != sorted(b.tasks.iter(), |t: &Task| t.id))
}

/// Put a merged document into this device's data: its synced part is replaced, its own
/// holidays calendar and feed events stay (moved to new ids if the merge took theirs), as do
/// its settings — hidden calendars and the project in focus follow renamed calendars.
pub fn apply(d: &mut Data, m: &Merged) {
    let rename_cal = |id: Id| m.renamed.calendars.get(&id).copied().unwrap_or(id);
    // What stays from this device.
    let holidays: Vec<Calendar> = d.calendars.iter().filter(|c| crate::holiday_cal::is_holidays(c)).cloned().collect();
    // Subscribed calendars: (id in the merged doc, link) → this device's refresh state.
    let feeds: HashMap<Id, (String, crate::model::Subscription)> =
        d.calendars.iter().filter_map(|c| c.subscription.clone().map(|s| (rename_cal(c.id), (s.url.clone(), s)))).collect();
    let still_followed = |id: Id| m.doc.calendars.iter().any(|c| c.id == id && c.subscription.as_ref().is_some_and(|s| feeds.get(&id).is_some_and(|f| f.0 == s.url)));
    let holiday_ids: HashSet<Id> = holidays.iter().map(|c| c.id).collect();
    let mut kept_events: Vec<Event> = d
        .events
        .iter()
        .filter_map(|e| {
            if holiday_ids.contains(&e.calendar) {
                return Some(e.clone());
            }
            let sub = d.calendar(e.calendar).is_some_and(|c| c.is_subscribed());
            let id = rename_cal(e.calendar);
            (sub && still_followed(id)).then(|| Event { calendar: id, ..e.clone() })
        })
        .collect();

    // Ids of the merged document are fixed; this device's own extras move if they collide.
    let used: HashSet<Id> = m.doc.calendars.iter().map(|c| c.id).chain(m.doc.events.iter().map(|e| e.id)).chain(m.doc.tasks.iter().map(|t| t.id)).collect();
    let top = d.next_id.max(m.doc.next_id).max(m.doc.max_id() + 1);
    let mut ids = Ids { next: top, used };
    let mut cal_moves: HashMap<Id, Id> = HashMap::new();
    let mut holidays = holidays;
    for c in holidays.iter_mut() {
        let new = ids.keep_or_fresh(c.id);
        if new != c.id {
            cal_moves.insert(c.id, new);
            c.id = new;
        }
    }
    for e in kept_events.iter_mut() {
        if let Some(c) = cal_moves.get(&e.calendar) {
            e.calendar = *c;
        }
        e.id = ids.keep_or_fresh(e.id);
    }

    let mut calendars = m.doc.calendars.clone();
    for c in calendars.iter_mut() {
        if let (Some(s), Some((url, state))) = (c.subscription.as_mut(), feeds.get(&c.id)) {
            if *url == s.url {
                s.refreshed = state.refreshed;
                s.tried = state.tried;
                s.error = state.error.clone();
                s.fails = state.fails;
            }
        }
    }
    calendars.extend(holidays);
    d.calendars = calendars;
    let mut events = m.doc.events.clone();
    events.extend(kept_events);
    d.events = events;
    d.tasks = m.doc.tasks.clone();
    d.trash = m.doc.trash.clone();
    if let Some(t) = &m.doc.templates {
        d.templates = t.clone();
    }
    d.next_id = d.next_id.max(ids.next).max(m.doc.next_id);

    // Settings refer to calendars by id.
    let renamed = |id: Id| cal_moves.get(&id).copied().unwrap_or_else(|| rename_cal(id));
    let s = &mut d.settings;
    s.hidden_calendars = s.hidden_calendars.iter().map(|h| renamed(*h)).collect();
    s.focus_calendar = s.focus_calendar.map(renamed);
    let subscribed: Vec<Id> = d.calendars.iter().filter(|c| c.is_subscribed()).map(|c| c.id).collect();
    for id in subscribed {
        crate::subscribe::apply_reminders(d, id);
    }
    // Calendars must exist, hidden / focus only name existing ones.
    d.migrate(&HashMap::new());
}

// ---------- the base: what both sides last agreed on ----------

/// The relay's version this device last saw (its ETag) and what it held.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Base {
    pub etag: String,
    pub doc: Doc,
}

const BASE_PREFIX: &str = "z1.";

/// The base as stored on this device: compressed (it is a second copy of the calendar, and
/// the browser's storage is small).
fn pack_base(b: &Base) -> Option<String> {
    let json = serde_json::to_vec(b).ok()?;
    Some(format!("{BASE_PREFIX}{}", b64url(&miniz_oxide::deflate::compress_to_vec(&json, 6))))
}

fn unpack_base(s: &str) -> Option<Base> {
    let packed = b64url_decode(s.strip_prefix(BASE_PREFIX)?)?;
    let json = miniz_oxide::inflate::decompress_to_vec_with_limit(&packed, MAX_JSON).ok()?;
    let mut b: Base = serde_json::from_slice(&json).ok()?;
    b.doc.canonicalize();
    Some(b)
}

/// The base kept while sync is off, with the box it belongs to (`at`: the box's address on
/// its relay, see `run::box_at`).
fn pack_kept(at: &str, b: &Base) -> Option<String> {
    Some(format!("{at}\n{}", pack_base(b)?))
}

/// The kept base, if it belongs to the box at `at`. Only its calendar counts: the relay's
/// version may have changed meanwhile (or the box been made again), so its ETag is dropped and
/// the first round downloads in full.
fn unpack_kept(s: &str, at: &str) -> Option<Base> {
    let (key, packed) = s.split_once('\n')?;
    if key != at {
        return None;
    }
    let mut b = unpack_base(packed)?;
    b.etag.clear();
    Some(b)
}

/// The base as this device holds it. Merges always start from the newest version both sides
/// agreed on (kept in memory); storage gets it only once the calendar it goes with has been
/// saved: a stored base newer than the stored calendar would read, after a crash, as changes
/// this device undid. When the calendar can't be saved (storage full or blocked), merging
/// still goes on from the newest base: from an older one, what was deleted since would come
/// back (and edits would be doubled). Storage catches up after the next save that works.
///
/// Every new start (sync turned on, joined, turned off) is a new session: a round that began
/// before can't set the base any more, also when the new setup has the same code.
#[derive(Debug, Default)]
struct BaseSlot {
    /// None = not read from storage yet, Some(None) = there is none.
    base: Option<Option<Base>>,
    /// Storage still has an older base (or none) than `base`.
    unstored: bool,
    session: u64,
}

impl BaseSlot {
    /// The base merges start from (`load` reads storage's copy the first time).
    fn get(&mut self, load: impl FnOnce() -> Option<Base>) -> Option<Base> {
        self.base.get_or_insert_with(load).clone()
    }

    fn current(&self) -> Option<&Base> {
        self.base.as_ref().and_then(Option::as_ref)
    }

    fn session(&self) -> u64 {
        self.session
    }

    /// A new start: no base (the caller removes storage's copy), and rounds of the old
    /// session notice.
    fn restart(&mut self) {
        self.base = Some(None);
        self.unstored = false;
        self.session += 1;
    }

    /// Back in a box this device left (sync turned off, then joined again with the same code):
    /// merges go on from `b`, what both sides last agreed on then. Storage may get it at once
    /// ([`Self::to_store`]): the calendar has moved on from it by this device's own changes only.
    fn resume(&mut self, b: Base) {
        self.base = Some(Some(b));
        self.unstored = true;
    }

    /// The round of `session` found that both sides agree on `b`. True when storage is behind:
    /// save the calendar, then write [`Self::to_store`].
    fn agree(&mut self, session: u64, b: Base) -> bool {
        if session != self.session || b.etag.is_empty() {
            return false;
        }
        if self.current() != Some(&b) {
            self.base = Some(Some(b));
            self.unstored = true;
        }
        self.unstored
    }

    /// What storage should get now that the calendar has been saved (None: it is up to date).
    fn to_store(&self) -> Option<&Base> {
        self.current().filter(|_| self.unstored)
    }

    /// Storage has [`Self::to_store`] now.
    fn stored(&mut self) {
        self.unstored = false;
    }
}

// ---------- talking to the relay ----------

/// An HTTP answer: status (0 = no answer), ETag, body (only read for 200).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Reply {
    pub status: u16,
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub body: String,
    /// "timeout" / "network" when there was no answer.
    #[serde(default)]
    pub err: Option<String>,
}

/// Seconds a request may take.
const TIMEOUT_SECS: u32 = 30;

/// One request to the relay: fetch() in the browser, curl on desktop.
async fn http(method: &'static str, url: String, headers: Vec<(String, String)>, body: Option<String>) -> Result<Reply, SyncError> {
    #[cfg(target_arch = "wasm32")]
    let reply = {
        let mut ev = dioxus::prelude::document::eval(FETCH_JS);
        ev.send((method, url, headers.into_iter().collect::<HashMap<_, _>>(), body, TIMEOUT_SECS)).map_err(|_| SyncError::Network)?;
        ev.recv::<Reply>().await.map_err(|_| SyncError::Network)?
    };
    #[cfg(not(target_arch = "wasm32"))]
    let reply = {
        let (tx, rx) = tokio::sync::oneshot::channel();
        std::thread::Builder::new()
            .name("mono-sync".into())
            .spawn(move || {
                let _ = tx.send(curl(method, &url, &headers, body.as_deref()));
            })
            .map_err(|_| SyncError::Network)?;
        rx.await.map_err(|_| SyncError::Network)??
    };
    match (reply.status, reply.err.as_deref()) {
        (0, Some("timeout")) => Err(SyncError::Timeout),
        (0, _) => Err(SyncError::Network),
        _ => Ok(Reply { etag: reply.etag.as_deref().and_then(strong_etag), ..reply }),
    }
}

/// An ETag as the relay made it. A CDN that compresses the answer on the way (Cloudflare does
/// by default) weakens it to `W/"…"`; the relay only ever makes strong ones from the content,
/// so `W/` says nothing about the box — kept as is, the next If-Match would never match.
fn strong_etag(e: &str) -> Option<String> {
    let e = e.trim();
    let e = e.strip_prefix("W/").or_else(|| e.strip_prefix("w/")).unwrap_or(e).trim();
    (!e.is_empty()).then(|| e.to_string())
}

#[cfg(target_arch = "wasm32")]
const FETCH_JS: &str = r#"
const [method, url, headers, body, secs] = await dioxus.recv();
const ctl = new AbortController();
const timer = setTimeout(() => ctl.abort(), secs * 1000);
try {
  const opts = { method, headers, cache: 'no-store', credentials: 'omit', referrerPolicy: 'no-referrer', signal: ctl.signal };
  if (body !== null && body !== undefined) opts.body = body;
  const res = await fetch(url, opts);
  const text = res.status === 200 ? await res.text() : '';
  dioxus.send({ status: res.status, etag: res.headers.get('ETag'), body: text });
} catch (e) {
  dioxus.send({ status: 0, err: (e && e.name === 'AbortError') ? 'timeout' : 'network' });
} finally {
  clearTimeout(timer);
}
"#;

/// A request with the system's curl (blocking: run it off the UI thread). Its settings —
/// with the write token — go through stdin, so they never show in the process list; the
/// body (ciphertext) goes through a temporary file.
#[cfg(not(target_arch = "wasm32"))]
fn curl(method: &str, url: &str, headers: &[(String, String)], body: Option<&str>) -> Result<Reply, SyncError> {
    use std::io::{Read, Write};
    use std::process::Stdio;
    let quote = |s: &str| format!("\"{}\"", s.replace(['\r', '\n'], "").replace('\\', "\\\\").replace('"', "\\\""));
    let mut cfg = format!("url = {}\nrequest = {}\n", quote(url), quote(method));
    for (k, v) in headers {
        cfg.push_str(&format!("header = {}\n", quote(&format!("{k}: {v}"))));
    }
    // No "Expect: 100-continue" round trip before big uploads.
    cfg.push_str("header = \"Expect:\"\n");
    let tmp = body.map(|b| {
        let p = std::env::temp_dir().join(format!("mono-sync-{}-{:x}.txt", std::process::id(), crate::platform::random_u64()));
        (std::fs::write(&p, b).is_ok(), p)
    });
    if let Some((ok, p)) = &tmp {
        if !ok {
            return Err(SyncError::Network);
        }
        cfg.push_str(&format!("data-binary = {}\n", quote(&format!("@{}", p.display()))));
    }
    let cleanup = |tmp: &Option<(bool, std::path::PathBuf)>| {
        if let Some((_, p)) = tmp {
            let _ = std::fs::remove_file(p);
        }
    };
    let mut cmd = crate::platform::curl();
    // -q first: the user's ~/.curlrc stays out of it (it could add output that breaks `-i`).
    cmd.args(["-q", "-sS", "-i", "--proto", "=http,https", "--max-time", &TIMEOUT_SECS.to_string(), "-A", "Mono calendar", "-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let Ok(mut child) = cmd.spawn() else {
        cleanup(&tmp);
        return Err(SyncError::Network);
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(cfg.as_bytes());
    }
    let mut out = Vec::new();
    if let Some(o) = child.stdout.take() {
        let _ = o.take(MAX_BODY as u64 * 2).read_to_end(&mut out);
    }
    let status = child.wait();
    cleanup(&tmp);
    let status = status.map_err(|_| SyncError::Network)?;
    if !status.success() {
        return Ok(Reply { status: 0, err: Some(if status.code() == Some(28) { "timeout" } else { "network" }.into()), ..Default::default() });
    }
    parse_http(&out).ok_or(SyncError::Relay)
}

/// Status, ETag and body from `curl -i` output (skipping "100 Continue" and proxy
/// "Connection established" blocks).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn parse_http(raw: &[u8]) -> Option<Reply> {
    let mut rest = raw;
    loop {
        let (head, body) = match rest.windows(4).position(|w| w == b"\r\n\r\n") {
            Some(i) => (&rest[..i], &rest[i + 4..]),
            None => match rest.windows(2).position(|w| w == b"\n\n") {
                Some(i) => (&rest[..i], &rest[i + 2..]),
                None => (rest, &rest[rest.len()..]),
            },
        };
        let text = String::from_utf8_lossy(head);
        let mut lines = text.lines();
        let first = lines.next()?;
        let mut parts = first.split_whitespace();
        if !parts.next()?.starts_with("HTTP/") {
            return None;
        }
        let status: u16 = parts.next()?.parse().ok()?;
        let interim = (100..200).contains(&status) || first.to_ascii_lowercase().contains("connection established");
        if interim && body.starts_with(b"HTTP/") {
            rest = body;
            continue;
        }
        let etag = lines.filter_map(|l| l.split_once(':')).find(|(k, _)| k.trim().eq_ignore_ascii_case("etag")).map(|(_, v)| v.trim().to_string());
        return Some(Reply { status, etag, body: String::from_utf8_lossy(body).into_owned(), err: None });
    }
}

// ---------- in the app ----------

mod run {
    use std::cell::{Cell, RefCell};

    use dioxus::prelude::*;

    use super::*;
    use crate::state::App;

    /// How syncing is going on this device (not part of the data: it changes every minute and
    /// shouldn't rewrite the calendar or redraw the app).
    #[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
    pub struct Status {
        #[serde(skip)]
        pub busy: bool,
        /// The last successful sync (UTC).
        #[serde(default)]
        pub last_ok: Option<NaiveDateTime>,
        /// Why the last attempt failed, as a [`SyncError::code`].
        #[serde(default)]
        pub error: Option<String>,
    }

    pub static STATUS: GlobalSignal<Status> = Signal::global(Status::default);

    thread_local! {
        static RUNNING: Cell<bool> = const { Cell::new(false) };
        static AGAIN: Cell<bool> = const { Cell::new(false) };
        /// When the last sync started (steady clock, ms).
        static LAST_TRY: Cell<f64> = const { Cell::new(f64::NEG_INFINITY) };
        static CHANGE_GEN: Cell<u64> = const { Cell::new(0) };
        /// Rounds in a row that ended with every upload refused (412).
        static CONFLICTS: Cell<u32> = const { Cell::new(0) };
        /// The base, and whether storage has it yet (see [`BaseSlot`]).
        static BASE: RefCell<BaseSlot> = RefCell::new(BaseSlot::default());
        /// When the status was last written to storage, and what was written.
        static STATUS_SAVED: Cell<f64> = const { Cell::new(f64::NEG_INFINITY) };
        static SAVED: RefCell<Status> = RefCell::new(Status::default());
    }

    const BASE_KEY: &str = "sync.base";
    const STATUS_KEY: &str = "sync.status";
    /// The base of the box this device left last (see [`turn_off`]).
    const KEPT_KEY: &str = "sync.kept";

    /// Where this device's box is: its relay and id (as in [`sync_once`]).
    fn box_at(s: &crate::model::Settings) -> Option<String> {
        let secret = secret_bytes(&s.sync.as_ref()?.secret)?;
        Some(format!("{}/v1/box/{}", relay_of(s).ok()?, Keys::from_secret(&secret).box_id))
    }

    /// The base that goes with the calendar as saved: the newest one once the calendar is in
    /// storage (saved here if it is behind), else storage's own copy.
    fn saved_base(app: App) -> Option<Base> {
        let newest = base();
        let behind = BASE.with(|b| b.borrow().to_store().is_some());
        if !behind || crate::platform::save(&app.data.peek()) {
            newest
        } else {
            crate::platform::load_side(BASE_KEY).and_then(|s| unpack_base(&s))
        }
    }

    /// Forget the base kept from a box this device left. When the calendar is erased or
    /// replaced (a backup restored): merged from that base, every item missing here would read
    /// as deleted on this device, and be deleted on every paired device.
    pub fn forget_kept() {
        crate::platform::remove_side(KEPT_KEY);
    }

    fn base() -> Option<Base> {
        BASE.with(|b| b.borrow_mut().get(|| crate::platform::load_side(BASE_KEY).and_then(|s| unpack_base(&s))))
    }

    fn current_session() -> u64 {
        BASE.with(|b| b.borrow().session())
    }

    /// A new start (sync turned on, joined, turned off): no base, here or in storage, and a
    /// round still running for the old setup can't bring its base back.
    fn forget_base() {
        BASE.with(|b| b.borrow_mut().restart());
        crate::platform::remove_side(BASE_KEY);
    }

    /// Write the base to storage if storage is behind. Only right after the calendar was saved:
    /// the saved calendar holds everything merged under that base.
    fn store_base() {
        let Some(packed) = BASE.with(|b| b.borrow().to_store().map(pack_base)) else { return };
        let done = match packed {
            Some(s) => crate::platform::save_side(BASE_KEY, &s),
            None => {
                crate::platform::remove_side(BASE_KEY);
                true
            }
        };
        if done {
            BASE.with(|b| b.borrow_mut().stored());
        }
    }

    /// The calendar was just written to storage: the base that goes with it can follow (it
    /// waits there when the calendar couldn't be saved before).
    pub fn calendar_saved() {
        store_base();
    }

    fn set_status(f: impl FnOnce(&mut Status)) {
        let mut s = STATUS.peek().clone();
        f(&mut s);
        if *STATUS.peek() != s {
            *STATUS.write() = s.clone();
        }
        // On disk at most every five minutes, or at once when an error comes or goes or the
        // first sync succeeded (it is only for "last synced …" after a restart).
        let now = crate::platform::mono_ms();
        let flip = SAVED.with(|o| {
            let o = o.borrow();
            o.error != s.error || o.last_ok.is_some() != s.last_ok.is_some()
        });
        if !s.busy && (flip || now - STATUS_SAVED.with(Cell::get) > 300_000.0) {
            save_status(&s);
        }
    }

    fn save_status(s: &Status) {
        STATUS_SAVED.with(|c| c.set(crate::platform::mono_ms()));
        SAVED.with(|o| *o.borrow_mut() = s.clone());
        if let Ok(j) = serde_json::to_string(s) {
            let _ = crate::platform::save_side(STATUS_KEY, &j);
        }
    }

    /// A new start (sync turned on, joined, turned off): no status yet.
    fn reset_status() {
        CONFLICTS.with(|c| c.set(0));
        *STATUS.write() = Status::default();
        SAVED.with(|o| *o.borrow_mut() = Status::default());
        STATUS_SAVED.with(|c| c.set(f64::NEG_INFINITY));
        crate::platform::remove_side(STATUS_KEY);
    }

    fn enabled(app: App) -> bool {
        app.data.peek().settings.sync.is_some()
    }

    /// Start syncing on this device: at start, on focus, from the minute clock (`tick`) and
    /// after changes (`local_changed`). Call once, from the root component.
    pub fn install(app: App) {
        if let Some(s) = crate::platform::load_side(STATUS_KEY).and_then(|j| serde_json::from_str::<Status>(&j).ok()) {
            SAVED.with(|o| *o.borrow_mut() = s.clone());
            *STATUS.write() = Status { busy: false, ..s };
        }
        dioxus::core::spawn_forever(async move {
            crate::platform::sleep_ms(1500).await;
            request(app);
        });
        // Back to the window: catch up (at most every ten seconds).
        dioxus::core::spawn_forever(async move {
            let mut ev = document::eval(
                "const f = () => { if (!document.hidden) dioxus.send(1); };
                 addEventListener('focus', f); document.addEventListener('visibilitychange', f);
                 await new Promise(() => {});",
            );
            while ev.recv::<u8>().await.is_ok() {
                if crate::platform::mono_ms() - LAST_TRY.with(Cell::get) > 10_000.0 {
                    request(app);
                }
            }
        });
        // Opened through a pairing link (`…#sync=…`), at start or later in an open tab.
        #[cfg(target_arch = "wasm32")]
        dioxus::core::spawn_forever(async move {
            let mut ev = document::eval(
                "const f = () => { if (location.hash.indexOf('sync=') >= 0) dioxus.send(location.hash); };
                 f(); addEventListener('hashchange', f);
                 await new Promise(() => {});",
            );
            while let Ok(hash) = ev.recv::<String>().await {
                match parse_invite(&hash) {
                    Some(inv) => offer(app, inv),
                    None => forget_link(),
                }
            }
        });
    }

    /// The minute clock (while the window is visible): sync about once a minute (the clock
    /// ticks as the minute changes; a sync half a minute ago means this one can wait).
    pub fn tick(app: App) {
        if enabled(app) && crate::platform::mono_ms() - LAST_TRY.with(Cell::get) >= 30_000.0 {
            request(app);
        }
    }

    /// The calendar was just saved: sync two seconds later if the synced part changed.
    pub fn local_changed(app: App) {
        if !enabled(app) {
            return;
        }
        let gen = CHANGE_GEN.with(|g| {
            g.set(g.get() + 1);
            g.get()
        });
        // Only the newest of these waiters goes on; the others stop at their next wake-up.
        let stale = move || CHANGE_GEN.with(Cell::get) != gen || !enabled(app);
        dioxus::core::spawn_forever(async move {
            crate::platform::sleep_ms(2000).await;
            // Wait for the editor to close / the drag to end (a few minutes at most).
            for _ in 0..100 {
                if stale() {
                    return;
                }
                if !busy_here(app) {
                    break;
                }
                crate::platform::sleep_ms(3000).await;
            }
            if stale() {
                return;
            }
            let changed = base().is_none_or(|b| b.doc != Doc::from_data(&app.data.peek()));
            if changed {
                request(app);
            }
        });
    }

    /// The user is in the middle of something a sync shouldn't change underneath.
    fn busy_here(app: App) -> bool {
        app.ui.peek().editing || app.drag.peek().is_some()
    }

    /// Sync now (or once more right after the sync that is running).
    pub fn request(app: App) {
        if !enabled(app) {
            return;
        }
        if RUNNING.with(Cell::get) {
            AGAIN.with(|a| a.set(true));
            return;
        }
        RUNNING.with(|r| r.set(true));
        dioxus::core::spawn_forever(async move {
            loop {
                AGAIN.with(|a| a.set(false));
                LAST_TRY.with(|c| c.set(crate::platform::mono_ms()));
                set_status(|s| s.busy = true);
                let result = sync_once(app).await;
                set_status(|s| {
                    s.busy = false;
                    match result {
                        Ok(true) => {
                            s.last_ok = Some(crate::subscribe::utc_now());
                            s.error = None;
                        }
                        // Turned off, or waiting for the editor: nothing to report.
                        Ok(false) => {}
                        Err(e) => s.error = Some(e.code()),
                    }
                });
                if !AGAIN.with(Cell::get) || !enabled(app) {
                    break;
                }
            }
            RUNNING.with(|r| r.set(false));
        });
    }

    /// One round: GET, merge, apply, PUT. Ok(true) = in sync now, Ok(false) = not this time
    /// (turned off meanwhile, or the user is editing).
    async fn sync_once(app: App) -> Result<bool, SyncError> {
        let Some(cfg) = app.data.peek().settings.sync.clone() else { return Ok(false) };
        let relay = relay_of(&app.data.peek().settings)?;
        let secret = secret_bytes(&cfg.secret).ok_or(SyncError::Key)?;
        let keys = Keys::from_secret(&secret);
        let url = format!("{relay}/v1/box/{}", keys.box_id);
        // Sync turned off, turned on, joined again (also with the same code: Reset, then Join)
        // or the relay changed while a request was out: this round is over. What it fetched or
        // uploaded belongs to the old setup, and so does the base it read before the request.
        let session = current_session();
        let still_ours = move || {
            current_session() == session && app.data.peek().settings.sync.as_ref() == Some(&cfg) && relay_of(&app.data.peek().settings).as_deref() == Ok(relay.as_str())
        };
        for _attempt in 0..2 {
            let base = base();
            let mut headers = vec![];
            if let Some(b) = base.as_ref().filter(|b| !b.etag.is_empty()) {
                headers.push(("If-None-Match".to_string(), b.etag.clone()));
            }
            let got = http("GET", url.clone(), headers, None).await;
            if !still_ours() {
                return Ok(false);
            }
            let got = got?;
            let (remote, etag) = match got.status {
                304 => match base.as_ref() {
                    Some(b) => (Some(b.doc.clone()), Some(b.etag.clone())),
                    None => return Err(SyncError::Relay),
                },
                200 => {
                    let etag = got.etag.filter(|e| !e.is_empty()).ok_or(SyncError::Relay)?;
                    (Some(keys.open(&got.body)?), Some(etag))
                }
                404 => (None, None),
                401 | 403 => return Err(SyncError::Denied),
                s => return Err(SyncError::Http(s)),
            };
            // Text being typed is never replaced underneath: try again when the editor closes.
            if busy_here(app) {
                return Ok(false);
            }
            // From here to the upload nothing awaits: the merge sees the calendar as it is.
            let now = crate::platform::now();
            let local = Doc::from_data(&app.data.peek());
            let merged = match (&remote, &base) {
                (None, _) => Merged { doc: local.clone(), renamed: Renames::default() },
                (Some(r), Some(b)) => merge(Some(&b.doc), &local, r, now),
                (Some(r), None) => {
                    let marks = app.data.peek().settings.starter.clone();
                    join(&local.clone().without_starter(&marks), r, now)
                }
            };
            if merged.doc != local {
                take(app, &local, &merged, now);
            } else if base.is_none() && !app.data.peek().settings.starter.is_empty() {
                // Joined: the examples' marks have done their job.
                let mut data = app.data;
                data.write().settings.starter.clear();
            }
            if remote.as_ref() == Some(&merged.doc) {
                agree(app, session, Base { etag: etag.unwrap_or_default(), doc: merged.doc });
                CONFLICTS.with(|c| c.set(0));
                return Ok(true);
            }
            // The merge has taken in what the relay holds, so that is the version both sides
            // agree on now — also if the upload below fails or another device writes first
            // (412). Kept as the old base, the other device's changes (already applied here)
            // would look like this device's own next time: what it deleted since would come back.
            if let (Some(r), Some(e)) = (&remote, &etag) {
                agree(app, session, Base { etag: e.clone(), doc: r.clone() });
            }
            let body = keys.seal(&merged.doc)?;
            if body.len() > MAX_BODY {
                return Err(SyncError::TooBig);
            }
            let mut headers = vec![
                ("Authorization".to_string(), format!("Bearer {}", keys.write_token)),
                ("Content-Type".to_string(), "text/plain; charset=utf-8".to_string()),
            ];
            match etag {
                Some(e) => headers.push(("If-Match".to_string(), e)),
                // A new box: only if nobody made it in the meantime.
                None => headers.push(("If-None-Match".to_string(), "*".to_string())),
            }
            let put = http("PUT", url.clone(), headers, Some(body)).await;
            if !still_ours() {
                return Ok(false);
            }
            let put = put?;
            match put.status {
                200 | 201 | 204 => {
                    let etag = put.etag.filter(|e| !e.is_empty()).ok_or(SyncError::Relay)?;
                    agree(app, session, Base { etag, doc: merged.doc });
                    CONFLICTS.with(|c| c.set(0));
                    return Ok(true);
                }
                // Another device wrote first: merge with what it wrote (with the base above).
                412 => continue,
                401 | 403 => return Err(SyncError::Denied),
                413 => return Err(SyncError::TooBig),
                s => return Err(SyncError::Http(s)),
            }
        }
        // Two devices kept writing at the same moment: the next round sorts it out. If it
        // keeps happening round after round, something is wrong (a relay or proxy that never
        // takes this device's If-Match): say so instead of silently never uploading.
        let rounds = CONFLICTS.with(|c| {
            c.set(c.get() + 1);
            c.get()
        });
        if rounds >= 2 {
            return Err(SyncError::Http(412));
        }
        Ok(false)
    }

    /// What both sides now agree on, as the round of `session` found: merges start from it
    /// from now on. Storage gets it after the calendar (see [`BaseSlot`]): a base newer than
    /// the saved calendar would read, after a crash, as changes this device undid (and those
    /// would be synced to the others). If the calendar can't be saved now, storage keeps its
    /// older base until a save works (tried again here each round, and after every save).
    fn agree(app: App, session: u64, b: Base) {
        if BASE.with(|x| x.borrow_mut().agree(session, b)) && crate::platform::save(&app.data.peek()) {
            store_base();
        }
    }

    /// Put a merge result into the app — not an undo step, but the undo steps are moved onto
    /// it (so ⌘Z takes back your own last change, not the other device's).
    fn take(app: App, before: &Doc, m: &Merged, now: NaiveDateTime) {
        let joined = base().is_none();
        {
            let mut data = app.data;
            let mut d = data.write();
            apply(&mut d, m);
            if joined {
                d.settings.starter.clear();
            }
        }
        rebase_history(app, before, &m.doc, now);
        // A quiet "update arrived" — only for changes you would see (at most every 10 s).
        {
            let d = app.data.peek();
            let shown = visible_change(before, &m.doc, &d.settings.hidden_calendars, d.settings.tasks_enabled);
            if shown {
                crate::sound::play_update(&d.settings);
            }
        }
        // The open event card follows its event to a new id.
        let sel = app.ui.peek().sel.filter(|_| !m.renamed.is_empty());
        if let Some(s) = sel {
            if let Some(new) = m.renamed.events.get(&s.id) {
                app.with_ui(|u| u.sel = Some(crate::state::Sel { id: *new, date: s.date }));
            }
        }
        app.fix_selection();
        // A calendar subscribed on the other device: read its feed here too.
        crate::subscribe::refresh_due(app, false);
    }

    /// Bring undo / redo snapshots up to date with what arrived from the other device (the
    /// newest 40 of each; older ones are dropped, they would cost more than they're worth).
    fn rebase_history(app: App, before: &Doc, after: &Doc, now: NaiveDateTime) {
        const KEEP: usize = 40;
        for mut stack in [app.undo, app.redo] {
            if stack.peek().is_empty() {
                continue;
            }
            let mut v = stack.write();
            if v.len() > KEEP {
                let extra = v.len() - KEEP;
                v.drain(..extra);
            }
            for snap in v.iter_mut() {
                let mine = Doc::from_data(snap);
                let m = merge(Some(before), &mine, after, now);
                apply(snap, &m);
            }
        }
    }

    /// Turn sync on with a new secret (this device starts the group).
    pub fn turn_on(app: App) -> Result<(), SyncError> {
        relay_of(&app.data.peek().settings)?;
        let secret = new_secret()?;
        start(app, secret, None);
        Ok(())
    }

    /// Join the group of an invitation.
    pub fn accept(app: App, inv: Invite) {
        start(app, inv.secret, inv.relay);
        forget_link();
    }

    fn start(app: App, secret: String, relay: Option<String>) {
        forget_base();
        reset_status();
        {
            let mut data = app.data;
            let mut d = data.write();
            if let Some(r) = relay {
                // Mono's own relay stays "default" (follows a future change of the built-in one).
                let own = !crate::links::relay_unset() && normalize_relay(crate::links::SYNC_RELAY).as_deref() == Ok(r.as_str());
                d.settings.sync_relay = if own { String::new() } else { r };
            }
            d.settings.sync = Some(crate::model::SyncConfig { secret });
        }
        // Back in the box this device left (Turn off, then Join with the same code): go on from
        // what both sides last agreed on. Joined afresh, what the other devices deleted or
        // changed meanwhile would come back from here (deletions undone, edits doubled).
        let kept = crate::platform::load_side(KEPT_KEY);
        forget_kept();
        if let Some(b) = kept.zip(box_at(&app.data.peek().settings)).and_then(|(s, at)| unpack_kept(&s, &at)) {
            BASE.with(|x| x.borrow_mut().resume(b));
            store_base();
        }
        // A sync still running for the old setup notices and runs again for this one.
        request(app);
    }

    /// Stop syncing on this device: the calendar stays, the secret is forgotten. What both
    /// sides last agreed on is kept for this box (only the last one left), for a later Join
    /// with the same code.
    pub fn turn_off(app: App) {
        let at = box_at(&app.data.peek().settings);
        {
            let mut data = app.data;
            data.write().settings.sync = None;
        }
        let kept = at.zip(saved_base(app)).and_then(|(at, b)| pack_kept(&at, &b));
        forget_base();
        reset_status();
        if !kept.is_some_and(|s| crate::platform::save_side(KEPT_KEY, &s)) {
            forget_kept();
        }
    }

    /// A pairing link was opened: ask before joining (unless this device is in that group).
    pub fn offer(app: App, inv: Invite) {
        let current = app.data.peek().settings.sync.as_ref().map(|c| c.secret.clone());
        if current.as_deref() == Some(inv.secret.as_str()) {
            forget_link();
            let msg = app.t().sync_already;
            app.notify(msg, false);
            request(app);
            return;
        }
        app.with_ui(|u| {
            u.sync_join = Some(Some(inv));
            u.settings = false;
            u.palette = false;
        });
    }

    /// Forget the pairing link in the address bar: a reload shouldn't ask again, and the code
    /// shouldn't stay in the browser's history.
    pub fn forget_link() {
        document::eval("if (location.hash.indexOf('sync=') >= 0) history.replaceState(null, '', location.pathname + location.search);");
    }
}

pub use run::{accept, calendar_saved, forget_kept, forget_link, install, local_changed, offer, request, tick, turn_off, turn_on, Status, STATUS};

/// The pairing code as a QR code: an SVG whose dark modules use `currentColor` (the page
/// puts it on a light tile: scanners read dark-on-light best), with a 4-module quiet zone.
pub fn qr_svg(text: &str) -> Option<String> {
    let code = qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::M).ok()?;
    let w = code.width();
    let colors = code.to_colors();
    let q = 4;
    let size = w + 2 * q;
    let mut path = String::new();
    for y in 0..w {
        let mut x = 0;
        while x < w {
            if colors[y * w + x] == qrcode::Color::Dark {
                let start = x;
                while x < w && colors[y * w + x] == qrcode::Color::Dark {
                    x += 1;
                }
                path.push_str(&format!("M{} {}h{}v1h-{}z", start + q, y + q, x - start, x - start));
            } else {
                x += 1;
            }
        }
    }
    Some(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size} {size}" shape-rendering="crispEdges" aria-hidden="true"><path fill="currentColor" d="{path}"/></svg>"#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{CalIcon, Category, Priority, Repeat, Settings, Subscription};
    use chrono::{Duration, NaiveDate};

    fn at(d: u32, h: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, d).unwrap().and_hms_opt(h, 0, 0).unwrap()
    }

    fn ev(id: Id, cal: Id, title: &str, d: u32) -> Event {
        Event {
            id,
            title: title.into(),
            notes: String::new(),
            location: String::new(),
            start: at(d, 9),
            end: at(d, 10),
            all_day: false,
            calendar: cal,
            repeat: Repeat::None,
            repeat_until: None,
            exdates: vec![],
            task: None,
            priority: Priority::None,
            reminder: None,
            more_reminders: vec![],
            day_reminders: vec![],
        }
    }

    fn cal(id: Id, name: &str) -> Calendar {
        Calendar { id, name: name.into(), icon: CalIcon::Star, ..Default::default() }
    }

    fn task(id: Id, title: &str) -> Task {
        Task { id, title: title.into(), notes: String::new(), done: false, due: None, minutes: 30, created: at(1, 8), completed_at: None, priority: Priority::None }
    }

    /// Two calendars (1, 2), events 10, 11, 12, task 20.
    fn base_doc() -> Doc {
        let mut d = Doc {
            v: DOC_V,
            next_id: 30,
            calendars: vec![cal(1, "Home"), cal(2, "Work")],
            events: vec![ev(10, 1, "Dentist", 3), ev(11, 2, "Standup", 4), ev(12, 2, "Review", 5)],
            tasks: vec![task(20, "Buy milk")],
            trash: vec![],
            templates: None,
        };
        d.canonicalize();
        d
    }

    fn get(d: &Doc, id: Id) -> Option<&Event> {
        d.events.iter().find(|e| e.id == id)
    }

    #[test]
    fn base64url_round_trip() {
        for len in 0..70 {
            let bytes: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            let s = b64url(&bytes);
            assert!(!s.contains(['=', '+', '/']));
            assert_eq!(b64url_decode(&s).unwrap(), bytes, "len {len}");
        }
        assert_eq!(b64url(b"\xfb\xff"), "-_8");
        assert_eq!(b64url_decode("-_8").unwrap(), b"\xfb\xff");
        assert_eq!(b64url_decode("+/8=").unwrap(), b"\xfb\xff", "standard alphabet with padding");
        assert_eq!(b64url(b"hello"), "aGVsbG8");
        assert!(b64url_decode("a").is_none());
        assert!(b64url_decode("ab$d").is_none());
    }

    #[test]
    fn keys_are_stable() {
        // Pinned values (checked against an independent HKDF implementation): changing them
        // would split every paired group.
        let secret: [u8; 32] = std::array::from_fn(|i| i as u8);
        let k = Keys::from_secret(&secret);
        assert_eq!(k.box_id, "4f094f5da2d4965f7b46bb3b96e4d73f");
        assert_eq!(k.write_token, "wmknTBAbzOgg96PD8HbSJZqfY_JEsgCrQeCzk_pwQBk");
        assert_eq!(hex(&k.key), "d48a52c9d85cf7fba9a48c4b5a88a9e53ef5a35b0528acb7c3dc5bfcf0fc176f");
        assert_eq!(k.box_id.len(), 32);
        assert_eq!(b64url_decode(&k.write_token).unwrap().len(), 32);
        // Another secret, other everything.
        let other = Keys::from_secret(&[7u8; 32]);
        assert_ne!(other.box_id, k.box_id);
        assert_ne!(other.write_token, k.write_token);
    }

    #[test]
    fn sealed_documents_open_only_with_their_key() {
        let k = Keys::from_secret(&[1u8; 32]);
        let doc = base_doc();
        let body = k.seal(&doc).unwrap();
        assert!(body.starts_with("m1."));
        assert!(!body.contains("Dentist"), "nothing readable in the ciphertext");
        assert_eq!(k.open(&body).unwrap(), doc);
        // A fresh nonce every time.
        assert_ne!(k.seal(&doc).unwrap(), body);
        // Wrong key.
        assert_eq!(Keys::from_secret(&[2u8; 32]).open(&body), Err(SyncError::Key));
        // Any change to the ciphertext.
        let mut bytes = b64url_decode(&body[3..]).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        assert_eq!(k.open(&format!("m1.{}", b64url(&bytes))), Err(SyncError::Key));
        assert_eq!(k.open("m1.abc"), Err(SyncError::Key));
        assert_eq!(k.open("<html>"), Err(SyncError::Relay));
        assert_eq!(k.open("m2.whatever"), Err(SyncError::Newer));
    }

    #[test]
    fn newer_documents_are_refused() {
        let k = Keys::from_secret(&[1u8; 32]);
        let mut doc = base_doc();
        doc.v = DOC_V + 1;
        // seal() writes what it's given (as a newer app would).
        let json = serde_json::to_vec(&doc).unwrap();
        let packed = miniz_oxide::deflate::compress_to_vec(&json, 6);
        let cipher = Aes256Gcm::new_from_slice(&k.key).unwrap();
        let nonce = [9u8; 12];
        let ct = cipher.encrypt(Nonce::from_slice(&nonce), Payload { msg: &packed, aad: AAD }).unwrap();
        let body = format!("m1.{}", b64url(&[nonce.to_vec(), ct].concat()));
        assert_eq!(k.open(&body), Err(SyncError::Newer));
    }

    #[test]
    fn secrets_are_random_and_well_formed() {
        let a = new_secret().unwrap();
        let b = new_secret().unwrap();
        assert_ne!(a, b);
        assert_eq!(a.len(), 43);
        assert!(secret_bytes(&a).is_some());
        assert!(secret_bytes("short").is_none());
    }

    #[test]
    fn invites_from_links_and_codes() {
        let secret = new_secret().unwrap();
        let link = format!("https://mono.example/web/#sync={secret}&r={}", url_encode("https://relay.example:8443/base"));
        let inv = parse_invite(&link).unwrap();
        assert_eq!(inv.secret, secret);
        assert_eq!(inv.relay.as_deref(), Some("https://relay.example:8443/base"));
        // Round 41: this device's own pairing link leads to the web app at /web/, and reads back.
        let own = pairing_link(&secret, "https://relay.example");
        assert!(own.starts_with(&format!("{}#sync=", crate::links::web_app_url())), "{own}");
        assert_eq!(parse_invite(&own).unwrap().relay.as_deref(), Some("https://relay.example"));
        // The bare code, with stray spaces / quotes.
        assert_eq!(parse_invite(&format!("  \"{secret}\" ")).unwrap(), Invite { secret: secret.clone(), relay: None });
        // Just the fragment, as the page sees it.
        assert_eq!(parse_invite(&format!("#sync={secret}")).unwrap().secret, secret);
        // A broken relay is dropped (this device's own is used), a broken secret refuses.
        assert_eq!(parse_invite(&format!("#sync={secret}&r=javascript%3Aalert(1)")).unwrap().relay, None);
        for bad in ["", "hello", "#sync=abc", "https://x.example/#async=zzz", "#share=m1.abc"] {
            assert!(parse_invite(bad).is_none(), "{bad:?}");
        }
        assert_eq!(url_decode(&url_encode("http://127.0.0.1:8787/a b?c")), "http://127.0.0.1:8787/a b?c");
    }

    #[test]
    fn relay_addresses() {
        assert_eq!(normalize_relay(" https://relay.example/ ").unwrap(), "https://relay.example");
        assert_eq!(normalize_relay("http://127.0.0.1:8787").unwrap(), "http://127.0.0.1:8787");
        assert_eq!(normalize_relay(""), Err(SyncError::NoRelay));
        for bad in ["ftp://x.example", "relay.example", "https://", "https://a b.example", "https://x.example/?q=1", "javascript:alert(1)"] {
            assert_eq!(normalize_relay(bad), Err(SyncError::BadRelay), "{bad:?}");
        }
        let mut s = Settings::default();
        s.sync_relay = "http://localhost:8787/".into();
        assert_eq!(relay_of(&s).unwrap(), "http://localhost:8787");
    }

    #[test]
    fn edits_on_either_side() {
        let base = base_doc();
        let mut local = base.clone();
        let mut remote = base.clone();
        local.events[0].title = "Dentist (moved)".into(); // 10 here
        remote.events[1].title = "Daily standup".into(); // 11 there
        local.events[2].title = "Review A".into(); // 12 on both: theirs wins
        remote.events[2].title = "Review B".into();
        let m = merge(Some(&base), &local, &remote, at(16, 12));
        assert_eq!(get(&m.doc, 10).unwrap().title, "Dentist (moved)");
        assert_eq!(get(&m.doc, 11).unwrap().title, "Daily standup");
        assert_eq!(get(&m.doc, 12).unwrap().title, "Review B");
        assert!(m.renamed.is_empty());
        // The same change on both sides is no conflict.
        let mut both = base.clone();
        both.events[2].title = "Same".into();
        let m = merge(Some(&base), &both, &both, at(16, 12));
        assert_eq!(m.doc, both);
    }

    #[test]
    fn creations_and_deletions() {
        let base = base_doc();
        let mut local = base.clone();
        let mut remote = base.clone();
        local.events.push(ev(30, 1, "Mine", 6));
        local.next_id = 31;
        remote.events.push(ev(40, 2, "Theirs", 7));
        remote.next_id = 41;
        // 10 deleted here (untouched there) → gone; 11 deleted there (untouched here) → gone.
        local.events.retain(|e| e.id != 10);
        remote.events.retain(|e| e.id != 11);
        // 12 deleted here but edited there → the edit wins.
        local.events.retain(|e| e.id != 12);
        remote.events.iter_mut().find(|e| e.id == 12).unwrap().title = "Review (edited)".into();
        // The task: deleted there, edited here → kept.
        remote.tasks.clear();
        local.tasks[0].done = true;
        let m = merge(Some(&base), &local, &remote, at(16, 12));
        let ids: Vec<Id> = m.doc.events.iter().map(|e| e.id).collect();
        assert_eq!(ids, vec![12, 30, 40]);
        assert_eq!(get(&m.doc, 12).unwrap().title, "Review (edited)");
        assert!(m.doc.tasks[0].done);
        assert_eq!(m.doc.next_id, 41);
    }

    #[test]
    fn same_id_made_on_both_devices() {
        let base = base_doc();
        let mut local = base.clone();
        let mut remote = base.clone();
        // Both devices made calendar 30 and an event 31 in it, and a task 32.
        local.calendars.push(cal(30, "Gym"));
        local.events.push(ev(31, 30, "Leg day", 8));
        local.tasks.push(task(32, "Pack bag"));
        local.events.push(Event { task: Some(32), ..ev(33, 30, "Pack", 8) });
        local.next_id = 34;
        remote.calendars.push(cal(30, "Book club"));
        remote.events.push(ev(31, 30, "Chapter 3", 9));
        remote.tasks.push(task(32, "Read"));
        remote.next_id = 33;
        let m = merge(Some(&base), &local, &remote, at(16, 12));
        // Theirs keep the ids…
        assert_eq!(m.doc.calendars.iter().find(|c| c.id == 30).unwrap().name, "Book club");
        assert_eq!(get(&m.doc, 31).unwrap().title, "Chapter 3");
        // …ours get new ones above both counters, and still point at each other.
        let gym = m.doc.calendars.iter().find(|c| c.name == "Gym").unwrap().id;
        assert!(gym >= 34);
        let leg = m.doc.events.iter().find(|e| e.title == "Leg day").unwrap();
        assert!(leg.id >= 34 && leg.id != gym);
        assert_eq!(leg.calendar, gym);
        let pack_task = m.doc.tasks.iter().find(|t| t.title == "Pack bag").unwrap().id;
        let pack = m.doc.events.iter().find(|e| e.title == "Pack").unwrap();
        assert_eq!(pack.id, 33, "a free id stays");
        assert_eq!((pack.calendar, pack.task), (gym, Some(pack_task)));
        assert_eq!(m.renamed.calendars.get(&30), Some(&gym));
        assert_eq!(m.renamed.events.get(&31), Some(&leg.id));
        // Every id once, and next_id beyond them all.
        let all: Vec<Id> = m.doc.calendars.iter().map(|c| c.id).chain(m.doc.events.iter().map(|e| e.id)).chain(m.doc.tasks.iter().map(|t| t.id)).collect();
        assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len());
        assert!(m.doc.next_id > *all.iter().max().unwrap());
    }

    #[test]
    fn deleted_calendar_takes_its_events_along() {
        let base = base_doc();
        let mut local = base.clone();
        let mut remote = base.clone();
        // Calendar 2 deleted here, its events to the trash (as the app does).
        let now = at(16, 12);
        for e in local.events.iter().filter(|e| e.calendar == 2).cloned().collect::<Vec<_>>() {
            local.trash.push(Trashed { event: e, deleted: now });
        }
        local.events.retain(|e| e.calendar != 2);
        local.calendars.retain(|c| c.id != 2);
        local.canonicalize();
        // Meanwhile there: one of them edited, one new event in it.
        remote.events.iter_mut().find(|e| e.id == 11).unwrap().title = "Standup (late)".into();
        remote.events.push(ev(45, 2, "Retro", 9));
        remote.next_id = 46;
        let m = merge(Some(&base), &local, &remote, at(16, 13));
        assert!(m.doc.calendars.iter().all(|c| c.id != 2));
        assert!(m.doc.events.iter().all(|e| e.calendar != 2), "nothing left in a deleted calendar");
        assert_eq!(m.doc.events.iter().map(|e| e.id).collect::<Vec<_>>(), vec![10]);
        let trashed: Vec<Id> = m.doc.trash.iter().map(|t| t.event.id).collect();
        assert_eq!(trashed, vec![11, 12, 45], "in Recently deleted, once each");
        // And when the other device deleted it: the same from this side.
        let m2 = merge(Some(&base), &remote, &local, at(16, 13));
        assert!(m2.doc.calendars.iter().all(|c| c.id != 2));
        assert!(m2.doc.events.iter().all(|e| e.calendar != 2));
    }

    #[test]
    fn trash_and_tasks_follow_along() {
        let base = {
            let mut b = base_doc();
            b.trash.push(Trashed { event: ev(5, 1, "Old", 1), deleted: at(2, 9) });
            b
        };
        let mut local = base.clone();
        let remote = base.clone();
        // Put back here (restored): gone from the trash everywhere.
        local.trash.clear();
        local.events.push(ev(5, 1, "Old", 1));
        local.canonicalize();
        let m = merge(Some(&base), &local, &remote, at(16, 12));
        assert!(m.doc.trash.is_empty());
        assert!(get(&m.doc, 5).is_some());
        // A task deleted there unlinks its calendar block here.
        let mut b2 = base_doc();
        b2.events[0].task = Some(20);
        let l2 = b2.clone();
        let mut r2 = b2.clone();
        r2.tasks.clear();
        let m = merge(Some(&b2), &l2, &r2, at(16, 12));
        assert!(m.doc.tasks.is_empty());
        assert_eq!(get(&m.doc, 10).unwrap().task, None);
    }

    #[test]
    fn merging_is_idempotent() {
        let base = base_doc();
        let mut local = base.clone();
        let mut remote = base.clone();
        local.events.push(ev(30, 1, "Mine", 6));
        local.next_id = 31;
        remote.events.push(ev(30, 2, "Theirs", 7));
        remote.calendars.retain(|c| c.id != 1);
        remote.next_id = 31;
        let m = merge(Some(&base), &local, &remote, at(16, 12));
        // Merging the result with itself changes nothing…
        assert_eq!(merge(Some(&m.doc), &m.doc, &m.doc, at(16, 12)).doc, m.doc);
        // …and the other device, merging our result with its own state, ends up the same.
        let theirs = merge(Some(&remote), &remote, &m.doc, at(16, 12));
        assert_eq!(theirs.doc, m.doc);
        // Nothing changed anywhere: nothing to do.
        assert_eq!(merge(Some(&base), &base, &base, at(16, 12)).doc, base);
    }

    #[test]
    fn first_sync_joins_both_calendars() {
        let mut remote = Doc::default();
        remote.calendars = vec![
            Calendar { id: 1, kind: Some(Category::Work), color: 0, ..Default::default() },
            Calendar { id: 2, kind: Some(Category::Personal), name: "Family".into(), color: 1, ..Default::default() },
            cal(7, "Study"),
        ];
        remote.events = vec![ev(10, 1, "Standup", 3), ev(11, 7, "Exam", 4)];
        remote.tasks = vec![task(12, "Read")];
        remote.next_id = 13;
        remote.canonicalize();
        let mut local = Doc::default();
        local.calendars = vec![
            // The same built-in calendars under other ids (and a renamed one).
            Calendar { id: 3, kind: Some(Category::Work), color: 4, ..Default::default() },
            Calendar { id: 4, kind: Some(Category::Personal), color: 1, ..Default::default() },
            cal(5, "study "),
            cal(10, "Band"),
        ];
        local.events = vec![
            ev(6, 3, "Standup", 3),  // the same event, imported on both
            ev(11, 10, "Gig", 5),    // id taken there
            ev(8, 5, "Lecture", 6),  // in "Study", free id
        ];
        local.tasks = vec![task(12, "Read"), task(9, "Practice")];
        local.next_id = 13;
        local.canonicalize();
        let m = join(&local, &remote, at(16, 12));
        let names: Vec<(Id, String)> = m.doc.calendars.iter().map(|c| (c.id, c.name.clone())).collect();
        // Work / Personal / Study once each (theirs), "Band" added (its id 10 is free among
        // calendars, but taken by an event there → a new one).
        assert_eq!(m.doc.calendars.len(), 4, "{names:?}");
        let band = m.doc.calendars.iter().find(|c| c.name == "Band").unwrap().id;
        assert!(band >= 13);
        assert_eq!(m.doc.events.iter().filter(|e| e.title == "Standup").count(), 1);
        let gig = m.doc.events.iter().find(|e| e.title == "Gig").unwrap();
        assert!(gig.id >= 13 && gig.id != band);
        assert_eq!(gig.calendar, band);
        assert_eq!(m.renamed.events.get(&11), Some(&gig.id));
        let lecture = get(&m.doc, 8).unwrap();
        assert_eq!(lecture.calendar, 7, "into their Study calendar");
        assert_eq!(m.doc.tasks.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), vec!["Practice", "Read"]);
        assert_eq!(m.renamed.calendars.get(&3), Some(&1));
        // Joining again with the result changes nothing.
        assert_eq!(join(&m.doc, &m.doc, at(16, 12)).doc, m.doc);
    }

    #[test]
    fn examples_of_a_first_run_stay_behind() {
        let now = at(16, 12);
        let mut fresh = Data::demo(now);
        assert!(!fresh.settings.starter.is_empty());
        assert!(only_starter(&fresh));
        // One example the user changed is theirs now.
        fresh.events[0].title = "My run".into();
        assert!(!only_starter(&fresh));
        let doc = Doc::from_data(&fresh).without_starter(&fresh.settings.starter);
        assert_eq!(doc.events.len(), 1);
        assert_eq!(doc.events[0].title, "My run");
        assert!(doc.tasks.is_empty());
        // Joining a device whose calendar has the same built-in calendars: no duplicates.
        let mac = Data::demo(now - Duration::days(30));
        let mac_doc = Doc::from_data(&mac).without_starter(&[]);
        let m = join(&doc, &mac_doc, now);
        assert_eq!(m.doc.calendars.len(), mac_doc.calendars.len());
        assert_eq!(m.doc.events.len(), mac_doc.events.len() + 1);
    }

    fn device_with_extras() -> Data {
        let mut d = Data::default();
        d.migrate(&HashMap::new());
        let today = NaiveDate::from_ymd_opt(2026, 11, 16).unwrap();
        crate::holiday_cal::sync(&mut d, Some("BE"), crate::model::Lang::En, today);
        let sub = d.new_id();
        d.calendars.push(Calendar {
            id: sub,
            name: "Uni".into(),
            other: true,
            read_only: true,
            subscription: Some(Subscription { url: "https://uni.example/t.ics".into(), refreshed: Some(at(16, 8)), tried: Some(at(16, 8)), error: None, fails: 0 }),
            ..Default::default()
        });
        let e1 = d.new_id();
        d.events.push(ev(e1, sub, "Lecture", 17));
        let own = d.calendars[0].id;
        let e2 = d.new_id();
        d.events.push(ev(e2, own, "Lunch", 17));
        d
    }

    #[test]
    fn only_shared_parts_are_synced() {
        let d = device_with_extras();
        let doc = Doc::from_data(&d);
        assert!(!doc.calendars.iter().any(crate::holiday_cal::is_holidays));
        let uni = doc.calendars.iter().find(|c| c.name == "Uni").unwrap();
        assert_eq!(uni.subscription.as_ref().unwrap().refreshed, None, "refresh state is per device");
        assert_eq!(doc.events.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), vec!["Lunch"]);
        // Settings never travel.
        let json = serde_json::to_string(&doc).unwrap();
        assert!(!json.contains("\"settings\""));
    }

    #[test]
    fn applying_keeps_this_devices_own_parts() {
        let mut d = device_with_extras();
        d.settings.sync = Some(crate::model::SyncConfig { secret: "x".into() });
        let holiday = d.calendars.iter().find(|c| crate::holiday_cal::is_holidays(c)).unwrap().id;
        let holiday_days = d.events.iter().filter(|e| e.calendar == holiday).count();
        let uni = d.calendars.iter().find(|c| c.name == "Uni").unwrap().id;
        d.settings.hidden_calendars = vec![holiday];
        let mine = Doc::from_data(&d);
        // The other device made things whose ids collide with this device's holidays.
        let mut theirs = mine.clone();
        theirs.calendars.push(cal(holiday, "Choir"));
        let lecture = d.events.iter().find(|e| e.title == "Lecture").unwrap().id;
        theirs.events.push(ev(lecture, holiday, "Rehearsal", 18));
        theirs.next_id = theirs.next_id.max(lecture + 1);
        theirs.canonicalize();
        let m = merge(Some(&mine), &mine, &theirs, at(16, 12));
        apply(&mut d, &m);
        let new_holiday = d.calendars.iter().find(|c| crate::holiday_cal::is_holidays(c)).unwrap().id;
        assert_ne!(new_holiday, holiday, "moved out of the way");
        assert_eq!(d.events.iter().filter(|e| e.calendar == new_holiday).count(), holiday_days);
        assert_eq!(d.settings.hidden_calendars, vec![new_holiday], "still hidden");
        assert_eq!(d.calendar(holiday).unwrap().name, "Choir");
        // The feed's events and refresh state stayed.
        assert!(d.events.iter().any(|e| e.title == "Lecture" && e.calendar == uni && e.id != lecture));
        assert_eq!(d.calendar(uni).unwrap().subscription.as_ref().unwrap().refreshed, Some(at(16, 8)));
        assert!(d.events.iter().any(|e| e.title == "Rehearsal"));
        // Every id once.
        let all: Vec<Id> = d.calendars.iter().map(|c| c.id).chain(d.events.iter().map(|e| e.id)).chain(d.tasks.iter().map(|t| t.id)).collect();
        assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len());
        assert!(d.next_id > *all.iter().max().unwrap());
        assert!(d.settings.sync.is_some());
        // Applying the same again changes nothing.
        let before = d.clone();
        let again = Doc::from_data(&d);
        apply(&mut d, &Merged { doc: again, renamed: Renames::default() });
        assert_eq!(d, before);
    }

    #[test]
    fn subscriptions_from_the_other_device_start_empty_here() {
        let mut d = Data::default();
        d.migrate(&HashMap::new());
        let mut doc = Doc::from_data(&d);
        let id = doc.next_id + 5;
        doc.calendars.push(Calendar {
            id,
            name: "Club".into(),
            other: true,
            read_only: true,
            subscription: Some(Subscription { url: "https://club.example/c.ics".into(), ..Default::default() }),
            ..Default::default()
        });
        doc.next_id = id + 1;
        apply(&mut d, &Merged { doc, renamed: Renames::default() });
        let c = d.calendar(id).unwrap();
        assert!(c.subscription.as_ref().unwrap().refreshed.is_none());
        assert!(crate::subscribe::due(&d, at(16, 12), false).contains(&id), "read right away");
    }

    #[test]
    fn only_changes_you_see_sound() {
        let a = base_doc();
        let mut b = a.clone();
        b.next_id += 10;
        b.trash.push(Trashed { event: ev(90, 1, "Old", 3), deleted: at(3, 9) });
        assert!(!visible_change(&a, &b, &[], true), "ids and the trash are not on screen");
        let mut c = a.clone();
        c.events[0].title = "Renamed".into();
        assert!(visible_change(&a, &c, &[], true));
        assert!(!visible_change(&a, &c, &[c.events[0].calendar], true), "an event of a hidden calendar");
        let mut d = a.clone();
        d.events.reverse();
        assert!(!visible_change(&a, &d, &[], true), "the same events in another order");
        let mut e = a.clone();
        e.calendars[0].name = "Family".into();
        assert!(visible_change(&a, &e, &[e.calendars[0].id], true), "calendars are listed even when hidden");
        let mut f = a.clone();
        f.tasks.push(task(91, "Milk"));
        assert!(visible_change(&a, &f, &[], true));
        assert!(!visible_change(&a, &f, &[], false), "tasks while the to-do list is off");
    }

    #[test]
    fn base_round_trip() {
        let b = Base { etag: "\"abc\"".into(), doc: base_doc() };
        let s = pack_base(&b).unwrap();
        assert!(s.starts_with("z1."));
        assert_eq!(unpack_base(&s).unwrap(), b);
        assert!(unpack_base("z1.???").is_none());
    }

    /// Erase all data on a synced device: what is left must not be synced (it would delete
    /// everything on every paired device), and ids carry on above the old ones.
    #[test]
    fn erasing_leaves_sync_behind() {
        let mut d = device_with_extras();
        d.settings.sync = Some(crate::model::SyncConfig { secret: "x".into() });
        d.settings.sync_relay = "https://relay.example".into();
        d.settings.lang = crate::model::Lang::De;
        let top = d.next_id;
        let fresh = erased(&d);
        assert!(fresh.settings.sync.is_none(), "this device leaves the sync group");
        assert_eq!(fresh.settings.lang, crate::model::Lang::De, "its other settings stay");
        assert!(fresh.events.is_empty() && fresh.tasks.is_empty() && fresh.trash.is_empty());
        assert!(!fresh.calendars.is_empty() && fresh.calendars.iter().all(|c| c.id >= top), "built-in calendars, new ids");
        assert!(fresh.next_id > top);
        // Why it matters: synced, the erased calendar would delete every item on the relay.
        let base = Doc::from_data(&d);
        let wiped = merge(Some(&base), &Doc::from_data(&fresh), &base, at(16, 12));
        assert!(wiped.doc.events.is_empty() && wiped.doc.tasks.is_empty());
    }

    /// What the Privacy Policy, Terms §14 and the site say "Erase all data" does: calendars,
    /// events and tasks go; the settings stay, with the looks and sounds that point at the
    /// background and sound files kept beside the data (those files stay too).
    #[test]
    fn erasing_keeps_settings_and_backgrounds() {
        use crate::model::{Backdrop, SoundPack};
        let mut d = device_with_extras();
        d.settings.name = "Ana".into();
        d.settings.world_clock = vec!["Asia/Tokyo".into()];
        d.settings.looks[0].backdrop = Backdrop::Photo;
        d.settings.looks[0].media = "video/mp4".into();
        d.settings.sounds.pack = SoundPack::Wood;
        d.settings.sounds.volume = 40;
        let fresh = erased(&d);
        assert!(fresh.events.is_empty() && fresh.tasks.is_empty(), "the calendar's contents go");
        assert_eq!(fresh.settings.name, "Ana");
        assert_eq!(fresh.settings.world_clock, d.settings.world_clock);
        assert_eq!(fresh.settings.looks, d.settings.looks, "the looks still find their background files");
        assert_eq!(fresh.settings.sounds, d.settings.sounds, "and the sounds theirs");
    }

    /// The phone (B) turns sync off; the Mac (A) deletes one event and edits another; the
    /// phone edits a third, then joins again with the same code. Merged from the base it kept,
    /// every change survives once: nothing comes back, nothing is doubled.
    #[test]
    fn joining_again_goes_on_from_the_kept_base() {
        let now = at(16, 12);
        let kept = base_doc();
        // A: deletes 10 ("Dentist", into Recently deleted), moves 11 to another day.
        let mut a = kept.clone();
        let gone = a.events.iter().position(|e| e.id == 10).unwrap();
        let dentist = a.events.remove(gone);
        a.trash.push(Trashed { event: dentist, deleted: at(16, 9) });
        a.events.iter_mut().find(|e| e.id == 11).unwrap().start = at(6, 9);
        a.events.iter_mut().find(|e| e.id == 11).unwrap().end = at(6, 10);
        a.canonicalize();
        // B (sync off): renames 12, leaves the rest.
        let mut b = kept.clone();
        b.events.iter_mut().find(|e| e.id == 12).unwrap().title = "Review (B)".into();
        let m = merge(Some(&kept), &b, &a, now).doc;
        assert!(get(&m, 10).is_none(), "deleted on A while B was off: stays deleted");
        assert_eq!(m.trash.iter().filter(|t| t.event.id == 10).count(), 1, "and stays in Recently deleted");
        assert_eq!(m.events.iter().filter(|e| e.title == "Standup").map(|e| e.start).collect::<Vec<_>>(), vec![at(6, 9)], "A's edit, one copy");
        assert_eq!(m.events.iter().filter(|e| e.title.starts_with("Review")).map(|e| e.title.as_str()).collect::<Vec<_>>(), vec!["Review (B)"], "B's edit, one copy");
        assert_eq!(m.events.len(), 2);
        // A fresh join (no base) instead: B's untouched copy of the deleted event stays deleted,
        // but A's moved event comes back doubled (B's old copy looks like another event).
        let j = join(&b, &a, now).doc;
        assert!(get(&j, 10).is_none() && j.trash.iter().any(|t| t.event.id == 10));
        assert_eq!(j.events.iter().filter(|e| e.title == "Standup").count(), 2, "why the base is kept");
    }

    /// Without a kept base, an event deleted on the other device and unchanged here stays
    /// deleted; one changed here since comes back (an edit beats a delete).
    #[test]
    fn joining_without_a_base_keeps_deletions_of_unchanged_items() {
        let mut remote = base_doc();
        let i = remote.events.iter().position(|e| e.id == 10).unwrap();
        let dentist = remote.events.remove(i);
        remote.trash.push(Trashed { event: dentist, deleted: at(16, 9) });
        let unchanged = base_doc();
        let m = join(&unchanged, &remote, at(16, 12)).doc;
        assert!(get(&m, 10).is_none());
        assert_eq!(m.trash.len(), 1);
        let mut edited = base_doc();
        edited.events.iter_mut().find(|e| e.id == 10).unwrap().notes = "bring the card".into();
        let m = join(&edited, &remote, at(16, 12)).doc;
        assert_eq!(get(&m, 10).map(|e| e.notes.as_str()), Some("bring the card"));
        assert!(m.trash.is_empty(), "back from Recently deleted");
    }

    /// The kept base belongs to one box on one relay; its ETag is not trusted later.
    #[test]
    fn the_kept_base_is_for_its_own_box() {
        let b = Base { etag: "\"7\"".into(), doc: base_doc() };
        let at_ = "https://relay.example/v1/box/ab12";
        let s = pack_kept(at_, &b).unwrap();
        let back = unpack_kept(&s, at_).unwrap();
        assert_eq!(back.doc, b.doc);
        assert!(back.etag.is_empty(), "the first round downloads in full");
        assert!(unpack_kept(&s, "https://relay.example/v1/box/cd34").is_none(), "another box");
        assert!(unpack_kept(&s, "https://other.example/v1/box/ab12").is_none(), "the same code on another relay");
        assert!(unpack_kept("garbage", at_).is_none());
        // A slot resumed from it merges from that base, and storage may take it.
        let mut slot = BaseSlot::default();
        slot.restart();
        slot.resume(back.clone());
        assert_eq!(slot.get(|| unreachable!()), Some(back.clone()));
        assert_eq!(slot.to_store(), Some(&back));
    }

    /// Erase all data while sync is off, then join again: the kept base is dropped (Erase calls
    /// `forget_kept`), so the empty calendar joins and gets everything back — merged from the
    /// base, it would delete everything on every device.
    #[test]
    fn erased_while_off_joins_afresh() {
        let d = device_with_extras();
        let kept = Doc::from_data(&d);
        let fresh = Doc::from_data(&erased(&d));
        assert!(merge(Some(&kept), &fresh, &kept, at(16, 12)).doc.events.is_empty(), "what the guard prevents");
        let joined = join(&fresh, &kept, at(16, 12)).doc;
        assert_eq!(joined.events, kept.events);
        assert_eq!(joined.tasks, kept.tasks);
    }

    #[test]
    fn weak_etags_are_read_as_strong() {
        assert_eq!(strong_etag("W/\"abc\"").as_deref(), Some("\"abc\""));
        assert_eq!(strong_etag(" w/\"abc\" ").as_deref(), Some("\"abc\""));
        assert_eq!(strong_etag("\"abc\"").as_deref(), Some("\"abc\""));
        assert_eq!(strong_etag("W/"), None);
        assert_eq!(strong_etag(""), None);
        // What a CDN that compresses answers sends back (curl -i output).
        let r = parse_http(b"HTTP/2 200\r\netag: W/\"e1\"\r\n\r\nm1.x").unwrap();
        assert_eq!(r.etag.as_deref().and_then(strong_etag).as_deref(), Some("\"e1\""));
    }

    /// Once this device has merged in the relay's version (`remote1`) — applied it — that is
    /// the common ancestor, also when the upload that follows fails. Merging the next time
    /// against the older base would bring back what the other device deleted since (and
    /// duplicate what it edited).
    #[test]
    fn the_relays_version_is_the_base_once_merged() {
        let base0 = base_doc();
        let mut local0 = base0.clone();
        local0.events.push(ev(30, 1, "Mine", 6));
        local0.next_id = 31;
        let mut remote1 = base0.clone();
        remote1.events.iter_mut().find(|e| e.id == 10).unwrap().title = "Dentist (moved)".into();
        remote1.events.push(ev(40, 2, "Theirs", 7));
        remote1.next_id = 41;
        remote1.canonicalize();
        let merged1 = merge(Some(&base0), &local0, &remote1, at(16, 12)).doc;
        // (The upload of merged1 fails.) The other device then deletes 10 and 40.
        let mut remote2 = remote1.clone();
        remote2.events.retain(|e| e.id != 10 && e.id != 40);
        let ids = |d: &Doc| d.events.iter().map(|e| e.id).collect::<Vec<_>>();
        assert_eq!(ids(&merge(Some(&remote1), &merged1, &remote2, at(16, 13)).doc), vec![11, 12, 30]);
        assert_eq!(ids(&merge(Some(&base0), &merged1, &remote2, at(16, 13)).doc), vec![10, 11, 12, 30, 40], "the stale base would resurrect them");
        // Or it edits 40: one event 40, no duplicate.
        let mut remote3 = remote1.clone();
        remote3.events.iter_mut().find(|e| e.id == 40).unwrap().title = "Theirs v2".into();
        let m = merge(Some(&remote1), &merged1, &remote3, at(16, 13)).doc;
        assert_eq!(m.events.iter().filter(|e| e.title.starts_with("Theirs")).map(|e| e.title.as_str()).collect::<Vec<_>>(), vec!["Theirs v2"]);
        // And when the relay still has remote1 (304), nothing changes.
        assert_eq!(merge(Some(&remote1), &merged1, &remote1, at(16, 13)).doc, merged1);
    }

    /// The calendar can't be saved (browser storage full): merges still start from the newest
    /// base, or what the other device deleted would come back here and be uploaded again.
    /// Storage gets the base once a save of the calendar works.
    #[test]
    fn the_base_moves_on_when_the_calendar_cant_be_saved() {
        let b0 = Base { etag: "\"0\"".into(), doc: base_doc() };
        let mut slot = BaseSlot::default();
        assert_eq!(slot.get(|| Some(b0.clone())), Some(b0.clone()));
        assert_eq!(slot.to_store(), None, "just read from storage");
        let s = slot.session();
        // The Mac adds event 40; the phone takes it, but saving the calendar fails.
        let mut r1 = base_doc();
        r1.events.push(ev(40, 2, "Y", 7));
        r1.next_id = 41;
        r1.canonicalize();
        let b1 = Base { etag: "\"1\"".into(), doc: r1.clone() };
        assert!(slot.agree(s, b1.clone()), "storage is behind: save the calendar, then the base");
        assert_eq!(slot.get(|| unreachable!("read once")), Some(b1.clone()), "merges start from it anyway");
        // The Mac deletes 40: gone here too, nothing to upload.
        let phone = r1.clone();
        let mut r2 = base_doc();
        r2.next_id = 41;
        let m = merge(slot.get(|| None).as_ref().map(|b| &b.doc), &phone, &r2, at(16, 13)).doc;
        assert!(get(&m, 40).is_none());
        assert_eq!(m, r2);
        assert!(get(&merge(Some(&b0.doc), &phone, &r2, at(16, 13)).doc, 40).is_some(), "the stale base would resurrect it");
        // The next round agrees on the same version: storage is still behind, so try again.
        assert!(slot.agree(s, b1.clone()));
        assert_eq!(slot.to_store(), Some(&b1));
        // A save worked: storage has it now, and the same version again is nothing new.
        slot.stored();
        assert_eq!(slot.to_store(), None);
        assert!(!slot.agree(s, b1.clone()));
        assert!(!slot.agree(s, Base { etag: String::new(), doc: r2 }), "no ETag, no base");
        assert_eq!(slot.get(|| None), Some(b1));
        // No storage at all (blocked): the base still moves on within the session.
        let mut blocked = BaseSlot::default();
        assert_eq!(blocked.get(|| None), None);
        assert!(blocked.agree(blocked.session(), b0.clone()));
        assert_eq!(blocked.get(|| None), Some(b0));
    }

    /// Reset (sync off, calendar erased), then Join with the same code while an old round's
    /// request is still out: that round must not bring back the base from before the reset.
    /// With it, the erased calendar would delete everything on every device; the new session
    /// joins instead and gets it all back.
    #[test]
    fn a_round_from_before_a_new_start_cant_set_the_base() {
        let d = device_with_extras();
        let old = Base { etag: "\"9\"".into(), doc: Doc::from_data(&d) };
        let mut slot = BaseSlot::default();
        let _ = slot.get(|| None);
        let round = slot.session();
        assert!(slot.agree(round, old.clone()));
        slot.stored();
        // Its PUT is out. Reset (turn_off), then Join with the same code (start).
        slot.restart();
        slot.restart();
        assert_ne!(slot.session(), round);
        assert!(!slot.agree(round, old.clone()), "the old round's upload doesn't count");
        assert_eq!(slot.get(|| unreachable!("restart means none")), None);
        assert_eq!(slot.to_store(), None);
        // What the new session's first round does with the erased calendar.
        let fresh = Doc::from_data(&erased(&d));
        let joined = merge(slot.get(|| None).as_ref().map(|b| &b.doc), &fresh, &old.doc, at(16, 12)).doc;
        assert_eq!(joined.events, old.doc.events, "joined: everything comes back");
        let wiped = merge(Some(&old.doc), &fresh, &old.doc, at(16, 12)).doc;
        assert!(wiped.events.is_empty(), "with the old base it would all be deleted");
        // The new session's own rounds do set the base.
        assert!(slot.agree(slot.session(), Base { etag: "\"10\"".into(), doc: joined }));
    }

    /// relay/dev_relay.py (same rules as worker.js) with the app's own curl requests: create,
    /// weak ETags from a proxy, the limits on what may be stored.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn dev_relay_accepts_weak_etags() {
        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("relay/dev_relay.py");
        let have = |c: &str| std::process::Command::new(c).arg("--version").output().is_ok();
        if !have("python3") || !have("curl") || !script.exists() {
            return;
        }
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        struct Kill(std::process::Child);
        impl Drop for Kill {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let _relay = Kill(
            std::process::Command::new("python3")
                .arg("-B")
                .arg(&script)
                .arg(port.to_string())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap(),
        );
        let up = (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(50));
            std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
        });
        assert!(up, "dev relay didn't start");
        let keys = Keys::from_secret(&[3u8; 32]);
        let url = format!("http://127.0.0.1:{port}/v1/box/{}", keys.box_id);
        let auth = ("Authorization".to_string(), format!("Bearer {}", keys.write_token));
        let h = |k: &str, v: &str| (k.to_string(), v.to_string());
        assert_eq!(curl("GET", &url, &[], None).unwrap().status, 404);
        let body = keys.seal(&base_doc()).unwrap();
        // A new box needs If-None-Match: *, a well-formed token and a Mono body.
        assert_eq!(curl("PUT", &url, &[auth.clone()], Some(&body)).unwrap().status, 412);
        assert_eq!(curl("PUT", &url, &[h("Authorization", "Bearer short"), h("If-None-Match", "*")], Some(&body)).unwrap().status, 401);
        assert_eq!(curl("PUT", &url, &[auth.clone(), h("If-None-Match", "*")], Some("<html>")).unwrap().status, 400);
        let made = curl("PUT", &url, &[auth.clone(), h("If-None-Match", "*")], Some(&body)).unwrap();
        assert_eq!(made.status, 200);
        let e1 = made.etag.unwrap();
        // What a device behind a compressing CDN sends back: W/"…".
        let weak = format!("W/{e1}");
        assert_eq!(curl("GET", &url, &[h("If-None-Match", &weak)], None).unwrap().status, 304);
        let got = curl("GET", &url, &[], None).unwrap();
        assert_eq!(keys.open(&got.body).unwrap(), base_doc());
        let mut next = base_doc();
        next.events[0].title = "Dentist (moved)".into();
        let put = curl("PUT", &url, &[auth.clone(), h("If-Match", &weak)], Some(&keys.seal(&next).unwrap())).unwrap();
        assert_eq!(put.status, 200, "a weak If-Match names the same version");
        assert_ne!(put.etag.as_deref(), Some(e1.as_str()));
        // The old version is gone: a stale If-Match is refused, so is a blind overwrite.
        assert_eq!(curl("PUT", &url, &[auth.clone(), h("If-Match", &e1)], Some(&body)).unwrap().status, 412);
        assert_eq!(curl("PUT", &url, &[auth.clone()], Some(&body)).unwrap().status, 412);
        assert_eq!(curl("PUT", &url, &[h("Authorization", &format!("Bearer {}", Keys::from_secret(&[4u8; 32]).write_token)), h("If-Match", put.etag.as_deref().unwrap())], Some(&body)).unwrap().status, 401);
    }

    #[test]
    fn qr_code_svg() {
        let link = format!("https://mono.example/web/#sync={}&r=https%3A%2F%2Frelay.example", new_secret().unwrap());
        let svg = qr_svg(&link).unwrap();
        assert!(svg.starts_with("<svg") && svg.contains("currentColor") && svg.contains("viewBox=\"0 0 "));
        // Version 7 or so at ECC M: under 60 modules with the quiet zone.
        let size: usize = svg.split("viewBox=\"0 0 ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
        assert!((29..70).contains(&size), "{size}");
        // A quiet zone of 4 light modules all round: no dark run starts or ends in it.
        for run in svg.split('M').skip(1) {
            let mut n = run.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).map(|s| s.parse::<usize>().unwrap());
            let (x, y, len) = (n.next().unwrap(), n.next().unwrap(), n.next().unwrap());
            assert!(x >= 4 && y >= 4 && x + len <= size - 4 && y < size - 4, "{run}");
        }
    }

    #[test]
    fn http_replies_from_curl() {
        let raw = b"HTTP/1.1 100 Continue\r\n\r\nHTTP/2 200\r\ncontent-type: text/plain\r\nETag: \"e1\"\r\n\r\nm1.body";
        let r = parse_http(raw).unwrap();
        assert_eq!((r.status, r.etag.as_deref(), r.body.as_str()), (200, Some("\"e1\""), "m1.body"));
        let r = parse_http(b"HTTP/1.1 200 Connection established\r\n\r\nHTTP/1.1 304 Not Modified\r\netag: \"e2\"\r\n\r\n").unwrap();
        assert_eq!((r.status, r.etag.as_deref(), r.body.as_str()), (304, Some("\"e2\""), ""));
        assert_eq!(parse_http(b"HTTP/1.1 404 Not Found\r\n\r\nempty\n").unwrap().status, 404);
        assert!(parse_http(b"garbage").is_none());
    }

    /// The real curl against a tiny local server: the method, the headers (the write token
    /// arrives, though not on curl's command line), the body and the reply all make it.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn curl_talks_to_a_relay() {
        use std::io::{BufRead, BufReader, Read, Write};
        if crate::platform::curl().arg("--version").output().is_err() {
            return;
        }
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let mut seen = vec![];
            for _ in 0..2 {
                let (s, _) = listener.accept().unwrap();
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut head = String::new();
                let mut len = 0;
                loop {
                    let mut line = String::new();
                    r.read_line(&mut line).unwrap();
                    if line == "\r\n" || line.is_empty() {
                        break;
                    }
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                    head.push_str(&line);
                }
                let mut body = vec![0u8; len];
                r.read_exact(&mut body).unwrap();
                let reply = if head.starts_with("PUT") {
                    "HTTP/1.1 200 OK\r\nETag: \"v2\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                } else {
                    "HTTP/1.1 200 OK\r\nETag: \"v1\"\r\nContent-Length: 7\r\nConnection: close\r\n\r\nm1.abcd".to_string()
                };
                (&s).write_all(reply.as_bytes()).unwrap();
                seen.push((head, String::from_utf8(body).unwrap()));
            }
            seen
        });
        let url = format!("http://127.0.0.1:{port}/v1/box/00ff");
        let got = curl("GET", &url, &[("If-None-Match".into(), "\"v0\"".into())], None).unwrap();
        assert_eq!((got.status, got.etag.as_deref(), got.body.as_str()), (200, Some("\"v1\""), "m1.abcd"));
        let headers = vec![("Authorization".to_string(), "Bearer tok\"en".to_string()), ("If-Match".to_string(), "\"v1\"".to_string())];
        let put = curl("PUT", &url, &headers, Some("m1.payload")).unwrap();
        assert_eq!((put.status, put.etag.as_deref()), (200, Some("\"v2\"")));
        let seen = server.join().unwrap();
        assert!(seen[0].0.starts_with("GET /v1/box/00ff ") && seen[0].0.contains("If-None-Match: \"v0\""));
        assert!(seen[1].0.starts_with("PUT /v1/box/00ff "), "{}", seen[1].0);
        assert!(seen[1].0.contains("Authorization: Bearer tok\"en") && seen[1].0.contains("If-Match: \"v1\""));
        assert!(!seen[1].0.to_ascii_lowercase().contains("expect:"));
        assert_eq!(seen[1].1, "m1.payload");
        // Nobody listening: a network error, not a hang.
        drop(seen);
        let closed = curl("GET", &format!("http://127.0.0.1:{port}/v1/box/00ff"), &[], None).unwrap();
        assert_eq!(closed.status, 0);
    }
}
