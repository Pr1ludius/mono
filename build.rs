//! Build script. A Windows (MSVC) build embeds the app icon and the version details into
//! Mono.exe, so Explorer, the taskbar, the window and Task Manager show "Mono" with its icon
//! (dioxus also picks the icon up for the window: resource 32512). The icon is
//! assets/icon/MonoDark.ico (one look for light and dark since Round 44; the name stays).
//! Round 19 — every build
//! (web too) takes this version's release notes, `release-notes/<version>.json`, when there
//! are some (src/update/whats_new.rs).
//!
//! The resource script is compiled with `rc.exe` from the Windows SDK, which comes with the
//! MSVC build tools a Windows build needs anyway (or set `RC=path\to\rc.exe`). Without it the
//! app still builds, with a generic icon (release builds set MONO_REQUIRE_ICON=1 to make that
//! an error instead). On every other target this does nothing.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Mono.exe's own icon, in assets/icon/ (what Explorer, the Start menu, a pinned taskbar
/// button and the windows show, also before Mono has ever run).
const APP_ICON: &str = "MonoDark.ico";

/// Round 45 — the other icons (Settings → Appearance → App icon), assets/icon/alt/<name>.ico,
/// as icon resources of their own: `AppIcon::resource` in src/model.rs names the same ids.
const ALT_ICONS: [(u16, &str); 5] = [(101, "black"), (102, "light"), (103, "colour"), (104, "newyear"), (105, "night")];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon/{APP_ICON}");
    for (_, name) in ALT_ICONS {
        println!("cargo:rerun-if-changed=assets/icon/alt/{name}.ico");
    }
    println!("cargo:rerun-if-env-changed=RC");
    println!("cargo:rerun-if-env-changed=MONO_REQUIRE_ICON");
    // The app's version may come from the release workflow instead of Cargo.toml (src/update.rs).
    println!("cargo:rerun-if-env-changed=MONO_VERSION");
    release_notes();
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os == "windows" && target_env == "msvc" {
        windows_resources();
    }
}

/// Round 19 — `release-notes/<version>.json` (the version as in the app: MONO_VERSION, else
/// Cargo.toml's) into OUT_DIR/release-notes.json for `include_str!`; an empty file when this
/// version has none. Checked by the app when it reads them, not here (no JSON reader in a
/// build script); the release tool refuses a broken file.
fn release_notes() {
    println!("cargo:rerun-if-changed=release-notes");
    let version = std::env::var("MONO_VERSION").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap_or_default());
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default());
    let safe = !version.is_empty() && version.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'));
    let file = manifest.join("release-notes").join(format!("{version}.json"));
    let notes = if safe { std::fs::read_to_string(&file).unwrap_or_default() } else { String::new() };
    if notes.len() > 64 * 1024 {
        println!("cargo:warning={} is over 64 KB: not built in", file.display());
    }
    let notes = if notes.len() > 64 * 1024 { String::new() } else { notes };
    std::fs::write(out.join("release-notes.json"), notes).expect("write OUT_DIR/release-notes.json");
}

fn windows_resources() {
    let required = std::env::var_os("MONO_REQUIRE_ICON").is_some_and(|v| !v.is_empty() && v != "0");
    let fail = |why: &str| {
        if required {
            panic!("{why} (MONO_REQUIRE_ICON is set)");
        }
        println!("cargo:warning={why}");
    };
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default());
    let Some(rc) = find_rc() else {
        // Checking for Windows from a Mac or Linux (`cargo check --target …`) can't link an
        // .exe anyway: stay quiet there.
        if cfg!(windows) || required {
            fail("rc.exe (Windows SDK) not found: Mono.exe gets no icon. Set RC=path\\to\\rc.exe.");
        }
        return;
    };
    let script = out.join("mono.rc");
    let res = out.join("mono.res");
    if std::fs::write(&script, resource_script(&manifest.join("assets").join("icon"))).is_err() {
        fail("could not write the resource script: Mono.exe gets no icon.");
        return;
    }
    let ok = Command::new(&rc)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res)
        .arg(&script)
        .status()
        .is_ok_and(|s| s.success());
    if ok {
        // link.exe takes compiled resources (.res) as an input file.
        println!("cargo:rustc-link-arg-bins={}", res.display());
    } else {
        fail("rc.exe failed: Mono.exe gets no icon.");
    }
}

/// The icon (as resource 32512, the id dioxus looks for), the other icons (ALT_ICONS) and a
/// VERSIONINFO block. Numbers instead of winver.h names, so no SDK include path is needed.
fn resource_script(icons: &Path) -> String {
    let path = |p: &Path| p.display().to_string().replace('\\', "\\\\");
    let alt: String = ALT_ICONS.iter().map(|(id, name)| format!("{id} ICON \"{}\"\n", path(&icons.join("alt").join(format!("{name}.ico"))))).collect();
    let icon = &icons.join(APP_ICON);
    // MONO_VERSION (the release workflow, from the tag) wins over Cargo.toml, as in the app.
    let version = std::env::var("MONO_VERSION").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap_or_default());
    let nums: Vec<String> = version.split(['-', '+']).next().unwrap_or("").split('.').map(|n| n.parse::<u16>().unwrap_or(0).to_string()).chain(std::iter::repeat("0".to_string())).take(3).collect();
    let (major, minor, patch) = (&nums[0], &nums[1], &nums[2]);
    let icon = path(icon);
    format!(
        r#"32512 ICON "{icon}"
{alt}
1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "FileDescription", "Mono"
            VALUE "FileVersion", "{version}"
            VALUE "InternalName", "Mono"
            VALUE "OriginalFilename", "Mono.exe"
            VALUE "ProductName", "Mono"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#
    )
}

/// `RC` if set, else rc.exe on PATH (a Visual Studio developer prompt), else the newest
/// Windows 10/11 SDK under "Windows Kits" that has one for this machine.
fn find_rc() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("RC").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    if let Some(p) = std::env::var_os("PATH").and_then(|path| std::env::split_paths(&path).map(|d| d.join("rc.exe")).find(|p| p.is_file())) {
        return Some(p);
    }
    let arch = match std::env::var("HOST").unwrap_or_default().split('-').next() {
        Some("aarch64") => "arm64",
        Some("x86_64") => "x64",
        _ => "x86",
    };
    let roots = ["ProgramFiles(x86)", "ProgramFiles"].iter().filter_map(std::env::var_os).map(|p| PathBuf::from(p).join("Windows Kits").join("10").join("bin"));
    let mut best: Option<(Vec<u32>, PathBuf)> = None;
    for root in roots {
        let Ok(dirs) = std::fs::read_dir(&root) else { continue };
        for d in dirs.flatten() {
            let name = d.file_name().to_string_lossy().to_string();
            let Ok(ver) = name.split('.').map(str::parse::<u32>).collect::<Result<Vec<_>, _>>() else { continue };
            let exe = d.path().join(arch).join("rc.exe");
            if exe.is_file() && best.as_ref().is_none_or(|(b, _)| ver > *b) {
                best = Some((ver, exe));
            }
        }
    }
    best.map(|(_, p)| p)
}
