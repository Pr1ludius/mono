//! What sits behind the glass: the palette's glow, a plain colour, a colour gradient, a photo,
//! or a moving background (GIF / animated WebP drawn frame by frame, or a video, muted unless
//! the look turns its sound on — see backdrop.js). Also the look's other page-wide settings
//! (font, texture, density …) on <html>.

use dioxus::html::FileData;
use dioxus::prelude::*;
use serde::Deserialize;

use crate::model::{Backdrop, Depth, Focus, FontStyle, GridLines, Look, Motion, NowLine, Texture, TodayMark};
use crate::platform;
use crate::state::App;

const BACKDROP_JS: &str = include_str!("backdrop.js");

/// The kind of file chosen as a background.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MediaKind {
    /// A still photo: made smaller and kept like before (JPEG, PNG, HEIC, AVIF, still WebP).
    Still,
    /// Animated GIF (also a single-frame one: drawn the same way).
    Gif,
    /// Animated WebP.
    WebpAnim,
    /// A video, with its type.
    Video(&'static str),
}

impl MediaKind {
    /// The type stored in `Look::media` ("" for a still photo).
    pub fn mime(self) -> &'static str {
        match self {
            MediaKind::Still => "",
            MediaKind::Gif => "image/gif",
            MediaKind::WebpAnim => "image/webp",
            MediaKind::Video(m) => m,
        }
    }
}

/// Recognise a background file by its first bytes (the name only decides between equally
/// plausible video types). None = not something Mono can show.
pub fn sniff(head: &[u8], name: &str) -> Option<MediaKind> {
    let at = |i: usize, s: &[u8]| head.get(i..i + s.len()) == Some(s);
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    if at(0, b"GIF87a") || at(0, b"GIF89a") {
        return Some(MediaKind::Gif);
    }
    if at(0, b"RIFF") && at(8, b"WEBP") {
        // An extended header (VP8X) says whether it is animated.
        let animated = at(12, b"VP8X") && head.get(20).is_some_and(|f| f & 0x02 != 0);
        return Some(if animated { MediaKind::WebpAnim } else { MediaKind::Still });
    }
    if at(0, &[0xFF, 0xD8, 0xFF]) || at(0, &[0x89, b'P', b'N', b'G']) {
        return Some(MediaKind::Still);
    }
    if at(4, b"ftyp") {
        let brand = head.get(8..12).unwrap_or(&[]);
        return match brand {
            b"heic" | b"heix" | b"hevc" | b"heim" | b"heis" | b"mif1" | b"msf1" | b"avif" | b"avis" => Some(MediaKind::Still),
            b"qt  " => Some(MediaKind::Video("video/quicktime")),
            _ if ext == "mov" => Some(MediaKind::Video("video/quicktime")),
            _ => Some(MediaKind::Video("video/mp4")),
        };
    }
    if at(0, &[0x1A, 0x45, 0xDF, 0xA3]) {
        return Some(MediaKind::Video("video/webm"));
    }
    None
}

/// Too big to be a background? Videos up to `platform::MEDIA_MAX_BYTES`, pictures (still or
/// animated) up to `platform::IMAGE_MAX_BYTES`.
pub fn too_big(kind: MediaKind, bytes: u64) -> bool {
    match kind {
        MediaKind::Video(_) => bytes > platform::MEDIA_MAX_BYTES,
        _ => bytes > platform::IMAGE_MAX_BYTES,
    }
}

/// A size as people read it: whole megabytes (at least 1), or whole gigabytes when it is a
/// whole number of them (the 1 GB limit).
pub fn size_text(t: &crate::i18n::Tr, bytes: u64) -> String {
    const MB: u64 = 1 << 20;
    const GB: u64 = 1 << 30;
    if bytes >= GB && bytes % GB == 0 {
        t.size_gb.replace("{n}", &(bytes / GB).to_string())
    } else {
        t.size_mb.replace("{n}", &bytes.div_ceil(MB).max(1).to_string())
    }
}

/// The video limit here, as the hints write it ("1 GB" in the apps, "500 MB" on the web).
pub fn video_limit_text(t: &crate::i18n::Tr) -> String {
    size_text(t, platform::MEDIA_MAX_BYTES)
}

/// A file over this is worth a word about disk space (it is never refused for it).
pub const HEAVY_BYTES: u64 = 300 << 20;

/// What the page found out about the video background it shows (backdrop.js `describe`).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct VideoInfo {
    /// Its file ("bg-1").
    pub key: String,
    pub w: u32,
    pub h: u32,
    /// Frames a second, 0 = not measured (yet).
    pub fps: u32,
    pub bytes: u64,
    /// The codec's four letters ("avc1", "vp09" …), "" = not found.
    pub codec: String,
}

/// Why a video background is heavier than it needs to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heavy {
    /// 4K or more: four times the pixels of 1080p to decode, 30–60 times a second.
    Res4k,
    /// More than 30 frames a second.
    Fps(u32),
    /// A codec the graphics chip often can't decode (the processor does it, at a cost).
    Soft(&'static str),
    /// A big file: only disk space, but worth knowing.
    Disk(u64),
}

/// A codec's name, and whether it is often decoded in software. H.264 and HEVC have hardware
/// decoders in every Mac and PC of the last years; VP8 / VP9 (WebM), AV1 (only the newest
/// chips) and ProRes (made for editing, huge) often don't.
pub fn codec_name(fourcc: &str) -> (&'static str, bool) {
    match fourcc {
        "avc1" | "avc3" => ("H.264", false),
        "hvc1" | "hev1" | "dvh1" | "dvhe" => ("HEVC", false),
        "mp4v" => ("MPEG-4", false),
        "av01" => ("AV1", true),
        "vp09" => ("VP9", true),
        "vp08" => ("VP8", true),
        "apch" | "apcn" | "apcs" | "apco" | "ap4h" | "ap4x" => ("ProRes", true),
        _ => ("", false),
    }
}

impl VideoInfo {
    pub fn heavy(&self) -> Vec<Heavy> {
        let mut v = Vec::new();
        if self.w.max(self.h) >= 3840 || self.w.min(self.h) >= 2160 {
            v.push(Heavy::Res4k);
        }
        // 29.97 and a little measuring noise stay "30".
        if self.fps > 31 {
            v.push(Heavy::Fps(self.fps));
        }
        if let (name, true) = codec_name(&self.codec) {
            v.push(Heavy::Soft(name));
        }
        if self.bytes > HEAVY_BYTES {
            v.push(Heavy::Disk(self.bytes));
        }
        v
    }
    /// "1920 × 1080 · 30 fps · H.264 · 84 MB" (what is known of it).
    pub fn facts(&self, t: &crate::i18n::Tr) -> String {
        let mut parts = Vec::new();
        if self.w > 0 && self.h > 0 {
            parts.push(format!("{}\u{a0}×\u{a0}{}", self.w, self.h));
        }
        if self.fps > 0 {
            parts.push(t.vid_fps.replace("{n}", &self.fps.to_string()));
        }
        let (codec, _) = codec_name(&self.codec);
        if !codec.is_empty() {
            parts.push(codec.to_string());
        }
        if self.bytes > 0 {
            parts.push(size_text(t, self.bytes));
        }
        parts.join(" · ")
    }
    /// The amber line, or None when it is light.
    pub fn warning(&self, t: &crate::i18n::Tr) -> Option<String> {
        let why: Vec<String> = self
            .heavy()
            .into_iter()
            .map(|h| match h {
                Heavy::Res4k => "4K".to_string(),
                Heavy::Fps(n) => t.vid_fps.replace("{n}", &n.to_string()),
                Heavy::Soft(c) => t.vid_soft.replace("{c}", c),
                Heavy::Disk(b) => t.vid_disk.replace("{s}", &size_text(t, b)),
            })
            .collect();
        (!why.is_empty()).then(|| t.vid_heavy.replace("{why}", &why.join(", ")))
    }
}

/// The video background on show and what it is (None: none, or not known yet).
pub static VIDEO_INFO: GlobalSignal<Option<VideoInfo>> = Signal::global(|| None);
/// A chosen background being kept: how far the copy got, percent (the apps; the browser
/// stores it in one go and shows only that it is busy).
pub static SAVING: GlobalSignal<Option<u8>> = Signal::global(|| None);

/// Short type label shown under "Photo" ("GIF", "MP4" …).
pub fn kind_label(mime: &str) -> &'static str {
    match mime {
        "image/gif" => "GIF",
        "image/webp" => "WebP",
        "video/quicktime" => "MOV",
        "video/webm" => "WebM",
        "video/mp4" => "MP4",
        _ => "",
    }
}

/// `Range: bytes=…` → the inclusive byte range to send of a file of `len` bytes (at most
/// `cap` bytes at a time). None = no (usable) range: send the whole file.
#[cfg(any(test, not(target_arch = "wasm32")))]
pub fn parse_range(header: &str, len: u64, cap: u64) -> Option<(u64, u64)> {
    let spec = header.trim().strip_prefix("bytes=")?;
    // Only the first range of a list is served.
    let first = spec.split(',').next()?.trim();
    let (a, b) = first.split_once('-')?;
    if len == 0 {
        return None;
    }
    let (start, end) = match (a.trim(), b.trim()) {
        ("", n) => {
            let n: u64 = n.parse().ok()?;
            (len.saturating_sub(n), len - 1)
        }
        (s, "") => (s.parse().ok()?, len - 1),
        (s, e) => (s.parse().ok()?, e.parse::<u64>().ok()?.min(len - 1)),
    };
    if start > end || start >= len {
        return None;
    }
    Some((start, end.min(start + cap.max(1) - 1)))
}

/// The look's page-wide settings as one script for <html> (attributes and CSS variables),
/// plus the small copy index.html reads at start-up.
pub fn style_js(l: &Look) -> String {
    let lower = |s: String| s.to_lowercase();
    let (ga, gb) = l.gradient_colours();
    let glow = l.glow_strength();
    let pos = match l.focus {
        Focus::Top => "50% 0%",
        Focus::Center => "50% 50%",
        Focus::Bottom => "50% 100%",
    };
    let font = match l.font {
        FontStyle::System => "system",
        FontStyle::Rounded => "rounded",
        FontStyle::Serif => "serif",
        FontStyle::Mono => "mono",
    };
    let texture = match l.texture {
        Texture::Off => "off",
        Texture::Grain => "grain",
        Texture::Paper => "paper",
        Texture::Wood => "wood",
        Texture::Stone => "stone",
    };
    let tex_k = l.tex_k.min(200) as f32 / 100.0;
    let depth = match l.depth {
        Depth::Flat => "flat",
        Depth::Soft => "soft",
        Depth::Deep => "deep",
    };
    let grid = match l.grid {
        GridLines::Hidden => "none",
        GridLines::Soft => "soft",
        GridLines::Strong => "strong",
    };
    let today = match l.today {
        TodayMark::Circle => "circle",
        TodayMark::Square => "square",
        TodayMark::Underline => "underline",
    };
    let now = match l.now_line {
        NowLine::Line => "line",
        NowLine::Dot => "dot",
        NowLine::Glow => "glow",
    };
    // The accent (and a legible colour on it), or the palette's own.
    let accent = match crate::model::parse_hex(&l.accent) {
        Some((r, g, b)) => {
            let lin = |c: u8| {
                let c = c as f32 / 255.0;
                if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
            };
            let lum = 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
            let on = if lum > 0.42 { "#1A1A1C" } else { "#FFFFFF" };
            let c = format!("#{r:02X}{g:02X}{b:02X}");
            format!(
                "r.dataset.accent='own';s.setProperty('--accent','{c}');s.setProperty('--primary','{c}');\
                 s.setProperty('--on-accent','{on}');s.setProperty('--on-primary','{on}');"
            )
        }
        None => "delete r.dataset.accent;['--accent','--primary','--on-accent','--on-primary'].forEach(p=>s.removeProperty(p));".to_string(),
    };
    let motion = match l.motion {
        Motion::Still => "still",
        Motion::Slow => "slow",
        Motion::Normal => "normal",
    };
    let boot = serde_json::json!({ "b": lower(format!("{:?}", l.backdrop)), "f": font, "x": texture, "k": format!("{tex_k:.2}"), "a": ga, "c": gb }).to_string();
    format!(
        "const r=document.documentElement,s=r.style;\
         r.dataset.density='{density}';r.dataset.corners='{corners}';r.dataset.events='{events}';\
         r.dataset.font='{font}';r.dataset.texture='{texture}';r.dataset.motion='{motion}';\
         r.dataset.depth='{depth}';r.dataset.grid='{grid}';r.dataset.today='{today}';r.dataset.now='{now}';\
         r.dataset.nowc='{nowc}';r.dataset.drift='{drift}';s.setProperty('--tex-k','{tex_k:.2}');{accent}\
         s.setProperty('--hour','{hour}px');s.setProperty('--glass-pct','{glass}%');\
         s.setProperty('--bg-blur','{blur}px');s.setProperty('--bg-bright','{bright:.3}');s.setProperty('--bg-sat','{sat:.2}');\
         s.setProperty('--bg-pos','{pos}');s.setProperty('--glow-a','{ga_:.2}');s.setProperty('--glow-m','{gm:.2}');r.classList.toggle('glow-boost',{boost});\
         s.setProperty('--grad-a','{ga}');s.setProperty('--grad-b','{gb}');\
         try{{localStorage.setItem('mono.bg',{boot})}}catch(e){{}}",
        // Round 19 — the brighter-than-100 % glow (relative colours, style.css) only when asked
        // for: at 100 % and below every engine draws the plain color-mix gradient.
        boost = glow > 1.005,
        density = lower(format!("{:?}", l.density)),
        corners = lower(format!("{:?}", l.corners)),
        events = lower(format!("{:?}", l.events)),
        hour = l.hour_px(),
        glass = l.glass,
        blur = l.blur.min(40),
        bright = l.brightness(),
        sat = l.sat.min(200) as f32 / 100.0,
        // One strength (see `Look::glow_strength`), split in two for the CSS: below 1× it is
        // the lights' opacity, above it multiplies their alpha (engines without relative
        // colours keep the 1× glow there).
        ga_ = glow.min(1.0),
        gm = glow.max(1.0),
        boot = serde_json::to_string(&boot).unwrap_or_default(),
        nowc = if l.now_accent { "accent" } else { "palette" },
        drift = if l.drift { "on" } else { "off" },
    )
}

#[derive(Deserialize, Debug)]
struct Report {
    t: String,
    #[serde(default)]
    e: String,
    /// The file's key ("bg-1").
    #[serde(default)]
    k: String,
    // "info" (a video's description): pixels, bytes, codec, frames a second.
    #[serde(default)]
    w: f64,
    #[serde(default)]
    h: f64,
    #[serde(default)]
    b: f64,
    #[serde(default)]
    c: String,
    #[serde(default)]
    f: f64,
}

impl Report {
    fn info(&self) -> VideoInfo {
        let n = |x: f64| if x.is_finite() && x > 0.0 { x.round() } else { 0.0 };
        #[allow(unused_mut)]
        let mut bytes = n(self.b) as u64;
        // The app knows its own copy's size if the page couldn't tell.
        #[cfg(not(target_arch = "wasm32"))]
        if bytes == 0 {
            bytes = std::fs::metadata(platform::media_file(&self.k)).map(|m| m.len()).unwrap_or(0);
        }
        VideoInfo {
            key: self.k.clone(),
            w: n(self.w).min(100_000.0) as u32,
            h: n(self.h).min(100_000.0) as u32,
            fps: n(self.f).min(1000.0) as u32,
            bytes,
            codec: self.c.chars().filter(|c| c.is_ascii_alphanumeric()).take(4).collect(),
        }
    }
}

/// "bg-1" → look 1.
fn look_of_key(key: &str) -> Option<usize> {
    key.strip_prefix("bg-")?.parse::<usize>().ok().filter(|i| *i < 3)
}

/// Run the background for the active look (called once from `Root`).
pub fn use_backdrop(app: App) {
    // The page-side player; it reports files that could not be shown.
    use_hook(move || {
        spawn(async move {
            let mut ev = document::eval(&format!(
                "{}\n{BACKDROP_JS}\nwindow.__monoBg.install((m) => dioxus.send(m));\nawait new Promise(() => {{}});",
                platform::IDB_JS
            ));
            while let Ok(m) = ev.recv::<Report>().await {
                if m.t == "info" {
                    let info = m.info();
                    if VIDEO_INFO.peek().as_ref() != Some(&info) {
                        *VIDEO_INFO.write() = Some(info);
                    }
                    continue;
                }
                if m.t != "error" {
                    continue;
                }
                let t = app.t();
                match m.e.as_str() {
                    // The file is gone (e.g. browser data cleared): the glow shows instead.
                    "missing" => {}
                    // No answer in time: maybe next time (the file is kept).
                    "slow" => app.notify(t.media_failed, false),
                    // It will never play here: said once, then the look forgets it (else the
                    // same message would come at every start).
                    e => {
                        app.notify(if e == "too_large" { t.anim_too_large } else { t.media_failed }, false);
                        if let Some(i) = look_of_key(&m.k) {
                            forget_broken(app, i);
                        }
                    }
                }
            }
        });
    });
    #[cfg(feature = "desktop")]
    use_media_handler();
    #[cfg(feature = "desktop")]
    crate::sound::use_ambient_handler();

    // Density, corners, fonts, colours … on every change of the look (cheap).
    let look = use_memo(move || app.data.read().settings.active_look());
    // The hour's height also grows with the text size (Settings::hour_px).
    let hour = use_memo(move || app.data.read().settings.hour_px());
    use_effect(move || {
        let l = look();
        let h = hour();
        crate::state::set_hour_h(h);
        document::eval(&format!("{}document.documentElement.style.setProperty('--hour','{h}px');", style_js(&l)));
    });

    // The background itself only when its kind or file changes, not on every slider step.
    let source = use_memo(move || {
        let s = &app.data.read().settings;
        let l = s.active_look();
        (s.look.min(2), l.backdrop, l.media, app.ui.read().photo_rev)
    });
    use_effect(move || {
        let (idx, bd, media, rev) = source();
        let key = format!("bg-{idx}");
        // What was said about the last video no longer holds.
        if VIDEO_INFO.peek().as_ref().is_some_and(|i| i.key != key || !media.starts_with("video/") || bd != Backdrop::Photo) {
            *VIDEO_INFO.write() = None;
        }
        let photo = (bd == Backdrop::Photo && media.is_empty()).then(|| platform::load_asset(&key)).flatten();
        let moving = bd == Backdrop::Photo && !media.is_empty();
        let kind = match bd {
            Backdrop::Photo if moving => "anim",
            Backdrop::Photo if photo.is_some() => "photo",
            Backdrop::Plain => "plain",
            Backdrop::Colour => "colour",
            _ => "glow",
        };
        let load = if moving {
            #[cfg(not(target_arch = "wasm32"))]
            let url = serde_json::Value::String(format!("/{MEDIA_ROUTE}/{key}?v={rev}"));
            #[cfg(target_arch = "wasm32")]
            let url = {
                let _ = rev;
                serde_json::Value::Null
            };
            serde_json::json!({ "key": key, "mime": media, "url": url }).to_string()
        } else {
            "null".to_string()
        };
        let mut ev = document::eval(&format!(
            "const r=document.documentElement;r.dataset.backdrop='{kind}';\
             const p=await dioxus.recv();r.style.setProperty('--bg-photo', p ? 'url(\"'+p+'\")' : 'none');\
             const o={load};\
             if(window.__monoBg) window.__monoBg.load(o); else (window.__monoBgQ=window.__monoBgQ||[]).push(['load',[o]]);\
             dioxus.send(true);"
        ));
        // Keep the channel alive until the page has the photo.
        spawn(async move {
            let _ = ev.send(photo.unwrap_or_default());
            let _ = ev.recv::<bool>().await;
        });
    });

    // Speed and pause of a moving background.
    let playback = use_memo(move || {
        let l = app.data.read().settings.active_look();
        (l.speed, l.paused)
    });
    use_effect(move || {
        let (speed, paused) = playback();
        let s = speed as f32 / 100.0;
        document::eval(&format!(
            "if(window.__monoBg) window.__monoBg.play({s},{paused}); else (window.__monoBgQ=window.__monoBgQ||[]).push(['play',[{s},{paused}]]);"
        ));
    });

    // A video's sound (it fades; the page keeps it quiet while the video pauses). The apps
    // may start it at once (wry allows autoplay with sound: WKWebView needs no click for
    // media, WebView2 gets --autoplay-policy=no-user-gesture-required); a browser waits for
    // the first click or key.
    let sound = use_memo(move || {
        let l = app.data.read().settings.active_look();
        (l.video_sound, l.video_vol)
    });
    use_effect(move || {
        let (on, vol) = sound();
        let g = crate::model::volume_gain(vol, 100);
        let free = cfg!(not(target_arch = "wasm32"));
        document::eval(&format!(
            "if(window.__monoBg) window.__monoBg.sound({on},{g:.4},{free}); else (window.__monoBgQ=window.__monoBgQ||[]).push(['sound',[{on},{g:.4},{free}]]);"
        ));
    });
}

/// Look `i`'s stored background could not be shown: back to "Photo, no file yet".
fn forget_broken(app: App, i: usize) {
    let mut data = app.data;
    if let Some(l) = data.write().settings.looks.get_mut(i) {
        l.media.clear();
    }
    remove(i);
    app.with_ui(|u| u.photo_rev += 1);
}

/// Shrink a photo to at most 2560 px (JPEG) in the webview, so it fits in local storage.
async fn shrink_photo(data_url: String) -> Option<String> {
    // The browser keeps photos in its small local storage, so they are made smaller there;
    // the Mac app stores them as files and can keep more detail.
    let (max_px, quality) = if cfg!(target_arch = "wasm32") { (1800, 0.78) } else { (2560, 0.84) };
    shrink_image(data_url, max_px, quality).await
}

/// An image (data URL) as a JPEG of at most `max_px` on its longer side.
async fn shrink_image(data_url: String, max_px: u32, quality: f32) -> Option<String> {
    let mut ev = document::eval(&format!(
        r#"const src = await dioxus.recv();
        const img = new Image();
        const ok = await new Promise(res => {{ img.onload = () => res(true); img.onerror = () => res(false); img.src = src; }});
        if (!ok) {{ dioxus.send(""); return; }}
        const k = Math.min(1, {max_px} / Math.max(img.naturalWidth, img.naturalHeight));
        const c = document.createElement('canvas');
        c.width = Math.round(img.naturalWidth * k); c.height = Math.round(img.naturalHeight * k);
        c.getContext('2d').drawImage(img, 0, 0, c.width, c.height);
        dioxus.send(c.toDataURL('image/jpeg', {quality}));"#
    ));
    ev.send(data_url).ok()?;
    let out: String = ev.recv().await.ok()?;
    (!out.is_empty()).then_some(out)
}

fn still_mime(name: &str) -> &'static str {
    let n = name.to_lowercase();
    if n.ends_with(".png") {
        "image/png"
    } else if n.ends_with(".webp") {
        "image/webp"
    } else if n.ends_with(".heic") || n.ends_with(".heif") {
        "image/heic"
    } else if n.ends_with(".avif") {
        "image/avif"
    } else {
        "image/jpeg"
    }
}

/// The first bytes of a chosen file (to recognise it).
pub(crate) async fn file_head(f: &FileData, input_id: &str) -> Vec<u8> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = f;
        let mut ev = document::eval(
            "const id = await dioxus.recv();
             const el = document.getElementById(id);
             const f = el && el.files && el.files[0];
             dioxus.send(f ? Array.from(new Uint8Array(await f.slice(0, 64).arrayBuffer())) : []);",
        );
        if ev.send(input_id).is_err() {
            return vec![];
        }
        ev.recv::<Vec<u8>>().await.unwrap_or_default()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::io::Read;
        let _ = input_id;
        let mut head = vec![0u8; 64];
        match std::fs::File::open(f.path()).and_then(|mut file| file.read(&mut head)) {
            Ok(n) => {
                head.truncate(n);
                head
            }
            Err(_) => f.read_bytes().await.map(|b| b[..b.len().min(64)].to_vec()).unwrap_or_default(),
        }
    }
}

/// The small picture of look `idx`'s background on its card (a data URL).
pub fn thumb_key(idx: usize) -> String {
    format!("bg-{idx}-thumb")
}

fn save_thumb(idx: usize, thumb: Option<String>) {
    match thumb.filter(|t| t.starts_with("data:image/")) {
        Some(t) => {
            platform::save_asset(&thumb_key(idx), &t);
        }
        None => platform::remove_asset(&thumb_key(idx)),
    }
}

/// A still photo kept before card pictures existed gets one. True = made.
pub async fn make_thumb(idx: usize) -> bool {
    if platform::load_asset(&thumb_key(idx)).is_some() {
        return false;
    }
    let Some(photo) = platform::load_asset(&format!("bg-{idx}")) else { return false };
    let Some(thumb) = shrink_image(photo, THUMB_PX, 0.72).await else { return false };
    save_thumb(idx, Some(thumb));
    platform::load_asset(&thumb_key(idx)).is_some()
}

const THUMB_PX: u32 = 320;

#[derive(Deserialize)]
struct Probe {
    ok: bool,
    #[serde(default)]
    e: String,
    #[serde(default)]
    thumb: String,
}

/// Can the page show this moving background (its first frame)? Checked before the file
/// replaces anything. Ok = a small picture of its first frame (may be empty).
async fn probe(t: &'static crate::i18n::Tr, source: serde_json::Value) -> Result<String, &'static str> {
    let mut ev = document::eval(
        "const o = await dioxus.recv();
         dioxus.send(window.__monoBg && window.__monoBg.probe ? await window.__monoBg.probe(o) : { ok: true });",
    );
    ev.send(source).map_err(|_| t.media_failed)?;
    let p: Probe = ev.recv().await.map_err(|_| t.media_failed)?;
    match (p.ok, p.e.as_str()) {
        (true, _) => Ok(p.thumb),
        (false, "too_large") => Err(t.anim_too_large),
        _ => Err(t.media_failed),
    }
}

/// A new file for look `idx`: a reset waiting for its Undo leaves this look's files alone
/// (they are the new ones now), and its toast goes.
pub fn forget_reset(app: App, idx: usize) {
    if app.ui.peek().look_reset.is_some_and(|(_, i)| i == idx) {
        app.with_ui(|u| u.look_reset = None);
        let mut toast = app.toast;
        if toast.peek().as_ref().is_some_and(|x| x.look.as_ref().is_some_and(|(i, _)| *i == idx)) {
            toast.set(None);
        }
    }
}

/// Make the chosen file the background of look `idx`. Err = a message for the user. A file
/// that can't be shown is turned away before it replaces the old one.
pub async fn choose(app: App, idx: usize, f: FileData, input_id: &str) -> Result<(), String> {
    let t = app.t();
    let key = format!("bg-{idx}");
    let head = file_head(&f, input_id).await;
    let kind = sniff(&head, &f.name()).ok_or(t.media_unsupported)?;
    if too_big(kind, f.size()) {
        return Err(if matches!(kind, MediaKind::Video(_)) { too_big_msg(t) } else { t.image_too_big.into() });
    }
    if kind == MediaKind::Still {
        let bytes = f.read_bytes().await.map_err(|_| t.photo_failed)?;
        let url = format!("data:{};base64,{}", still_mime(&f.name()), platform::base64(&bytes));
        drop(bytes);
        let small = shrink_photo(url).await.ok_or(t.photo_failed)?;
        let thumb = shrink_image(small.clone(), THUMB_PX, 0.72).await;
        forget_reset(app, idx);
        // The old card picture makes room first (it comes back if the photo doesn't fit);
        // the old background itself stays until the photo is kept.
        let old_thumb = platform::load_asset(&thumb_key(idx));
        platform::remove_asset(&thumb_key(idx));
        if !platform::save_asset(&key, &small) {
            if let Some(old) = old_thumb {
                platform::save_asset(&thumb_key(idx), &old);
            }
            return Err(t.photo_too_big.into());
        }
        platform::remove_media(&key);
        save_thumb(idx, thumb);
    } else {
        let mime = kind.mime();
        #[cfg(target_arch = "wasm32")]
        let thumb = {
            // Straight from the file input, before it is stored over the old one.
            let thumb = probe(t, serde_json::json!({ "mime": mime, "input": input_id })).await?;
            forget_reset(app, idx);
            match platform::save_media_from_input(&key, input_id).await {
                Ok(()) => thumb,
                Err(platform::MediaSaveError::NoRoom) => return Err(t.media_no_room.into()),
                Err(platform::MediaSaveError::Private) => return Err(t.files_private.into()),
                Err(platform::MediaSaveError::Failed) => return Err(t.media_failed.into()),
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        let thumb = {
            // Copied under a temporary key, shown once from there, then put in place.
            let p = f.path();
            if p.as_os_str().is_empty() {
                return Err(t.media_failed.into());
            }
            let tmp = format!("{key}-new");
            copy_counted(&tmp, p.clone(), f.size()).await.map_err(|e| if e == platform::MediaSaveError::NoRoom { t.media_no_room } else { t.media_failed })?;
            let url = platform::media_url(&tmp, (platform::random_u64() as u32).max(1)).unwrap_or_default();
            let thumb = match probe(t, serde_json::json!({ "mime": mime, "url": url })).await {
                Ok(thumb) => thumb,
                Err(msg) => {
                    platform::remove_media(&tmp);
                    return Err(msg.into());
                }
            };
            forget_reset(app, idx);
            if !platform::rename_media(&tmp, &key) {
                platform::remove_media(&tmp);
                return Err(t.media_failed.into());
            }
            thumb
        };
        platform::remove_asset(&key);
        save_thumb(idx, Some(thumb));
    }
    let mime = kind.mime().to_string();
    super::customize::edit_look(app, move |l| {
        l.backdrop = Backdrop::Photo;
        l.media = mime;
        l.paused = false;
        // Round 43 — a blur and an effect intensity still at the old defaults take the new,
        // softer ones with a new file (the picture was too blurred, and covered by the effect).
        if l.blur == crate::model::OLD_DEFAULT_BLUR {
            l.blur = crate::model::DEFAULT_BLUR;
        }
        let k = l.fx.kind;
        if k != crate::model::FxKind::Off && l.fx.tune(k).strength == crate::model::OLD_FX_STRENGTH {
            l.fx.tune_mut(k).strength = crate::model::DEFAULT_FX_STRENGTH;
        }
    });
    Ok(())
}

/// "That video is over 1 GB …" with this platform's limit.
fn too_big_msg(t: &crate::i18n::Tr) -> String {
    t.media_too_big.replace("{max}", &video_limit_text(t))
}

/// Copy a chosen file into place on its own thread (a 1 GB video takes a while), showing how
/// far it got in `SAVING` meanwhile.
#[cfg(not(target_arch = "wasm32"))]
async fn copy_counted(key: &str, from: std::path::PathBuf, total: u64) -> Result<(), platform::MediaSaveError> {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;
    let done = Arc::new(AtomicU64::new(0));
    let (tx, mut rx) = tokio::sync::oneshot::channel();
    {
        let (key, done) = (key.to_string(), done.clone());
        std::thread::spawn(move || {
            let _ = tx.send(platform::save_media_file_counted(&key, &from, &done));
        });
    }
    let total = total.max(1);
    let res = loop {
        match rx.try_recv() {
            Ok(r) => break r,
            Err(tokio::sync::oneshot::error::TryRecvError::Empty) => {}
            Err(_) => break Err(platform::MediaSaveError::Failed),
        }
        platform::sleep_ms(120).await;
        let pct = (done.load(Ordering::Relaxed).saturating_mul(100) / total).min(99) as u8;
        if *SAVING.peek() != Some(pct) {
            *SAVING.write() = Some(pct);
        }
    };
    *SAVING.write() = None;
    res
}

/// Forget look `idx`'s background file (photo or moving) and its card picture.
pub fn remove(idx: usize) {
    let key = format!("bg-{idx}");
    platform::remove_asset(&key);
    platform::remove_media(&key);
    platform::remove_asset(&thumb_key(idx));
}

/// Desktop: the page loads moving backgrounds (and sounds of your own) from
/// `/<MEDIA_ROUTE>/bg-0`.
#[cfg(not(target_arch = "wasm32"))]
use platform::MEDIA_ROUTE;

#[cfg(feature = "desktop")]
fn use_media_handler() {
    use dioxus::desktop::wry::http::{header, Response, StatusCode};
    dioxus::desktop::use_asset_handler(MEDIA_ROUTE, |req, responder| {
        let key: String = req.uri().path().rsplit('/').next().unwrap_or("").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
        let range = req.headers().get(header::RANGE).and_then(|v| v.to_str().ok()).map(str::to_string);
        // Off the UI thread: a whole GIF is read in one go.
        std::thread::spawn(move || {
            use std::io::{Read, Seek, SeekFrom};
            let path = platform::media_file(&key);
            let fail = |code: StatusCode| Response::builder().status(code).body(Vec::new()).unwrap_or_default();
            let Ok(mut file) = std::fs::File::open(&path) else { return responder.respond(fail(StatusCode::NOT_FOUND)) };
            let len = file.metadata().map(|m| m.len()).unwrap_or(0);
            let mut head = [0u8; 64];
            let n = file.read(&mut head).unwrap_or(0);
            let mime = match sniff(&head[..n], "") {
                Some(MediaKind::Still) | None => "application/octet-stream",
                Some(k) => k.mime(),
            };
            // A big file is never read into memory whole: asked for without a range, its
            // first 8 MB come as a part (players then ask for the rest in ranges).
            let range = range.or_else(|| (len > 64 << 20).then(|| "bytes=0-".to_string()));
            let span = range.as_deref().and_then(|r| parse_range(r, len, 8 << 20));
            let (start, end) = span.unwrap_or((0, len.saturating_sub(1)));
            let mut body = vec![0u8; if len == 0 { 0 } else { (end - start + 1) as usize }];
            if file.seek(SeekFrom::Start(start)).and_then(|_| file.read_exact(&mut body)).is_err() {
                return responder.respond(fail(StatusCode::INTERNAL_SERVER_ERROR));
            }
            let mut res = Response::builder()
                .header(header::CONTENT_TYPE, mime)
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::CONTENT_LENGTH, body.len().to_string())
                .header(header::CACHE_CONTROL, "no-store");
            res = if span.is_some() {
                res.status(StatusCode::PARTIAL_CONTENT).header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"))
            } else if range.is_some() {
                // A range that doesn't fit the file.
                return responder.respond(
                    Response::builder().status(StatusCode::RANGE_NOT_SATISFIABLE).header(header::CONTENT_RANGE, format!("bytes */{len}")).body(Vec::new()).unwrap_or_default(),
                );
            } else {
                res.status(StatusCode::OK)
            };
            responder.respond(res.body(body).unwrap_or_default());
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(prefix: &[u8]) -> Vec<u8> {
        let mut v = prefix.to_vec();
        v.resize(64, 0);
        v
    }

    #[test]
    fn recognises_files_by_their_bytes() {
        assert_eq!(sniff(&with(b"GIF89a"), "x.jpg"), Some(MediaKind::Gif), "the bytes win over the name");
        assert_eq!(sniff(&with(b"GIF87a"), ""), Some(MediaKind::Gif));
        assert_eq!(sniff(&with(&[0xFF, 0xD8, 0xFF, 0xE0]), "a.jpeg"), Some(MediaKind::Still));
        assert_eq!(sniff(&with(b"\x89PNG\r\n"), "a.png"), Some(MediaKind::Still));
        // WebP: plain (lossy) still, extended still, extended animated.
        assert_eq!(sniff(&with(b"RIFF\0\0\0\0WEBPVP8 "), ""), Some(MediaKind::Still));
        let mut anim = with(b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0");
        assert_eq!(sniff(&anim, ""), Some(MediaKind::Still));
        anim[20] = 0x12; // alpha + animation
        assert_eq!(sniff(&anim, ""), Some(MediaKind::WebpAnim));
        // ISO media: photos (HEIC / AVIF) and videos.
        assert_eq!(sniff(&with(b"\0\0\0\x18ftypheic"), "IMG.HEIC"), Some(MediaKind::Still));
        assert_eq!(sniff(&with(b"\0\0\0\x1cftypavif"), ""), Some(MediaKind::Still));
        assert_eq!(sniff(&with(b"\0\0\0\x20ftypisom"), "clip.mp4"), Some(MediaKind::Video("video/mp4")));
        assert_eq!(sniff(&with(b"\0\0\0\x14ftypqt  "), "clip.mov"), Some(MediaKind::Video("video/quicktime")));
        assert_eq!(sniff(&with(b"\0\0\0\x20ftypmp42"), "Clip.MOV"), Some(MediaKind::Video("video/quicktime")));
        assert_eq!(sniff(&with(&[0x1A, 0x45, 0xDF, 0xA3]), "a.webm"), Some(MediaKind::Video("video/webm")));
        // Not a picture or video.
        assert_eq!(sniff(&with(b"%PDF-1.7"), "a.pdf"), None);
        assert_eq!(sniff(b"", "a.gif"), None);
        assert_eq!(sniff(b"GIF8", "a.gif"), None, "too short to tell");
    }

    #[test]
    fn size_caps() {
        let video = MediaKind::Video("video/mp4");
        assert!(!too_big(video, 1));
        assert!(!too_big(video, platform::MEDIA_MAX_BYTES));
        assert!(too_big(video, platform::MEDIA_MAX_BYTES + 1));
        // Length only costs disk space (the file is streamed, not held in memory): the apps
        // take up to 1 GB (the web 500 MB, see platform.rs).
        assert_eq!(platform::MEDIA_MAX_BYTES, 1 << 30, "the limit the hint text names");
        assert!(!too_big(video, 700 << 20), "a long 1080p video is fine");
        // Pictures are decoded whole (animations frame by frame): a smaller cap.
        assert_eq!(platform::IMAGE_MAX_BYTES, 15 << 20, "the limit the hint text names");
        for k in [MediaKind::Still, MediaKind::Gif, MediaKind::WebpAnim] {
            assert!(!too_big(k, platform::IMAGE_MAX_BYTES), "{k:?}");
            assert!(too_big(k, platform::IMAGE_MAX_BYTES + 1), "{k:?}");
            assert!(too_big(k, 30 << 20), "{k:?}: a 30 MB GIF is too big, a 30 MB video isn't");
        }
        assert!(!too_big(video, 30 << 20));
        for k in [MediaKind::Gif, MediaKind::WebpAnim, MediaKind::Video("video/mp4"), MediaKind::Video("video/quicktime"), MediaKind::Video("video/webm")] {
            assert!(!kind_label(k.mime()).is_empty(), "{k:?} has a label");
        }
        assert_eq!(MediaKind::Still.mime(), "");
        // Every language names the limits, the video one as this platform's.
        for lang in crate::model::Lang::ALL {
            let t = &crate::i18n::locale(lang).tr;
            assert!(t.media_formats.contains("{max}") && t.media_too_big.contains("{max}"), "{lang:?}");
            assert!(t.media_formats.contains("15") && t.image_too_big.contains("15"), "{lang:?}");
            assert!(t.media_formats.contains("\u{a0}"), "{lang:?}: number and unit stay together");
            assert!(t.size_mb.contains("{n}\u{a0}") && t.size_gb.contains("{n}\u{a0}") && t.vid_fps.contains("{n}\u{a0}"), "{lang:?}");
            assert!(t.vid_heavy.contains("{why}") && t.vid_soft.contains("{c}") && t.vid_disk.contains("{s}"), "{lang:?}");
            assert!(t.vid_why.contains("1080p") && !t.video_sound.is_empty(), "{lang:?}");
            let max = video_limit_text(t);
            assert!(max.starts_with("1\u{a0}") && !too_big_msg(t).contains("{max}") && too_big_msg(t).contains(&max), "{lang:?}: {max}");
        }
        let en = crate::i18n::tr(crate::model::Lang::En);
        assert_eq!(size_text(en, 1), "1\u{a0}MB");
        assert_eq!(size_text(en, 84 << 20), "84\u{a0}MB");
        assert_eq!(size_text(en, (84 << 20) + 1), "85\u{a0}MB", "rounded up");
        assert_eq!(size_text(en, 500 << 20), "500\u{a0}MB");
        assert_eq!(size_text(en, 1 << 30), "1\u{a0}GB");
        assert_eq!(size_text(en, (1 << 30) + (200 << 20)), "1224\u{a0}MB");
    }

    #[test]
    fn what_a_video_costs() {
        let light = VideoInfo { key: "bg-0".into(), w: 1920, h: 1080, fps: 30, bytes: 90 << 20, codec: "avc1".into() };
        assert!(light.heavy().is_empty());
        let en = crate::i18n::tr(crate::model::Lang::En);
        assert_eq!(light.warning(en), None, "a calm note");
        assert_eq!(light.facts(en), "1920\u{a0}×\u{a0}1080 · 30\u{a0}fps · H.264 · 90\u{a0}MB");
        // An HEVC phone video in portrait, 29.97 fps measured as 30, 1 GB long: only the disk.
        let phone = VideoInfo { w: 1080, h: 1920, fps: 30, bytes: 1 << 30, codec: "hvc1".into(), ..light.clone() };
        assert_eq!(phone.heavy(), vec![Heavy::Disk(1 << 30)]);
        assert_eq!(phone.warning(en).as_deref(), Some("Heavier than a background needs: 1\u{a0}GB on disk."));
        // 4K at 60 fps in VP9: everything that costs battery.
        let heavy = VideoInfo { w: 3840, h: 2160, fps: 60, bytes: 120 << 20, codec: "vp09".into(), ..light.clone() };
        assert_eq!(heavy.heavy(), vec![Heavy::Res4k, Heavy::Fps(60), Heavy::Soft("VP9")]);
        let w = heavy.warning(en).unwrap();
        assert!(w.contains("4K") && w.contains("60\u{a0}fps") && w.contains("VP9 (often decoded in software)"), "{w}");
        // Cinema 4K is 4K too; 1440p isn't; AV1 and ProRes may miss the hardware decoder.
        assert!(VideoInfo { w: 4096, h: 1716, ..light.clone() }.heavy().contains(&Heavy::Res4k));
        assert!(VideoInfo { w: 2560, h: 1440, ..light.clone() }.heavy().is_empty());
        assert_eq!(VideoInfo { codec: "av01".into(), ..light.clone() }.heavy(), vec![Heavy::Soft("AV1")]);
        assert_eq!(VideoInfo { codec: "apcn".into(), ..light.clone() }.heavy(), vec![Heavy::Soft("ProRes")]);
        // Not known yet: no frame rate, no codec — nothing made up.
        let early = VideoInfo { fps: 0, codec: String::new(), bytes: 0, ..light.clone() };
        assert!(early.heavy().is_empty());
        assert_eq!(early.facts(en), "1920\u{a0}×\u{a0}1080");
        // What the page reports is kept within reason.
        let r: Report = serde_json::from_str(r#"{"t":"info","k":"bg-2","w":1280.4,"h":720,"b":5242880,"c":"hvc1<x>","f":-3}"#).unwrap();
        let i = r.info();
        assert_eq!((i.key.as_str(), i.w, i.h, i.bytes, i.codec.as_str(), i.fps), ("bg-2", 1280, 720, 5 << 20, "hvc1", 0));
        // An older page's error report still reads.
        let r: Report = serde_json::from_str(r#"{"t":"error","e":"slow","k":"bg-0"}"#).unwrap();
        assert_eq!((r.t.as_str(), r.e.as_str()), ("error", "slow"));
    }

    #[test]
    fn byte_ranges() {
        let cap = 1000;
        assert_eq!(parse_range("bytes=0-1", 5000, cap), Some((0, 1)));
        assert_eq!(parse_range("bytes=0-", 5000, cap), Some((0, 999)), "open ranges come in pieces");
        assert_eq!(parse_range("bytes=4500-", 5000, cap), Some((4500, 4999)));
        assert_eq!(parse_range("bytes=100-199", 5000, cap), Some((100, 199)));
        assert_eq!(parse_range("bytes=100-99999", 5000, 1 << 20), Some((100, 4999)), "the end is clamped to the file");
        assert_eq!(parse_range("bytes=-500", 5000, cap), Some((4500, 4999)));
        assert_eq!(parse_range("bytes=-9000", 5000, 1 << 20), Some((0, 4999)));
        assert_eq!(parse_range("bytes=0-10, 20-30", 5000, cap), Some((0, 10)));
        assert_eq!(parse_range("bytes=6000-", 5000, cap), None);
        assert_eq!(parse_range("bytes=20-10", 5000, cap), None);
        assert_eq!(parse_range("items=0-1", 5000, cap), None);
        assert_eq!(parse_range("bytes=0-", 0, cap), None);
    }

    #[test]
    fn look_on_the_page() {
        let mut l = Look::default();
        let js = style_js(&l);
        assert!(js.contains("r.dataset.font='system'") && js.contains("r.dataset.texture='off'") && js.contains("r.dataset.motion='normal'"));
        assert!(js.contains("--bg-bright','0.700'") && js.contains("--bg-sat','1.00'"));
        assert!(js.contains("--glow-a','1.00'") && js.contains("--glow-m','1.00'"));
        l.font = FontStyle::Serif;
        l.texture = Texture::Grain;
        l.glow = 150;
        l.focus = Focus::Top;
        l.backdrop = Backdrop::Colour;
        let js = style_js(&l);
        assert!(js.contains("r.dataset.font='serif'") && js.contains("r.dataset.texture='grain'"));
        assert!(js.contains("--glow-a','1.00'") && js.contains("--glow-m','3.00'"), "150 % = three times the light");
        assert!(js.contains("--bg-pos','50% 0%'"));
        l.glow = 20;
        let js = style_js(&l);
        assert!(js.contains("--glow-a','0.06'") && js.contains("--glow-m','1.00'"), "20 % all but fades out");
        // The start-up copy is a quoted JSON string inside the script.
        assert!(js.contains(r#"localStorage.setItem('mono.bg',"{\"a\":"#), "{js}");
        assert!(js.contains(r#"\"b\":\"colour\""#));
        // The palette's own accent unless one is chosen (with a legible colour on it).
        assert!(js.contains("delete r.dataset.accent") && js.contains("--tex-k','1.00'"));
        l.accent = "#E9A23B".into();
        l.texture = Texture::Wood;
        l.tex_k = 40;
        l.now_line = NowLine::Glow;
        l.today = TodayMark::Underline;
        let js = style_js(&l);
        assert!(js.contains("r.dataset.accent='own'") && js.contains("--primary','#E9A23B'") && js.contains("--on-accent','#1A1A1C'"), "{js}");
        assert!(js.contains("r.dataset.texture='wood'") && js.contains("--tex-k','0.40'") && js.contains("r.dataset.now='glow'") && js.contains("r.dataset.today='underline'"));
        l.accent = "#3B82F6".into();
        assert!(style_js(&l).contains("--on-primary','#FFFFFF'"), "white on a deep blue");
    }
}
