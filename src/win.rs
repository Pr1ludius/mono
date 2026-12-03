//! Windows glue for the desktop app: one running copy per user, notifications (toasts), the
//! system's language, region and time zone, and opening links. Everything here is small and
//! best effort: a failure means "no toast" or "unknown language", never a crash.
//!
//! Compiled for Windows, and on other systems only for the tests of its pure parts.
#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
use windows::core::{w, HSTRING, PCWSTR};

/// Name under which Mono's notifications appear (see [`register_app_id`]).
const APP_ID: &str = "Mono.Calendar";

// ---------------------------------------------------------------------------
// One running copy
// ---------------------------------------------------------------------------

/// Called before the main window starts. If Mono is already running for this user (maybe
/// hidden in the system tray), ask it to show its window and return true: this copy should
/// quit. Otherwise start listening for later launches and return false.
///
/// A second copy would keep its own calendar in memory and overwrite the first one's saves,
/// so starting Mono again from the Start menu only brings the running one forward.
#[cfg(all(windows, feature = "desktop"))]
pub fn hand_off_to_running_copy() -> bool {
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::Foundation::WAIT_OBJECT_0;
    use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject, INFINITE};
    use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};
    // An auto-reset event per logon session: whoever creates it first is the running copy.
    // Its handle stays open for the life of the process.
    let Ok(event) = (unsafe { CreateEventW(None, false, false, w!("Local\\Mono.Calendar.ShowWindow")) }) else {
        return false;
    };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // We were started by the user, so we may hand the foreground on to the running copy.
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = SetEvent(event);
        }
        return true;
    }
    // (A HANDLE is a raw pointer, which can't cross threads as such.)
    let raw = event.0 as isize;
    std::thread::spawn(move || {
        let event = windows::Win32::Foundation::HANDLE(raw as *mut _);
        while unsafe { WaitForSingleObject(event, INFINITE) } == WAIT_OBJECT_0 {
            show_requested().notify_one();
        }
    });
    false
}

/// Round 16 — started by "Restart to update": wait (at most `ms`) for the copy that started
/// this one to quit, so the one-copy check above doesn't hand over to it.
#[cfg(all(windows, feature = "desktop"))]
pub fn wait_for_exit(pid: u32, ms: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    // Gone already: OpenProcess fails, nothing to wait for.
    if let Ok(h) = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) } {
        unsafe {
            let _ = WaitForSingleObject(h, ms);
            let _ = CloseHandle(h);
        }
    }
}

/// Round 16 — Mono updated itself in the folder the installer put it in: Settings → Apps
/// shows the version that now runs (the installer's `DisplayVersion`), not the one first
/// installed. Nothing for a portable copy, or one in another folder than the installed one.
#[cfg(all(windows, feature = "desktop"))]
pub fn note_installed_version(dir: &std::path::Path, version: &str) {
    use windows::Win32::System::Registry::{RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ};
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Mono");
    let read = |name: PCWSTR| -> Option<String> {
        let mut buf = vec![0u16; 2048];
        let mut len = (buf.len() * 2) as u32;
        // SAFETY: a buffer of `len` bytes; the answer is its length in bytes, NUL included.
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
        if r.is_err() {
            return None;
        }
        let n = (len as usize / 2).min(buf.len());
        Some(String::from_utf16_lossy(&buf[..n]).trim_end_matches('\0').to_string())
    };
    let Some(installed) = read(w!("InstallLocation")) else { return };
    let norm = |s: &str| s.trim_end_matches(['\\', '/']).to_lowercase();
    if norm(&installed) != norm(&dir.to_string_lossy()) || read(w!("DisplayVersion")).as_deref() == Some(version) {
        return;
    }
    let wide: Vec<u16> = version.encode_utf16().chain([0]).collect();
    // SAFETY: REG_SZ data: the UTF-16 string with its NUL, `wide.len() * 2` bytes.
    unsafe {
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, key, w!("DisplayVersion"), REG_SZ.0, Some(wide.as_ptr().cast()), (wide.len() * 2) as u32);
    }
}

/// After an update put a new Mono.exe where the old one was: have the shell read its icons
/// again. Explorer remembers an .exe's icon by its path, so without this the Start menu, a
/// pinned taskbar button and Settings → Apps could keep showing the earlier version's icon
/// until the next sign-in. (What installers do after writing their files.)
#[cfg(all(windows, feature = "desktop"))]
pub fn refresh_shell_icons() {
    use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
    // SAFETY: a notification without items (both null), as documented for this event.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
}

/// Woken when Mono is started again while running: the main window should come forward.
/// (A permit is kept if that happens before the window is ready.)
#[cfg(all(windows, feature = "desktop"))]
pub fn show_requested() -> &'static tokio::sync::Notify {
    static N: std::sync::OnceLock<tokio::sync::Notify> = std::sync::OnceLock::new();
    N.get_or_init(tokio::sync::Notify::new)
}

// ---------------------------------------------------------------------------
// Notifications
// ---------------------------------------------------------------------------

/// Show a Windows notification (toast) titled `title`, silent: Mono plays its own chime.
/// Runs on its own thread, so the UI never waits on the notification system.
#[cfg(windows)]
pub fn notify(title: &str, body: &str) {
    let (title, body) = (title.to_owned(), body.to_owned());
    std::thread::spawn(move || {
        if let Err(e) = toast(&title, &body) {
            eprintln!("mono: notification not shown: {e}");
        }
    });
}

#[cfg(windows)]
fn toast(title: &str, body: &str) -> windows::core::Result<()> {
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
    register_app_id();
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(toast_xml(title, body)))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&toast)
}

/// The toast's XML: title, body, no sound.
fn toast_xml(title: &str, body: &str) -> String {
    fn esc(s: &str) -> String {
        s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
    }
    format!(
        r#"<toast><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual><audio silent="true"/></toast>"#,
        esc(title),
        esc(body)
    )
}

/// An app without a Start-menu shortcut of its own (the portable .zip) needs its name and
/// icon registered before Windows shows its toasts: `HKCU\Software\Classes\AppUserModelId\…`.
/// Per user, no admin rights; done once per run. The installer's uninstaller removes it.
#[cfg(windows)]
fn register_app_id() {
    use std::sync::Once;
    use windows::Win32::System::Registry::{RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ};
    static DONE: Once = Once::new();
    DONE.call_once(|| {
        // The icon file sits next to the calendar data (written once).
        const ICON: &[u8] = include_bytes!("../assets/pwa/icon-192.png");
        let icon = crate::platform::data_dir().join("notification-icon.png");
        if std::fs::metadata(&icon).map(|m| m.len() != ICON.len() as u64).unwrap_or(true) {
            let _ = std::fs::write(&icon, ICON);
        }
        let mut key = HKEY::default();
        let sub = HSTRING::from(format!("Software\\Classes\\AppUserModelId\\{APP_ID}"));
        let created = unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, &sub, None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, None, &mut key, None) };
        if created.is_err() {
            return;
        }
        for (name, value) in [("DisplayName", "Mono".to_string()), ("IconUri", icon.display().to_string())] {
            let wide: Vec<u16> = value.encode_utf16().chain([0]).collect();
            // REG_SZ data is the UTF-16 string with its terminating NUL, as bytes.
            let bytes: Vec<u8> = wide.iter().flat_map(|c| c.to_le_bytes()).collect();
            unsafe {
                let _ = RegSetValueExW(key, &HSTRING::from(name), None, REG_SZ, Some(&bytes));
            }
        }
        unsafe {
            let _ = RegCloseKey(key);
        }
    });
}

// ---------------------------------------------------------------------------
// Language, region, time zone
// ---------------------------------------------------------------------------

/// The first display language the user prefers, e.g. "de-DE".
#[cfg(windows)]
pub fn system_lang() -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let (mut count, mut len) = (0u32, 0u32);
    unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut len) }.ok()?;
    let mut buf = vec![0u16; len as usize];
    unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, Some(PWSTR(buf.as_mut_ptr())), &mut len) }.ok()?;
    // A list of NUL-terminated names, ended by an empty one.
    let first = buf.split(|c| *c == 0).next()?;
    (!first.is_empty()).then(|| String::from_utf16_lossy(first))
}

/// The user's "Country or region" (Settings → Time & language → Region), e.g. "BE".
#[cfg(windows)]
pub fn system_country() -> Option<String> {
    use windows::Win32::Globalization::GetUserDefaultGeoName;
    let mut buf = [0u16; 16];
    let n = unsafe { GetUserDefaultGeoName(&mut buf) };
    if n <= 1 {
        return None;
    }
    let code = String::from_utf16_lossy(&buf[..(n as usize - 1).min(buf.len())]);
    // Two letters (ISO 3166); a few regions come back as UN M.49 numbers ("001" = world).
    (code.len() == 2 && code.chars().all(|c| c.is_ascii_alphabetic())).then(|| code.to_ascii_uppercase())
}

/// The system time zone's IANA name, e.g. "Europe/Berlin".
#[cfg(windows)]
pub fn system_time_zone() -> Option<String> {
    iana_time_zone::get_timezone().ok()
}

// ---------------------------------------------------------------------------
// The system's look
// ---------------------------------------------------------------------------

/// Do apps use dark mode? Settings → Personalization → Colors → "Choose your default app
/// mode": `AppsUseLightTheme` = 0. Unknown counts as light.
#[cfg(windows)]
pub fn apps_are_dark() -> bool {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let mut value = 1u32;
    let mut len = std::mem::size_of::<u32>() as u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut core::ffi::c_void),
            Some(&mut len),
        )
    };
    read.is_ok() && value == 0
}

// ---------------------------------------------------------------------------
// Links
// ---------------------------------------------------------------------------

/// Open a web link (or mailto:) in the default browser / mail app.
#[cfg(windows)]
pub fn open_url(url: &str) {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    // Only links: never hand a file path or program to the shell from here.
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:")) {
        return;
    }
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(url), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

// ---------------------------------------------------------------------------
// Round 44 — the window without Windows' title bar
// ---------------------------------------------------------------------------
//
// Mono's windows have no system title bar on Windows (like Telegram's): the toolbar is the
// title bar and carries its own — ▢ ✕ (src/ui/toolbar.rs, `CaptionButtons`). tao keeps the
// window's shadow and its invisible resize borders on the left, right and bottom; the page
// handles the top edge (desktop.rs, `TITLE_BAR_WIN_JS`).

/// Round corners on Windows 11, as a window with a title bar has them (Windows 10 ignores the
/// request: square corners there, as every window has).
#[cfg(windows)]
pub fn round_corners(hwnd: isize) {
    // dwmapi.h, declared here like GetSystemPowerStatus below: one call, no extra crate feature.
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attribute: u32, value: *const core::ffi::c_void, size: u32) -> i32;
    }
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: u32 = 2;
    let pref = DWMWCP_ROUND;
    // SAFETY: a DWORD attribute read during the call; a failure (Windows 10) changes nothing.
    unsafe {
        DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&pref as *const u32).cast(), 4);
    }
}

/// The ✕ button: the same message the system's ✕ sends, so closing goes through exactly
/// the same path (saving, hiding to the tray when its icon is on, quitting otherwise).
#[cfg(windows)]
pub fn request_close(hwnd: isize) {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
    // SAFETY: posting a message to our own window.
    unsafe {
        let _ = PostMessageW(Some(HWND(hwnd as _)), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

/// The page's name for a stretch of the top edge ("n", "nw", "ne") → the side to resize.
pub fn top_edge(name: &str) -> Option<TopEdge> {
    match name {
        "n" => Some(TopEdge::Top),
        "nw" => Some(TopEdge::TopLeft),
        "ne" => Some(TopEdge::TopRight),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TopEdge {
    Top,
    TopLeft,
    TopRight,
}

// ---------------------------------------------------------------------------
// Power (Settings → Effects → Quality "Auto")
// ---------------------------------------------------------------------------

/// Is the computer running on battery? `None` when Windows can't tell.
#[cfg(windows)]
pub fn on_battery() -> Option<bool> {
    // SYSTEM_POWER_STATUS (winbase.h), declared here: kernel32 is always there, and the
    // `windows` crate's Win32_System_Power feature isn't needed for one call.
    #[repr(C)]
    #[derive(Default)]
    struct PowerStatus {
        ac_line_status: u8,
        battery_flag: u8,
        battery_life_percent: u8,
        system_status_flag: u8,
        battery_life_time: u32,
        battery_full_life_time: u32,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetSystemPowerStatus(status: *mut PowerStatus) -> i32;
    }
    let mut s = PowerStatus::default();
    // SAFETY: a plain out-struct of the documented layout.
    if unsafe { GetSystemPowerStatus(&mut s) } == 0 {
        return None;
    }
    on_battery_from(s.ac_line_status)
}

/// SYSTEM_POWER_STATUS.ACLineStatus: 0 offline (on battery), 1 online, 255 unknown.
fn on_battery_from(ac_line_status: u8) -> Option<bool> {
    match ac_line_status {
        0 => Some(true),
        1 => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_edge_names() {
        assert_eq!(top_edge("n"), Some(TopEdge::Top));
        assert_eq!(top_edge("nw"), Some(TopEdge::TopLeft));
        assert_eq!(top_edge("ne"), Some(TopEdge::TopRight));
        assert_eq!(top_edge("s"), None);
        assert_eq!(top_edge(""), None);
    }

    #[test]
    fn power_line_status() {
        assert_eq!(on_battery_from(0), Some(true));
        assert_eq!(on_battery_from(1), Some(false));
        assert_eq!(on_battery_from(255), None);
    }

    #[test]
    fn toast_text_is_escaped() {
        let x = toast_xml("Tom & Jerry <3", "\"quoted\" 'single'");
        assert!(x.contains("<text>Tom &amp; Jerry &lt;3</text>"));
        assert!(x.contains("<text>&quot;quoted&quot; &apos;single&apos;</text>"));
        assert!(x.contains(r#"<audio silent="true"/>"#));
    }

    /// Width and height from a PNG's IHDR.
    fn png_size(png: &[u8]) -> (u32, u32) {
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        (u32::from_be_bytes(png[16..20].try_into().unwrap()), u32::from_be_bytes(png[20..24].try_into().unwrap()))
    }

    /// From an .ico file: the image `px` wide, as stored (here always PNG). The file is an
    /// ICONDIR (0, type 1, count) followed by 16-byte entries: width (0 = 256), height, …, then
    /// the image's size and offset at bytes 8 and 12.
    fn ico_image(ico: &[u8], px: u32) -> Option<&[u8]> {
        if ico.get(..4)? != [0, 0, 1, 0] {
            return None;
        }
        let count = u16::from_le_bytes([ico[4], *ico.get(5)?]) as usize;
        (0..count).find_map(|i| {
            let e = ico.get(6 + 16 * i..22 + 16 * i)?;
            let width = if e[0] == 0 { 256 } else { u32::from(e[0]) };
            let len = u32::from_le_bytes(e[8..12].try_into().ok()?) as usize;
            let at = u32::from_le_bytes(e[12..16].try_into().ok()?) as usize;
            (width == px).then(|| ico.get(at..at.checked_add(len)?)).flatten()
        })
    }

    /// Mono.exe's icon (build.rs embeds the file named there; assets/icon/make_ico.py) holds a
    /// PNG for every size Windows asks for, so it never scales one itself.
    #[test]
    fn app_icon_holds_every_size() {
        const ICO: &[u8] = include_bytes!("../assets/icon/MonoDark.ico");
        assert!(include_str!("../build.rs").contains(r#"const APP_ICON: &str = "MonoDark.ico";"#));
        for px in [16, 20, 24, 32, 40, 48, 64, 128, 256] {
            assert_eq!(png_size(ico_image(ICO, px).expect("an image")), (px, px), "{px} px");
        }
        assert!(ico_image(b"not an icon", 32).is_none());
        assert!(ico_image(&ICO[..40], 32).is_none());
    }
}
