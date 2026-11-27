# Mono

A calm calendar (with an optional to-do list) written in **Rust** ([Dioxus 0.7](https://dioxuslabs.com)).
Liquid-glass panels, five colour palettes, spring animations, seven languages.

**Free and open source (GPL-3.0-or-later).** No accounts, no ads, no tracking, nothing is sold —
your data stays on your device. You can read every line and build it yourself (see below).
The name “Mono” and its icon are reserved by the author: forks must use their own name and icon
(see [NOTICE.md](NOTICE.md)). Legal pages: [legal/](legal/).

## Run in the browser

```bash
./build.sh            # debug build → dist/
python3 serve.py      # http://localhost:8080
```

`./build.sh release` makes a small optimized build.

## Run as a macOS app

```bash
./build-desktop.sh    # builds Mono.app in dist-desktop/ (--universal: Apple silicon + Intel)
open dist-desktop/Mono.app
```

## Run as a Windows app

On Windows 10 or 11 with Rust and the Visual Studio C++ build tools:

```powershell
cargo build --profile desktop --no-default-features --features desktop
target\desktop\mono.exe
```

The same app as on the Mac, with Windows' own title bar, the date in the system tray (closing the
window keeps Mono there; Quit is in the tray menu), Windows notifications while Mono runs, and
`Ctrl` in place of `⌘`. Starting it again brings the running copy forward. Releases (a Mac `.dmg` /
`.zip`, a Windows installer and a portable `.zip`) are built by GitHub Actions on every `v*` tag:
see [docs/RELEASING.md](docs/RELEASING.md).

## Features

- **Calendars as projects**: “My calendars” and “Other calendars” (shared with you), like Google
  Calendar — each with its colour, icon, description and default reminder. The scope switcher in the
  toolbar (or ⋯ → *Open as a project*) shows one calendar on its own; new events go into it.
- **Share a calendar by link**: the events travel inside the link’s `#fragment` (never sent to a
  server). The recipient previews it and adds a read-only copy. Also as an `.ics` file.
- **Customization**: three saved *looks*. Background: a soft glow (strength, motion), plain, a colour
  gradient (8 presets or your own colour), or your photo, GIF / animated WebP or short video (MP4, MOV,
  WebM, up to 40 MB, speed ¼×–3×; it pauses while Mono isn't in front) with brightness, saturation,
  blur and position. Style: font (System, Rounded, Serif, Mono) and texture (grain, paper). Layout:
  glass strength, density, corners, event style, text size and the sidebar blocks (drag to reorder,
  switch off).
- **First run**: welcome + language, your name, time zone / week start / time format, then a
  five-step tour (Settings → About → *Show the tour again*).
- **Time zones**: pick the clock’s zone (or follow the system) and a second zone beside the hours.
- **View options**: hide weekends, dim past events, working hours, single-key shortcuts on/off.
- **To-do list** is optional (Settings → General); when off, nothing about tasks is shown.
- **Views**: Day (with agenda), 3 / 4 Days, Week, Month, Year (density heat-map).
- **Click an event** to see its details in a card; **Edit** (or double-click, `E`) opens the editor.
- **Drag & drop**: drag on the grid to create, drag events to move (the grid auto-scrolls at the edges),
  drag the bottom edge to resize, drag events between days in Month view.
- **Tasks**: sidebar list grouped by Overdue / Today / Upcoming / Someday, sorted by priority.
  Drop a task on the calendar to time-block it. Completing plays a soft sound and a strike-through animation.
- **Priority**: none / low / medium / high, shown as a red / amber / green flag.
- **Calendars** (Study, Work, Sport…): create your own with a name, one of 12 colours and an icon;
  hide them (⌥-click in the sidebar shows only one), export one calendar, delete it with its events.
  Type `#study` in quick add to put an event into that calendar.
- **Palettes** (Settings → Appearance): Graphite, Glass, Vivid, Paper, Aurora — each in light and dark.
- **Quick add (⌘K)**: natural language in English, Russian, Ukrainian, German, French, Spanish and Dutch —
  `Lunch with Alex tomorrow 1pm`, `завтра в 15 созвон 1ч #работа`, `Zahnarzt Freitag um 10 !!`,
  `every monday 9 standup`. Also searches events and runs commands.
- **Reminders**: per event (or a default), with a glass banner, a calm chime and a system notification. Up to five per event. The Mac app schedules them (and the morning summary) with macOS a week ahead, so they arrive even when Mono is closed; on Windows they arrive while Mono runs, also from the system tray; in the browser, while the page is open.
- **Repeating events** with “this event / all events” for move, resize and delete.
- **Undo / redo** for everything (⌘Z / ⇧⌘Z) plus an undo button in every toast.
- **Soft sounds** (synthesised, no audio files) for completing, creating, deleting, dropping and theme changes.
- **Themes**: Dark, Light, System — switching theme or palette animates as a circular reveal from the click.
- **7 languages**: English, Русский, Українська, Deutsch, Français, Español, Nederlands (follows the system on first run).
- **Import** (File → Import, ⌘O, or drop files on the window): `.ics` / `.ical` / `.vcs`, a Google Takeout `.zip`,
  CSV (Google / Outlook / Todoist exports), task lists in `.txt` / `.md`, Mono backups. Every source can go into an
  existing calendar or a new one. **Export** `.ics`, JSON backup & restore.
- **Subscribe by link** (sidebar → Other calendars, ⌘K, Settings → Data, File → Subscribe to Calendar…): follow an
  `.ics` / `webcal://` feed such as a university timetable. It is read-only and refreshes itself (at start when older
  than an hour, then every 3 hours, or on “Refresh now”). The desktop app downloads with the system `curl`; in the
  browser the feed's server must allow cross-origin reads (CORS), otherwise Mono says so. Its events are ordinary
  events in `.ics` export and backups; the feed's own alarms are dropped in favour of the calendar's reminder setting.
- **Sync between your devices** (Settings → Data): no account — pair a phone or another computer by scanning a
  QR code (or pasting the pairing link). Calendars, events, tasks and “Recently deleted” are end-to-end encrypted
  (AES-256-GCM) and kept in a small relay that only ever sees ciphertext (`relay/`, see `relay/README.md`).
  Each device keeps its own settings, holidays and subscription downloads; edits made on two devices at once are
  merged item by item.
- **Extras**: public holidays for 18 countries (offline), moon phases, a morning summary, the date in the
  macOS menu bar / Windows system tray, print & PDF, Battery saver, “Recently deleted” (30 days).
- **Widgets**: a compact “Today” widget (web `?widget`, desktop window), installable PWA — see `docs/WIDGETS.md`.
- Data is stored locally (browser `localStorage`; the desktop app uses
  `~/Library/Application Support/Mono/data.json` on a Mac and `%APPDATA%\Mono\data.json` on Windows).

## Keyboard

| Key | Action |
| --- | --- |
| ⌘K, N, / | Quick add & search |
| D X W M Y (1–5) | Day / N Days / Week / Month / Year |
| E, ↵ | Edit the selected event |
| ← → (K J) | Previous / next (like Google Calendar) |
| T | Today |
| S, ⌘\ | Toggle sidebar |
| ⌫ | Delete selected event |
| ⌘Z, ⇧⌘Z | Undo / redo |
| ⌘, | Settings |
| ? | Shortcuts |
| Esc | Close |

On Windows (and other PCs) ⌘ is `Ctrl` and ⇧ is `Shift`; the app shows the hints that way there.

## How to publish

Three pieces, all free. Step by step, for non-experts: [docs/RELEASING.md](docs/RELEASING.md#how-to-publish-step-by-step).

In this order (the *Website* workflow refuses to publish while an address is still a placeholder):

1. **Repository + GitHub Pages.** Create a public repository on GitHub and set Settings → Pages →
   Source to *GitHub Actions*. The site's address is then known: `https://<you>.github.io/<repository>`.
2. **Sync relay → Cloudflare Workers (free plan).** GitHub Pages only serves files, so the small relay
   that passes encrypted calendars between devices runs on Cloudflare: see `relay/README.md` (about
   15 minutes).
3. **Fill in the addresses**: `SITE`, `REPO` and `SYNC_RELAY` in `src/links.rs`, and `https://github.com/pr1ludius/mono` and the
   other placeholders in the site and the legal texts (`site/README.md`). For in-app updates of the
   desktop apps also `UPDATES` and `UPDATE_KEYS` (optional; see `docs/RELEASING.md`, "How to ship an update").
4. **Website + web app.** Push to `main`: `.github/workflows/pages.yml` builds the web app and publishes
   `site/` with the app under `/app/`, and does so again on every push.
5. **Downloads → GitHub Releases.** `git tag v0.1.0 && git push --tags` runs
   `.github/workflows/release.yml`, which builds the Mac and Windows apps and attaches them to a
   release. The site's Download buttons point there. When an address changes later, raise the version
   in `Cargo.toml` first and tag that new version, so the desktop apps get it too.

Also: `legal/` holds the Terms, Privacy Policy and Acceptable Use (EN + RU); fill in their placeholders
and have a lawyer review them before publishing. `docs/WIDGETS-RESEARCH.md` is about how real desktop
widgets could be added (macOS, Windows, Linux).

## Code map

| File | What |
| --- | --- |
| `src/model.rs` | Persisted data: events, tasks, settings |
| `src/i18n/` | One file per language (`en.rs` is the reference) |
| `src/sound.rs` | Soft Web Audio sounds |
| `src/cal.rs` | Recurrence expansion, overlap layout, month grids |
| `src/parse.rs` | Natural-language quick-add parser (7 languages, priority) |
| `src/ics.rs` | iCalendar import / export |
| `src/subscribe.rs` | Calendars subscribed by link: download (curl / fetch), refresh schedule, replacing events |
| `src/sync.rs` | Sync between devices: keys from the pairing secret, encryption, item-by-item merge, relay requests |
| `relay/` | The sync relay: Cloudflare Worker (`worker.js`) and a local test server (`dev_relay.py`) |
| `src/state.rs` | Signals, undo/redo, navigation, drag & drop |
| `src/ui/` | Components: toolbar, sidebar, time grid, month, year, event card, inspector, palette, settings |
| `src/widget.rs`, `src/desktop.rs` | Today widget, the desktop windows, macOS menu bar and widget window |
| `src/tray.rs` | The date in the macOS menu bar / Windows system tray, with today's and tomorrow's events |
| `src/win.rs` | Windows: one running copy, toasts, language / region / time zone, opening links |
| `build.rs`, `packaging/windows/` | Windows: icon + version in Mono.exe (rc.exe), the NSIS installer |
| `.github/workflows/release.yml` | Release builds for macOS and Windows (see `docs/RELEASING.md`) |
| `.github/workflows/pages.yml` | The website + web app on GitHub Pages (`site/` at the root, the app under `/app/`) |
| `site/` | The website and the legal pages (see `site/README.md`) |
| `src/mac_notify.rs` | Reminders and the morning summary scheduled as macOS notifications (UserNotifications) |
| `assets/style.css` | The whole look: tokens, glass, categories, animations |

Tests: `cargo test --no-default-features --features desktop` (native) runs the calendar, parser and ICS tests.
