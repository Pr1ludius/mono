# Mono widgets

Mono has a compact, read-only **"Today" widget**: today's date, a **Now** card with a thin
progress bar (or **Up next** when nothing is running), the rest of today's events (time,
category glyph, priority dot) and today's open tasks (due today or overdue). It follows the
app's theme, language, 12/24 h setting and hidden categories, and refreshes itself.

Everything below is pure Rust (Dioxus) plus a little web glue. No Xcode is needed.

## What exists now

| Where | How to open it | Refresh |
|---|---|---|
| **Browser** | `http://…/?widget` (or `#widget`) | Every 20 s, plus right away when another tab saves (`storage` event) and when the page becomes visible again |
| **iPhone / iPad** (PWA) | Safari → open Mono → **Share → Add to Home Screen** | Same as the browser |
| **Android / desktop Chrome / Edge** (PWA) | Open Mono, then **Install app** (address bar or ⋮ menu). Long-press the icon and pick the **Today** shortcut | Same as the browser |
| **Mac app**, inside Mono | **Window → Show Today Widget** (⇧⌘W) opens a small 320×440 window near the top-right of the screen | Within ~1 s of any change in the main window (same process), and every 20 s from disk |
| **Mac app**, widget only | `Mono.app/Contents/MacOS/Mono --widget` | Every 20 s from `~/Library/Application Support/Mono/data.json` |

### Installing on a phone

1. On the Mac, build and serve with LAN access: `./build.sh && python3 serve.py 8080 --lan`.
2. On the phone, on the same Wi-Fi, open `http://<the Mac's IP>:8080/` in Safari or Chrome.
3. **Share → Add to Home Screen** (iOS) or **Install app** (Android).

Mono then opens full-screen without browser chrome, with its own icon. On Android the
**Today** shortcut appears when you long-press the icon. To get the widget page from iOS,
add `http://…/?widget` to the Home Screen as a second icon.

Offline use needs the service worker, which browsers only allow on **HTTPS or `localhost`**.
On a plain-HTTP LAN address the app still installs and works, but it needs the Mac to be
reachable. To make it fully offline on the phone, host `dist/` on any static HTTPS host
(GitHub Pages, Netlify, Cloudflare Pages, …).

Note: on the web, data lives in the browser's `localStorage` for that address. A phone and
a Mac do not share data; the desktop app uses its own `data.json` file.

### Desktop widget window

- Drag it by any empty area. Close it with the red button or ⌘W.
- **Open Mono** in the widget brings the calendar back. If the process was started with
  `--widget`, it opens the calendar window in the same process.
- Closing the main window now **hides** it, like Calendar.app. The app keeps running, so
  the widget stays live. Click the Dock icon or use **Window → Calendar** (⌘0) to bring it
  back, and ⌘Q to quit.
- **Start at login**, widget only: macOS Login Items cannot pass arguments, so use a
  LaunchAgent. Save as `~/Library/LaunchAgents/app.mono.widget.plist`, then run
  `launchctl load ~/Library/LaunchAgents/app.mono.widget.plist`:

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>app.mono.widget</string>
  <key>ProgramArguments</key><array>
    <string>/Applications/Mono.app/Contents/MacOS/Mono</string>
    <string>--widget</string>
  </array>
  <key>RunAtLoad</key><true/>
</dict></plist>
```

## Menu bar (Mac app)

The Mac app now has a real menu bar, so **Settings** is always one click away:
**Mono → Settings…** (⌘,).

- **Mono**: About, Settings…, Hide, Hide Others, Show All, Quit
- **Edit**: Undo / Redo (inside a text field these undo the typing; otherwise they undo
  calendar changes), Cut, Copy, Paste, Select All
- **View**: Day ⌘1, N Days ⌘2, Week ⌘3, Month ⌘4, Year ⌘5 (the current view is checked),
  Today ⌘T, Quick Add ⌘K, Toggle Sidebar ⌘\, Toggle Light/Dark ⇧⌘L
- **Window**: Minimize, Zoom, Show Today Widget ⇧⌘W, Calendar ⌘0, Close, Bring All to Front
- **Help**: Keyboard Shortcuts ⌘/

## What a *native* widget would need (future)

Real Notification Center / desktop widgets on macOS and Home Screen / Lock Screen widgets
on iOS can only be built with Apple's **WidgetKit**, in **Swift/SwiftUI**. They cannot be
made from Rust or a web page.

1. **Full Xcode** from the App Store. The Command Line Tools installed now are not enough.
2. An **Apple Developer account**: free for running on your own devices, $99/year for
   distribution and App Groups on iOS.
3. A small Xcode project with:
   - a host app target, which can wrap the existing Rust binary on the Mac;
   - a **Widget Extension** target (SwiftUI `TimelineProvider` + views) that redraws the
     same layout as `src/widget.rs`;
   - an **App Group** (for example `group.app.mono`), so the app and the extension share a
     container.
4. Mono writes `data.json` into the App Group container instead of
   `~/Library/Application Support/Mono/`. A ~10-line change in `src/platform.rs`: resolve
   the path with `containerURLForSecurityApplicationGroupIdentifier`, or write a copy
   there. The extension decodes the same JSON (`events`, `tasks`, `settings`) with a
   `Codable` struct.
5. After each save, the app calls `WidgetCenter.shared.reloadAllTimelines()`, because
   widgets refresh on a timeline, not live. From Rust that is a tiny Swift/ObjC shim. The
   provider also schedules entries at each event's start and end so "Now" stays correct.
6. For **iPhone**, the calendar itself must also exist as an iOS app, for example Dioxus
   mobile (`dx bundle --platform ios`). The widget extension is then added to that Xcode
   project in the same way.

Until then, the PWA + `?widget` page (phone) and the widget window (Mac) cover the same
"glance at today" need.
