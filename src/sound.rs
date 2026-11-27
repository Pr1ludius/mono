//! Interface sounds. Three built-in packs — Soft (the original), Crystal and Wood — are
//! synthesised with Web Audio in `sound.js` (no audio files), and every sound can instead be
//! a file of the user's own (stored as media "snd-<sound>", see `platform`), or nothing.
//! Works in the browser and in the desktop webview.
//!
//! Loudness: every pack's version of a sound is within 1.5 dB of Soft's (loudest 400 ms,
//! K-weighted, measured from offline renders), and a file of your own is levelled to the
//! same loudness when it is decoded. The notification sounds in assets/sounds/ (macOS, for
//! reminders and the morning summary while Mono is closed) are the same renders of
//! `reminder` / `summary`, levelled like macOS's own alert sounds (−25 / −30 LUFS) and
//! saved as IMA4 CAF.

use crate::model::{Settings, SoundChoice, SoundPrefs, SoundSource};
use dioxus::prelude::*;

const ENGINE: &str = include_str!("sound.js");

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sound {
    /// Task or event ticked off.
    Complete,
    /// Un-ticking.
    Uncheck,
    /// Something new appears.
    Create,
    /// Something removed.
    Delete,
    /// A drag lands.
    Drop,
    /// Theme, palette or project mode switched.
    Theme,
    /// A reminder fires.
    Reminder,
    /// Changes from another device arrived (sync).
    Update,
    /// The morning summary appears.
    Summary,
}

impl Sound {
    pub const ALL: [Sound; 9] = [
        Sound::Complete,
        Sound::Uncheck,
        Sound::Create,
        Sound::Delete,
        Sound::Drop,
        Sound::Theme,
        Sound::Reminder,
        Sound::Update,
        Sound::Summary,
    ];
    /// The name in the settings and in `sound.js`.
    pub fn name(self) -> &'static str {
        match self {
            Sound::Complete => "complete",
            Sound::Uncheck => "uncheck",
            Sound::Create => "create",
            Sound::Delete => "delete",
            Sound::Drop => "drop",
            Sound::Theme => "theme",
            Sound::Reminder => "reminder",
            Sound::Update => "update",
            Sound::Summary => "summary",
        }
    }
    /// Where the user's own file for this sound is kept.
    pub fn media_key(self) -> String {
        crate::platform::sound_media_key(self.name())
    }
}

/// The largest sound file accepted.
pub const MAX_BYTES: u64 = 10 * 1024 * 1024;
/// A file plays for at most this long, its last 0.6 s fading out (`CAP` in sound.js).
pub const MAX_SECS: f32 = 30.0;

pub fn too_big(bytes: u64) -> bool {
    bytes > MAX_BYTES
}

/// Kinds of sound file Mono takes (whether this browser can play it is found out by decoding).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AudioKind {
    Mp3,
    /// Raw AAC (ADTS).
    Aac,
    /// MPEG-4 audio: .m4a, .m4b, .mp4.
    M4a,
    Wav,
    Aiff,
    Caf,
    /// Ogg: Vorbis, Opus (or FLAC inside).
    Ogg,
    Flac,
    WebM,
}

/// Recognise a sound file by its first bytes. The name only tells apart what an ID3 tag hides
/// (MP3 mostly, sometimes AAC or FLAC). None = not a sound file.
pub fn sniff(head: &[u8], name: &str) -> Option<AudioKind> {
    let at = |i: usize, s: &[u8]| head.get(i..i + s.len()) == Some(s);
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    if at(0, b"ID3") {
        return Some(match ext.as_str() {
            "flac" => AudioKind::Flac,
            "aac" => AudioKind::Aac,
            _ => AudioKind::Mp3,
        });
    }
    if (at(0, b"RIFF") || at(0, b"RF64")) && at(8, b"WAVE") {
        return Some(AudioKind::Wav);
    }
    if at(0, b"FORM") && (at(8, b"AIFF") || at(8, b"AIFC")) {
        return Some(AudioKind::Aiff);
    }
    if at(0, b"caff") {
        return Some(AudioKind::Caf);
    }
    if at(0, b"OggS") {
        return Some(AudioKind::Ogg);
    }
    if at(0, b"fLaC") {
        return Some(AudioKind::Flac);
    }
    if at(0, &[0x1A, 0x45, 0xDF, 0xA3]) {
        return Some(AudioKind::WebM);
    }
    if at(4, b"ftyp") {
        // Pictures in the same container (HEIC, AVIF) are not sounds.
        let brand = head.get(8..12).unwrap_or(&[]);
        return match brand {
            b"heic" | b"heix" | b"hevc" | b"heim" | b"heis" | b"mif1" | b"msf1" | b"avif" | b"avis" => None,
            _ => Some(AudioKind::M4a),
        };
    }
    // MPEG frame sync: 11 bits set. Layer bits 00 = AAC in ADTS, otherwise MP3 (layer I–III).
    if let (Some(&a), Some(&b)) = (head.first(), head.get(1)) {
        if a == 0xFF && b & 0xE0 == 0xE0 {
            if b & 0xF6 == 0xF0 {
                return Some(AudioKind::Aac);
            }
            if b & 0x06 != 0 && b & 0x18 != 0x08 {
                return Some(AudioKind::Mp3);
            }
        }
    }
    None
}

/// What `sound.js` plays for `s` (its `S.play` spec). `from`: a source to use instead of the
/// settings' (previews of a pack).
pub fn spec(p: &SoundPrefs, s: Sound, from: Option<SoundSource>) -> serde_json::Value {
    let n = s.name();
    let (kind, pack, rev) = match from.unwrap_or_else(|| p.source(n)) {
        SoundSource::Pack(pk) => ("pack", pk, 0),
        // A file that can't be played gives way to the chosen pack's version.
        SoundSource::File(rev) => ("file", p.pack, rev),
        SoundSource::Off => ("off", p.pack, 0),
    };
    let key = s.media_key();
    let url = if kind == "file" { crate::platform::media_url(&key, rev) } else { None };
    serde_json::json!({ "n": n, "k": kind, "p": pack.key(), "v": p.gain(n), "key": key, "rev": rev, "url": url })
}

/// Changes from another device sound at most this often.
pub const UPDATE_GAP_MS: f64 = 10_000.0;

/// May a sound that was last played at `last` (steady ms) play again at `now`?
pub fn rested(last: Option<f64>, now: f64, gap_ms: f64) -> bool {
    last.is_none_or(|l| now - l >= gap_ms || now < l)
}

/// Is this sound something the user chose to hear (not "None", and not at volume 0)?
pub fn audible(p: &SoundPrefs, s: Sound) -> bool {
    p.source(s.name()) != SoundSource::Off && p.gain(s.name()) > 0.0
}

/// The engine's script (with IndexedDB for files on the web).
fn engine_js() -> String {
    format!("{}\n{ENGINE}\n{}", crate::platform::IDB_JS, ambient_base_js())
}

/// Install the engine once (cheap; safe to call repeatedly).
pub fn install() {
    document::eval(&engine_js());
}

/// With sounds on: the audio engine starts once ahead of the first sound, silently, when the
/// page is at rest (its very first start blocks the page for ~150 ms in WebKit, which froze the
/// animation the first sound goes with; sound.js `warm`). Cheap; safe to call repeatedly.
pub fn warm() {
    document::eval("window.__mono_sound && window.__mono_sound.warm && window.__mono_sound.warm();");
}

fn fire(spec: &serde_json::Value) {
    // Before the engine is there (it is installed at start), the sound waits for it.
    document::eval(&format!(
        "const s={spec};if(window.__mono_sound)window.__mono_sound.play(s);else(window.__monoSndQ=window.__monoSndQ||[]).push(s);"
    ));
}

/// Play a sound if sounds are on.
pub fn play(s: &Settings, sound: Sound) {
    if !s.sound {
        return;
    }
    fire(&spec(&s.sounds, sound, None));
}

/// The morning summary sounds once, though its card and its notification may both come.
pub const SUMMARY_GAP_MS: f64 = 10.0 * 60_000.0;

thread_local! {
    static LAST_UPDATE: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
    static LAST_SUMMARY: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}

/// Has `gap_ms` passed since `cell` last let a sound through? (Then it counts this one.)
fn take_turn(cell: &'static std::thread::LocalKey<std::cell::Cell<Option<f64>>>, gap_ms: f64) -> bool {
    let now = crate::platform::mono_ms();
    cell.with(|l| {
        let ok = rested(l.get(), now, gap_ms);
        if ok {
            l.set(Some(now));
        }
        ok
    })
}

/// Changes from another device were applied (at most once per [`UPDATE_GAP_MS`]).
pub fn play_update(s: &Settings) {
    if s.sound && audible(&s.sounds, Sound::Update) && take_turn(&LAST_UPDATE, UPDATE_GAP_MS) {
        play(s, Sound::Update);
    }
}

/// The morning summary appeared: its card, or (`notified`) the notification Mono posts itself.
/// A browser shows that notification only with permission; without, no sound comes either.
pub fn play_summary(s: &Settings, notified: bool) {
    if !(s.sound && audible(&s.sounds, Sound::Summary)) || !take_turn(&LAST_SUMMARY, SUMMARY_GAP_MS) {
        return;
    }
    let mut v = spec(&s.sounds, Sound::Summary, None);
    if notified && cfg!(target_arch = "wasm32") {
        v["if"] = "notify".into();
    }
    fire(&v);
}

/// Why a preview didn't play what was asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Problem {
    /// The file is gone (browser data cleared, say): the pack's version played.
    Missing,
    /// The file can't be decoded here: the pack's version played.
    Undecodable,
}

/// Play sound `s` now, sounds on or off (Settings' ▶). `from`: a source other than the
/// settings' (a pack card).
pub async fn preview(p: &SoundPrefs, s: Sound, from: Option<SoundSource>) -> Result<(), Problem> {
    let js = format!("return window.__mono_sound ? await window.__mono_sound.play({}) : 'mute';", spec(p, s, from));
    match document::eval(&js).join::<String>().await.as_deref() {
        Ok("missing") => Err(Problem::Missing),
        Ok("decode") => Err(Problem::Undecodable),
        _ => Ok(()),
    }
}

/// End a preview that is still playing.
pub fn stop(s: Sound) {
    document::eval(&format!("window.__mono_sound && window.__mono_sound.stop('{}');", s.name()));
}

/// Make the chosen file sound `s`. Ok = its length in seconds; Err = a message for the user.
/// The file goes straight from the file input into storage (IndexedDB on the web, a file next
/// to the data on the desktop) and is decoded by the webview — it never passes through the
/// app's own memory.
pub async fn choose(app: crate::state::App, s: Sound, f: dioxus::html::FileData, input_id: &str) -> Result<f32, &'static str> {
    use crate::platform;
    let t = app.t();
    if too_big(f.size()) {
        return Err(t.snd_too_big);
    }
    let head = crate::ui::backdrop::file_head(&f, input_id).await;
    sniff(&head, &f.name()).ok_or(t.snd_not_audio)?;
    let key = s.media_key();
    let rev = (platform::random_u64() as u32).max(1);
    let target = serde_json::json!({ "n": s.name(), "key": key, "rev": rev });
    // Decode it first (an old file stays until the new one is known to play), keep it decoded.
    // A file longer than 30 s is kept as just what plays of it (see `S.trimmed`): on the web
    // handed to `save_media_from_input`, on the desktop sent back (base64) to be written.
    let probe = |source: serde_json::Value| async move {
        let mut ev = document::eval(
            "const [src, spec] = await dioxus.recv();
             const S = window.__mono_sound;
             const prep = (window.__monoMediaPrep = window.__monoMediaPrep || {});
             delete prep[spec.key];
             let data = null, url = null, own = false;
             try {
               if (src.url) { url = src.url; const r = await fetch(src.url); if (r.ok) data = await r.arrayBuffer(); }
               else {
                 const el = document.getElementById(src.input); const f = el && el.files && el.files[0];
                 if (f) { url = URL.createObjectURL(f); own = true; data = await f.arrayBuffer(); }
               }
             } catch (e) {}
             let r = { ok: false, e: 'decode' };
             try { if (S && data) r = await S.probe(data, url); } catch (e) {} finally { if (own) URL.revokeObjectURL(url); }
             let wav = '';
             if (r.ok) {
               const cut = S.trimmed(S.keep(spec, r.buf));
               if (cut && src.url) {
                 wav = await new Promise((res) => {
                   const fr = new FileReader();
                   fr.onload = () => res(String(fr.result).split(',')[1] || '');
                   fr.onerror = () => res('');
                   fr.readAsDataURL(cut);
                 });
               } else if (cut) prep[spec.key] = cut;
             }
             dioxus.send({ secs: r.ok ? r.secs : -1, e: r.e || '', wav });",
        );
        if ev.send((source, target)).is_err() {
            return Err(t.snd_cant_play);
        }
        let p: Probed = ev.recv().await.map_err(|_| t.snd_cant_play)?;
        match (p.secs > 0.0, p.e.as_str()) {
            (true, _) => Ok((p.secs as f32, p.wav)),
            (false, "long") => Err(t.snd_too_long),
            _ => Err(t.snd_cant_play),
        }
    };
    #[cfg(target_arch = "wasm32")]
    let secs = {
        let (secs, _) = probe(serde_json::json!({ "input": input_id })).await?;
        match platform::save_media_from_input(&key, input_id).await {
            Ok(()) => secs,
            Err(e) => {
                forget(s);
                return Err(match e {
                    platform::MediaSaveError::NoRoom => t.snd_no_room,
                    platform::MediaSaveError::Private => t.files_private,
                    platform::MediaSaveError::Failed => t.snd_save_failed,
                });
            }
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    let secs = {
        let path = f.path();
        if path.as_os_str().is_empty() {
            return Err(t.snd_save_failed);
        }
        let tmp = format!("{key}-new");
        let failed = |e| if e == platform::MediaSaveError::NoRoom { t.snd_no_room } else { t.snd_save_failed };
        platform::save_media_file(&tmp, &path).map_err(failed)?;
        let (secs, wav) = match probe(serde_json::json!({ "url": platform::media_url(&tmp, rev) })).await {
            Ok(x) => x,
            Err(msg) => {
                platform::remove_media(&tmp);
                return Err(msg);
            }
        };
        // Only what plays of a long file is kept.
        if let Some(bytes) = (!wav.is_empty()).then(|| platform::base64_decode(&wav)).flatten() {
            if let Err(e) = platform::save_media_bytes(&tmp, &bytes) {
                platform::remove_media(&tmp);
                forget(s);
                return Err(failed(e));
            }
        }
        if !platform::rename_media(&tmp, &key) {
            platform::remove_media(&tmp);
            forget(s);
            return Err(t.snd_save_failed);
        }
        secs
    };
    let name = f.name();
    crate::state::user_changed();
    let mut data = app.data;
    data.write().settings.sounds.edit(s.name(), move |slot| {
        slot.choice = SoundChoice::File;
        slot.file = name;
        slot.secs = secs;
        slot.rev = rev;
    });
    Ok(secs)
}

/// What the page found out about a chosen file (see `choose`).
#[derive(serde::Deserialize)]
struct Probed {
    /// Its length; ≤ 0 when it can't be used.
    secs: f64,
    /// Why not: "long", or anything else for "can't be played here".
    #[serde(default)]
    e: String,
    /// Desktop: the shortened file to keep instead (base64 WAV), if it is longer than 30 s.
    #[serde(default)]
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    wav: String,
}

/// Forget the decoded copy of sound `s`'s file.
fn forget(s: Sound) {
    document::eval(&format!("window.__mono_sound && window.__mono_sound.forget('{}');", s.media_key()));
}

/// Remove the user's file of sound `s` (it plays the pack's version again).
pub fn remove_file(app: crate::state::App, s: Sound) {
    crate::platform::remove_media(&s.media_key());
    forget(s);
    crate::state::user_changed();
    let mut data = app.data;
    data.write().settings.sounds.edit(s.name(), |slot| {
        slot.file.clear();
        slot.secs = 0.0;
        slot.rev = 0;
        if slot.choice == SoundChoice::File {
            slot.choice = SoundChoice::Pack;
        }
    });
}

/// "0:03", "1:12".
pub fn fmt_secs(secs: f32) -> String {
    let s = secs.max(0.0).round() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

// ---------------------------------------------------------------------------
// Focus sounds (round 15)
// ---------------------------------------------------------------------------

/// Ambient sounds for the focus timer, played by sound.js (`__mono_amb`) on an audio context
/// of their own that keeps playing while Mono is hidden: eight field recordings (looped,
/// public domain / CC0, credited in NOTICE.md and About) and brown noise made in code.
/// Chosen in the Focus timer widget and in Now mode (`WidgetPrefs::focus_sound`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ambient {
    Rain,
    /// Steady rain with distant, rolling thunder.
    Thunder,
    Waves,
    /// A small mountain stream.
    Stream,
    /// A daytime forest: birds and light wind.
    Forest,
    /// A meadow at night: crickets.
    Night,
    /// A crackling wood fire.
    Fire,
    /// The murmur of a coffee shop.
    Cafe,
    Brown,
}

impl Ambient {
    pub const ALL: [Ambient; 9] =
        [Ambient::Rain, Ambient::Thunder, Ambient::Waves, Ambient::Stream, Ambient::Forest, Ambient::Night, Ambient::Fire, Ambient::Cafe, Ambient::Brown];
    /// The name in the settings and in `sound.js`.
    pub fn key(self) -> &'static str {
        match self {
            Ambient::Rain => "rain",
            Ambient::Thunder => "thunder",
            Ambient::Waves => "waves",
            Ambient::Stream => "stream",
            Ambient::Forest => "forest",
            Ambient::Night => "night",
            Ambient::Fire => "fire",
            Ambient::Cafe => "cafe",
            Ambient::Brown => "brown",
        }
    }
    /// None for "" (no sound) and for anything this version doesn't know.
    pub fn from_key(k: &str) -> Option<Ambient> {
        Ambient::ALL.into_iter().find(|a| a.key() == k)
    }
    pub fn label(self, t: &crate::i18n::Tr) -> &'static str {
        match self {
            Ambient::Rain => t.fs_rain,
            Ambient::Thunder => t.fs_thunder,
            Ambient::Waves => t.fs_waves,
            Ambient::Stream => t.fs_stream,
            Ambient::Forest => t.fs_forest,
            Ambient::Night => t.fs_night,
            Ambient::Fire => t.fs_fire,
            Ambient::Cafe => t.fs_cafe,
            Ambient::Brown => t.fs_brown,
        }
    }
    /// The recording's file name (`<name>.m4a`), None for brown noise.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn file(self) -> Option<&'static str> {
        match self {
            Ambient::Brown => None,
            Ambient::Fire => Some("fireplace"),
            a => Some(a.key()),
        }
    }
}

/// The recordings' files, for the apps' handler (`/<AMBIENT_ROUTE>/<file>`).
#[cfg(not(target_arch = "wasm32"))]
pub const AMBIENT_ROUTE: &str = "mono-amb";

/// Desktop: the page fetches the recordings from `/mono-amb/<file>`; the web from ./sounds/.
fn ambient_base_js() -> String {
    #[cfg(not(target_arch = "wasm32"))]
    let base = format!("/{AMBIENT_ROUTE}/");
    #[cfg(target_arch = "wasm32")]
    let base = "./sounds/".to_string();
    format!("if (window.__mono_amb) window.__mono_amb.base = '{base}';")
}

/// Desktop: serve the recordings from the app's own files (Mono.app/Contents/Resources/ambient,
/// or `ambient\` beside Mono.exe). Only the eight known names; nothing else is reachable.
#[cfg(feature = "desktop")]
pub fn use_ambient_handler() {
    use dioxus::desktop::wry::http::{header, Response, StatusCode};
    dioxus::desktop::use_asset_handler(AMBIENT_ROUTE, |req, responder| {
        let name = req.uri().path().rsplit('/').next().unwrap_or("").trim_end_matches(".m4a").to_string();
        std::thread::spawn(move || {
            let file = Ambient::ALL.into_iter().filter_map(Ambient::file).find(|f| *f == name);
            let body = file.and_then(crate::platform::ambient_file).and_then(|p| std::fs::read(p).ok());
            let res = match body {
                Some(b) => Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, "audio/mp4")
                    .header(header::CONTENT_LENGTH, b.len().to_string())
                    .body(b),
                None => Response::builder().status(StatusCode::NOT_FOUND).body(Vec::new()),
            };
            responder.respond(res.unwrap_or_default());
        });
    });
}

/// Fades in and out of focus sounds, seconds.
pub const AMBIENT_FADE: f64 = 1.5;

/// The engine's volume (0…1, which it squares) for the 0–100 setting.
pub fn ambient_level(vol: u8) -> f64 {
    vol.min(100) as f64 / 100.0
}

/// The engine's call for `a`: fade in (or over from what plays) and play on, or (`secs`) fade
/// out and end that many seconds from now, at the focus session's end, on the audio clock,
/// even if the page's timers are held back meanwhile.
fn ambient_js(a: Ambient, vol: u8, fade: f64, secs: Option<f64>) -> String {
    let secs = secs.filter(|s| s.is_finite() && *s > 0.0).map_or_else(|| "null".to_string(), |s| format!("{s:.3}"));
    format!(
        "return window.__mono_amb ? await window.__mono_amb.play('{}', {:.3}, {fade:.2}, {secs}) : 'mute';",
        a.key(),
        ambient_level(vol)
    )
}

/// What became of a focus sound asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AmbientStart {
    /// Playing (or overtaken by a later play or stop).
    Ok,
    /// The browser waits for a click before it allows sound (after a reload, say): it starts
    /// with the next click then.
    Click,
    /// Its recording couldn't be fetched or decoded (offline before it was ever played, a file
    /// missing beside the app, a browser without AAC): nothing new plays.
    Failed,
}

fn ambient_start(res: Result<&str, ()>) -> AmbientStart {
    match res {
        Ok("ok") => AmbientStart::Ok,
        Ok("mute") => AmbientStart::Click,
        _ => AmbientStart::Failed,
    }
}

/// Play focus sound `a`.
pub async fn ambient_play(a: Ambient, vol: u8, fade: f64, secs: Option<f64>) -> AmbientStart {
    let res = document::eval(&ambient_js(a, vol, fade, secs)).join::<String>().await;
    ambient_start(res.as_deref().map_err(|_| ()))
}

/// Fade the focus sound out (no-op when none plays).
pub fn ambient_stop(fade: f64) {
    document::eval(&format!("window.__mono_amb && window.__mono_amb.stop({fade:.2});"));
}

/// Change the focus sound's volume as it plays.
pub fn ambient_volume(vol: u8) {
    document::eval(&format!("window.__mono_amb && window.__mono_amb.volume({:.3});", ambient_level(vol)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SoundPack;

    fn with(prefix: &[u8]) -> Vec<u8> {
        let mut v = prefix.to_vec();
        v.resize(64, 0);
        v
    }

    #[test]
    fn recognises_sound_files_by_their_bytes() {
        assert_eq!(sniff(&with(b"ID3\x04\0"), "song.mp3"), Some(AudioKind::Mp3));
        assert_eq!(sniff(&with(b"ID3\x03\0"), "a.FLAC"), Some(AudioKind::Flac), "an ID3 tag in front of FLAC");
        assert_eq!(sniff(&with(&[0xFF, 0xFB, 0x90, 0x64]), "x"), Some(AudioKind::Mp3), "MPEG-1 layer III frame");
        assert_eq!(sniff(&with(&[0xFF, 0xF3, 0x48, 0xC4]), "x"), Some(AudioKind::Mp3), "MPEG-2 layer III frame");
        assert_eq!(sniff(&with(&[0xFF, 0xF1, 0x50, 0x80]), "x"), Some(AudioKind::Aac), "ADTS AAC");
        assert_eq!(sniff(&with(&[0xFF, 0xF9, 0x50, 0x80]), "x"), Some(AudioKind::Aac), "ADTS AAC (MPEG-2)");
        assert_eq!(sniff(&with(b"RIFF\0\0\0\0WAVEfmt "), "a.wav"), Some(AudioKind::Wav));
        assert_eq!(sniff(&with(b"RIFF\0\0\0\0WEBPVP8 "), "a.wav"), None, "a WebP picture is not a sound, whatever its name");
        assert_eq!(sniff(&with(b"FORM\0\0\0\0AIFFCOMM"), ""), Some(AudioKind::Aiff));
        assert_eq!(sniff(&with(b"FORM\0\0\0\0AIFCFVER"), ""), Some(AudioKind::Aiff));
        assert_eq!(sniff(&with(b"caff\0\x01\0\0desc"), "Ping.caf"), Some(AudioKind::Caf));
        assert_eq!(sniff(&with(b"OggS\0\x02"), "voice.opus"), Some(AudioKind::Ogg));
        assert_eq!(sniff(&with(b"fLaC\0\0\0\x22"), ""), Some(AudioKind::Flac));
        assert_eq!(sniff(&with(&[0x1A, 0x45, 0xDF, 0xA3]), "a.webm"), Some(AudioKind::WebM));
        assert_eq!(sniff(&with(b"\0\0\0\x20ftypM4A "), "a.m4a"), Some(AudioKind::M4a));
        assert_eq!(sniff(&with(b"\0\0\0\x1cftypisom"), "clip.mp4"), Some(AudioKind::M4a));
        // Not sounds.
        assert_eq!(sniff(&with(b"\0\0\0\x18ftypheic"), "IMG.HEIC"), None);
        assert_eq!(sniff(&with(b"GIF89a"), "a.mp3"), None);
        assert_eq!(sniff(&with(&[0xFF, 0xD8, 0xFF, 0xE0]), "a.mp3"), None, "a JPEG");
        assert_eq!(sniff(&with(b"%PDF-1.7"), "a.wav"), None);
        assert_eq!(sniff(&with(b"MThd\0\0\0\x06"), "tune.mid"), None, "MIDI has no sound of its own");
        assert_eq!(sniff(b"", "a.mp3"), None);
        assert_eq!(sniff(b"RIF", "a.wav"), None, "too short to tell");
    }

    /// Longer files are turned away (they are decoded whole before the cut): `MAX_LEN` in sound.js.
    const MAX_FILE_SECS: u32 = 600;

    #[test]
    fn size_and_length_caps() {
        assert!(!too_big(1));
        assert!(!too_big(MAX_BYTES));
        assert!(too_big(MAX_BYTES + 1));
        assert_eq!(MAX_BYTES, 10 << 20, "the limit the hint text names");
        assert!(ENGINE.contains("const CAP = 30,") && MAX_SECS == 30.0, "sound.js and the texts cap files at 30 s");
        assert!(ENGINE.contains(&format!("const MAX_LEN = {MAX_FILE_SECS};")), "sound.js turns away files over 10 minutes");
        for lang in crate::model::Lang::ALL {
            let t = &crate::i18n::locale(lang).tr;
            assert!(t.snd_formats.contains("10") && t.snd_too_big.contains("10"), "{lang:?}");
            assert!(t.snd_formats.contains("30"), "{lang:?}");
            assert!(t.snd_too_long.contains(&(MAX_FILE_SECS / 60).to_string()), "{lang:?} names the 10 minutes");
        }
        assert_eq!(fmt_secs(3.4), "0:03");
        assert_eq!(fmt_secs(72.0), "1:12");
        assert_eq!(fmt_secs(-1.0), "0:00");
    }

    #[test]
    fn every_sound_is_in_every_pack() {
        for s in Sound::ALL {
            let case = format!("case '{}':", s.name());
            assert_eq!(ENGINE.matches(&case).count(), 3, "{s:?} in each of the three packs");
            assert!(ENGINE.contains(&format!("{}: -", s.name())), "{s:?} has a loudness target for files");
        }
        for p in SoundPack::ALL {
            assert!(ENGINE.contains(&format!("    {}: {{", p.key())), "{p:?} in sound.js");
        }
    }

    #[test]
    fn what_the_engine_is_asked_to_play() {
        let mut p = SoundPrefs::default();
        let v = spec(&p, Sound::Complete, None);
        assert_eq!(v["k"], "pack");
        assert_eq!(v["p"], "soft");
        assert_eq!(v["v"], 1.0, "the default volume leaves the sounds as they were");
        assert_eq!(v["key"], "snd-complete");
        assert!(v["url"].is_null());

        p.pack = SoundPack::Wood;
        p.edit("reminder", |s| s.choice = crate::model::SoundChoice::Built(SoundPack::Crystal));
        assert_eq!(spec(&p, Sound::Reminder, None)["p"], "crystal");
        assert_eq!(spec(&p, Sound::Complete, None)["p"], "wood");

        // Your file: played from storage; the chosen pack is its stand-in.
        p.edit("update", |s| {
            s.choice = SoundChoice::File;
            s.rev = 7;
            s.file = "ping.wav".into();
        });
        let v = spec(&p, Sound::Update, None);
        assert_eq!((v["k"].as_str(), v["p"].as_str(), v["rev"].as_u64()), (Some("file"), Some("wood"), Some(7)));
        #[cfg(not(target_arch = "wasm32"))]
        assert_eq!(v["url"], "/mono-media/snd-update?v=7");

        // A pack card's preview.
        assert_eq!(spec(&p, Sound::Update, Some(SoundSource::Pack(SoundPack::Soft)))["k"], "pack");

        p.edit("drop", |s| s.choice = SoundChoice::Off);
        assert_eq!(spec(&p, Sound::Drop, None)["k"], "off");
        assert!(!audible(&p, Sound::Drop));
        p.volume = 50;
        p.edit("theme", |s| s.volume = 150);
        let g = spec(&p, Sound::Theme, None)["v"].as_f64().unwrap();
        assert!((g - 0.25 * 2.25).abs() < 1e-6, "{g}");
        p.edit("summary", |s| s.volume = 0);
        assert!(!audible(&p, Sound::Summary));
        assert!(audible(&p, Sound::Complete));
    }

    #[test]
    fn updates_sound_at_most_every_ten_seconds() {
        assert!(rested(None, 0.0, UPDATE_GAP_MS));
        assert!(!rested(Some(1000.0), 5000.0, UPDATE_GAP_MS));
        assert!(!rested(Some(1000.0), 10_999.0, UPDATE_GAP_MS));
        assert!(rested(Some(1000.0), 11_000.0, UPDATE_GAP_MS));
        assert!(rested(Some(9e9), 5.0, UPDATE_GAP_MS), "a clock that went back doesn't keep it quiet forever");
    }

    #[test]
    fn every_focus_sound_is_in_the_engine() {
        for a in Ambient::ALL {
            assert_eq!(Ambient::from_key(a.key()), Some(a));
            assert!(ENGINE.contains(&format!("    {}: {{\n      level: ", a.key())), "{a:?} in sound.js");
            for lang in crate::model::Lang::ALL {
                assert!(!a.label(&crate::i18n::locale(lang).tr).is_empty(), "{a:?} named in {lang:?}");
            }
        }
        assert_eq!(Ambient::from_key(""), None, "no sound");
        assert_eq!(Ambient::from_key("ocean"), None, "a sound of a later version");
        // Every recording has its file in the app and on the web (build.sh, build-desktop.sh).
        for a in Ambient::ALL {
            if let Some(f) = a.file() {
                let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sounds/ambient").join(format!("{f}.m4a"));
                assert!(p.is_file(), "{a:?}: {} missing", p.display());
                assert!(ENGINE.contains(&format!("rec('{f}', ")), "{a:?}'s recording in sound.js");
            }
        }
        assert_eq!(Ambient::Fire.file(), Some("fireplace"), "the key stays `fire` for older settings");
        assert_eq!(Ambient::Brown.file(), None, "made in code");
        // The focus sounds keep playing while the window is hidden: their context is not the
        // one that sleeps on `visibilitychange`.
        let amb = &ENGINE[ENGINE.find("window.__mono_amb) return;").expect("the focus sound engine")..];
        assert_eq!(amb.matches(".suspend()").count(), 1, "suspended only when nothing plays (`rest`)");
        assert!(!amb.contains("document.hidden) S.sleep") && !amb.contains("'low-power'") && !amb.contains("'idle'"));
        assert!(amb.contains("if (!A.all.size && !pending() && A.ctx && A.ctx.state === 'running') A.ctx.suspend()"));
        // Every way a play can end without a sound lets the engine rest again (a context left
        // running keeps the audio device, and on a Mac idle sleep, awake).
        let play = &amb[amb.find("A.play = async").unwrap()..amb.find("A.stop = ").unwrap()];
        assert_eq!(play.matches("return 'ok'").count(), 3);
        assert_eq!(play.matches("{ settle(my); return 'ok'; }").count(), 2, "overtaken");
        assert!(play.contains("{ settle(my); arm(); return 'mute'; }"));
        assert!(play.contains("catch (_) { settle(my); return my === A.seq ? 'fail' : 'ok'; }"));
        assert!(amb.contains("else if (A.ctx && !A.all.size) rest();"), "a stop while nothing plays yet");
    }

    #[test]
    fn a_focus_sound_that_fails_is_said_so() {
        assert_eq!(ambient_start(Ok("ok")), AmbientStart::Ok);
        assert_eq!(ambient_start(Ok("mute")), AmbientStart::Click);
        assert_eq!(ambient_start(Ok("fail")), AmbientStart::Failed);
        assert_eq!(ambient_start(Ok("off")), AmbientStart::Failed, "a sound this page doesn't know");
        assert_eq!(ambient_start(Err(())), AmbientStart::Failed, "the call itself failed");
    }

    #[test]
    fn what_the_focus_sound_engine_is_asked() {
        assert_eq!(ambient_level(0), 0.0);
        assert_eq!(ambient_level(55), 0.55);
        assert_eq!(ambient_level(250), 1.0);
        let js = ambient_js(Ambient::Fire, 60, AMBIENT_FADE, Some(1499.25));
        assert!(js.contains("play('fire', 0.600, 1.50, 1499.250)"), "{js}");
        assert!(ambient_js(Ambient::Rain, 60, 1.5, None).contains(", null)"));
        assert!(ambient_js(Ambient::Rain, 60, 1.5, Some(-3.0)).contains(", null)"), "an end in the past: play on");
        assert!(ambient_js(Ambient::Rain, 60, 1.5, Some(f64::NAN)).contains(", null)"));
    }
}
