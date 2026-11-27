//! Round 19 — "Open at login" (Settings → General, and the last step of the first-run setup;
//! desktop only, off until the user turns it on).
//!
//! - macOS 13 and later: `SMAppService.mainAppService` — Mono itself is the login item, listed
//!   in System Settings → General → Login Items, where the user can also switch it off (we read
//!   the real status back each time rather than keeping our own copy that could go stale). On
//!   macOS 11 and 12 the row isn't shown: that API isn't there, and the older ways need a
//!   helper app inside the bundle.
//!   Registering makes macOS show its own "Login Item Added" notice — one reason it is never
//!   done without the user asking.
//! - Windows: the value "Mono" under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`,
//!   `"…\Mono.exe" --background`. Per user, no admin rights.
//!
//! Started at login, Mono starts the way `--background` does (src/mcp/mod.rs): no window, no
//! focus; reminders, the menu bar item and quick add are ready, and the Dock icon, the menu bar
//! or starting Mono again shows the window. Windows gets `--background` on the command line.
//! A Mac login item gets no arguments, so Mono looks at the Apple event it was opened with:
//! for a login item it is "open application" (`oapp`) with `keyAEPropData` =
//! `keyAELaunchedAsLogInItem` (`lgit`). AppKit only says so while it delivers that event,
//! inside `applicationDidFinishLaunching:`, which is where tao starts the event loop
//! (`StartCause::Init`): `note_launch` is called from there (desktop.rs, `main_config`).
//! This is what Apple's own login items and the common Swift helpers rely on; a guess from the
//! time since login or the parent process would also catch a user who opens Mono by hand
//! right after logging in.

// The web app has no login items: there the row only asks and gets `Unavailable`.
#![cfg_attr(not(feature = "desktop"), allow(dead_code))]

/// Where the setting stands, as the system sees it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Off,
    On,
    /// macOS: registered, but switched off in System Settings → Login Items (or waiting for the
    /// user's OK there): Mono can't turn it on by itself.
    NeedsApproval,
    /// Not on this system (the web app, macOS 11–12, Linux).
    Unavailable,
}

impl Status {
    /// The switch shows "on" while Mono is registered, also while macOS waits for the OK.
    pub fn switch_on(self) -> bool {
        matches!(self, Status::On | Status::NeedsApproval)
    }
}

/// Start without a window: `--background` (an AI assistant's start, or a Windows login), or a
/// Mac login item.
pub fn hidden_start() -> bool {
    #[cfg(feature = "desktop")]
    {
        crate::mcp::background_start() || launched_at_login()
    }
    #[cfg(not(feature = "desktop"))]
    {
        false
    }
}

/// Opened by macOS as a login item (known from `StartCause::Init` on; false before).
pub fn launched_at_login() -> bool {
    #[cfg(all(feature = "desktop", target_os = "macos"))]
    {
        mac::AT_LOGIN.load(std::sync::atomic::Ordering::Relaxed)
    }
    #[cfg(not(all(feature = "desktop", target_os = "macos")))]
    {
        false
    }
}

/// The current status (a quick call to the system; read when the row is shown).
pub fn status() -> Status {
    #[cfg(all(feature = "desktop", target_os = "macos"))]
    {
        mac::status()
    }
    #[cfg(all(feature = "desktop", windows))]
    {
        win::status()
    }
    #[cfg(not(all(feature = "desktop", any(target_os = "macos", windows))))]
    {
        Status::Unavailable
    }
}

/// Turn it on or off; the status afterwards, or what went wrong.
pub fn set(on: bool) -> Result<Status, String> {
    #[cfg(all(feature = "desktop", target_os = "macos"))]
    {
        mac::set(on)?;
    }
    #[cfg(all(feature = "desktop", windows))]
    {
        win::set(on)?;
    }
    #[cfg(not(all(feature = "desktop", any(target_os = "macos", windows))))]
    {
        let _ = on;
        return Err("not available here".into());
    }
    #[allow(unreachable_code)]
    Ok(status())
}

/// macOS: open System Settings → General → Login Items (where a switched-off login item is
/// allowed again).
pub fn open_settings() {
    #[cfg(all(feature = "desktop", target_os = "macos"))]
    mac::open_settings();
}

/// macOS: read the Apple event Mono was opened with. Called once, from tao's
/// `StartCause::Init` (inside `applicationDidFinishLaunching:`, the only time AppKit has it),
/// before the first window is made. A login start also gives the focus back: tao activates the
/// app as it finishes launching, and a windowless Mono in front would only show its menu.
#[cfg(feature = "desktop")]
pub fn note_launch() {
    #[cfg(target_os = "macos")]
    mac::note_launch();
}

#[cfg(all(feature = "desktop", target_os = "macos"))]
mod mac {
    use std::sync::atomic::{AtomicBool, Ordering};

    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::{class, msg_send};
    use objc2_foundation::NSError;

    use super::Status;

    pub static AT_LOGIN: AtomicBool = AtomicBool::new(false);

    // SMAppService (macOS 13+) lives in ServiceManagement, which nothing else links. It is
    // looked up by name at run time, so Mono still starts on macOS 11 and 12.
    #[link(name = "ServiceManagement", kind = "framework")]
    extern "C" {}

    /// Four-character codes (FourCharCode, big-endian).
    const fn code(s: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*s)
    }
    const OPEN_APPLICATION: u32 = code(b"oapp"); // kAEOpenApplication
    const PROP_DATA: u32 = code(b"prdt"); // keyAEPropData
    const AS_LOGIN_ITEM: u32 = code(b"lgit"); // keyAELaunchedAsLogInItem

    /// What the launch event says: was this a login item's start?
    pub fn is_login_launch(event_id: u32, prop: Option<u32>) -> bool {
        event_id == OPEN_APPLICATION && prop == Some(AS_LOGIN_ITEM)
    }

    pub fn note_launch() {
        // SAFETY: Foundation's NSAppleEventManager: +sharedAppleEventManager, -currentAppleEvent
        // (nil outside an event), -eventID (AEEventID, a UInt32), -paramDescriptorForKeyword:
        // (AEKeyword, a UInt32; nil if absent), -enumCodeValue (OSType, a UInt32).
        let (id, prop) = unsafe {
            let mgr: Option<Retained<AnyObject>> = msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
            let ev: Option<Retained<AnyObject>> = match &mgr {
                Some(m) => msg_send![&**m, currentAppleEvent],
                None => None,
            };
            match &ev {
                Some(ev) => {
                    let id: u32 = msg_send![&**ev, eventID];
                    let p: Option<Retained<AnyObject>> = msg_send![&**ev, paramDescriptorForKeyword: PROP_DATA];
                    let prop = p.map(|p| {
                        let v: u32 = msg_send![&*p, enumCodeValue];
                        v
                    });
                    (id, prop)
                }
                None => (0, None),
            }
        };
        let at_login = is_login_launch(id, prop);
        AT_LOGIN.store(at_login, Ordering::Relaxed);
        #[cfg(feature = "update-test")]
        crate::update::service::note(&format!(
            "login item: launch event {:?} prop {:?} → at login {at_login}",
            String::from_utf8_lossy(&id.to_be_bytes()),
            prop.map(|p| String::from_utf8_lossy(&p.to_be_bytes()).into_owned())
        ));
        if at_login {
            // SAFETY: -[NSApplication deactivate] on the main thread (we are in its delegate).
            unsafe {
                let app: Option<Retained<AnyObject>> = msg_send![class!(NSApplication), sharedApplication];
                if let Some(app) = app {
                    let _: () = msg_send![&*app, deactivate];
                }
            }
        }
    }

    fn service() -> Option<Retained<AnyObject>> {
        let cls = AnyClass::get(c"SMAppService")?;
        // SAFETY: +[SMAppService mainAppService] takes nothing and returns the app's service.
        unsafe { msg_send![cls, mainAppService] }
    }

    pub fn status() -> Status {
        let Some(s) = service() else { return Status::Unavailable };
        // SAFETY: -status returns SMAppServiceStatus, an NSInteger.
        let st: isize = unsafe { msg_send![&*s, status] };
        match st {
            1 => Status::On,
            2 => Status::NeedsApproval,
            // 0 not registered, 3 not found (also what an unregistered main app can report).
            _ => Status::Off,
        }
    }

    pub fn set(on: bool) -> Result<(), String> {
        let s = service().ok_or("SMAppService isn't available")?;
        // SAFETY: -registerAndReturnError: / -unregisterAndReturnError: return BOOL with an
        // NSError out parameter.
        let r: Result<(), Retained<NSError>> = unsafe {
            if on {
                msg_send![&*s, registerAndReturnError: _]
            } else {
                msg_send![&*s, unregisterAndReturnError: _]
            }
        };
        let r = r.map_err(|e| format!("{} ({})", e.localizedDescription(), e.code()));
        #[cfg(feature = "update-test")]
        crate::update::service::note(&format!("login item: {} → {r:?}, status {:?}", if on { "register" } else { "unregister" }, status()));
        r
    }

    pub fn open_settings() {
        if let Some(cls) = AnyClass::get(c"SMAppService") {
            // SAFETY: +[SMAppService openSystemSettingsLoginItems] takes and returns nothing.
            let _: () = unsafe { msg_send![cls, openSystemSettingsLoginItems] };
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_a_login_items_open_event_counts() {
            assert!(is_login_launch(OPEN_APPLICATION, Some(AS_LOGIN_ITEM)));
            assert!(!is_login_launch(OPEN_APPLICATION, None), "opened by hand");
            assert!(!is_login_launch(code(b"odoc"), Some(AS_LOGIN_ITEM)), "opened with a file");
            assert!(!is_login_launch(0, None), "no event");
            assert_eq!(OPEN_APPLICATION, 0x6f61_7070);
            assert_eq!(AS_LOGIN_ITEM, 0x6c67_6974);
        }

        /// The class and the selectors are there (macOS 13+), with the types used above; and
        /// reading the status registers nothing.
        #[test]
        fn smappservice_matches_what_we_call() {
            use objc2::sel;
            let Some(cls) = AnyClass::get(c"SMAppService") else { return };
            let meta = cls.metaclass();
            for s in [sel!(mainAppService), sel!(openSystemSettingsLoginItems)] {
                assert!(meta.instance_method(s).is_some(), "+{s:?}");
            }
            let m = cls.instance_method(sel!(status)).expect("-status");
            assert_eq!(m.return_type().to_string_lossy(), "q", "NSInteger");
            for s in [sel!(registerAndReturnError:), sel!(unregisterAndReturnError:)] {
                let m = cls.instance_method(s).expect("register / unregister");
                assert_eq!(m.return_type().to_string_lossy(), "B", "BOOL");
            }
            let ev = AnyClass::get(c"NSAppleEventDescriptor").expect("NSAppleEventDescriptor");
            for s in [sel!(eventID), sel!(enumCodeValue)] {
                let m = ev.instance_method(s).expect("descriptor method");
                assert_eq!(m.return_type().to_string_lossy(), "I", "UInt32");
            }
            // The test binary has no bundle: the status is read, nothing is registered.
            let _ = super::status();
        }
    }
}

#[cfg(all(feature = "desktop", windows))]
mod win {
    use windows::core::{w, PCWSTR};
    use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ};

    use super::Status;

    const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    const NAME: PCWSTR = w!("Mono");

    pub fn status() -> Status {
        let mut len = 0u32;
        // SAFETY: no buffer: only asks whether the value is there (and its size).
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, None, Some(&mut len)) };
        if r.is_ok() {
            Status::On
        } else {
            Status::Off
        }
    }

    pub fn set(on: bool) -> Result<(), String> {
        if !on {
            // SAFETY: deletes one value of our own; "not there" counts as done.
            let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) };
            return if r.is_ok() || status() == Status::Off { Ok(()) } else { Err(format!("{r:?}")) };
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let cmd = super::run_command(&exe.to_string_lossy());
        let wide: Vec<u16> = cmd.encode_utf16().chain([0]).collect();
        // SAFETY: REG_SZ data: the UTF-16 string with its NUL, `wide.len() * 2` bytes.
        let r = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(wide.as_ptr().cast()), (wide.len() * 2) as u32) };
        if r.is_ok() {
            Ok(())
        } else {
            Err(format!("{r:?}"))
        }
    }
}

/// Windows: the Run value — the path quoted (it has spaces: "C:\Program Files\…"), then
/// `--background` for a start without a window.
#[cfg_attr(not(all(feature = "desktop", windows)), allow(dead_code))]
fn run_command(exe: &str) -> String {
    format!("\"{exe}\" --background")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_run_value_quotes_the_path_and_starts_hidden() {
        assert_eq!(run_command(r"C:\Program Files\Mono\Mono.exe"), r#""C:\Program Files\Mono\Mono.exe" --background"#);
    }

    #[test]
    fn the_switch_shows_on_while_macos_waits_for_the_ok() {
        assert!(Status::On.switch_on() && Status::NeedsApproval.switch_on());
        assert!(!Status::Off.switch_on() && !Status::Unavailable.switch_on());
    }
}
