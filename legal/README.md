# Mono legal documents

> **These are templates written by an AI (Claude, made by Anthropic), not by a lawyer.**
> No legal professional has reviewed them, and they are not legal advice. Before you publish
> them or rely on them, have them checked by a lawyer qualified in your jurisdiction, and in
> the EU and Russia too if you expect users there.

## Files

| File | What it is |
| --- | --- |
| `terms.en.md`, `terms.ru.md` | Terms of Use for the app (web, PWA, macOS and its widget, Windows) and the website |
| `privacy.en.md`, `privacy.ru.md` | Privacy Policy, with a plain-language summary at the top |
| `aup.en.md`, `aup.ru.md` | Acceptable Use Policy: sharing, builds and forks, the website and the sync server, reporting |
| `../LICENSE` | GNU GPL v3 text, copied byte for byte from https://www.gnu.org/licenses/gpl-3.0.txt (SHA-256 `3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986`) |
| `../NOTICE.md` | Copyright line, GPL notice, and the terms reserving the "Mono" name and icon, in English and Russian |

English is the reference version, and Terms §16 says it prevails. The Russian files are written as natural Russian, not word-for-word translations, but they say the same thing. If you change one language, change the other.

## Placeholders to fill

Every file uses the same placeholders, Russian files included, so one search-and-replace fills them all.

| Placeholder | What to put there | Used in |
| --- | --- | --- |
| `[AUTHOR NAME]` | Your legal name. A pseudonym makes it harder to enforce the brand terms. | all files |
| `[CONTACT EMAIL]` | An address you actually read, ideally one just for Mono | all files |
| `[WEBSITE URL]` | The official website, e.g. `https://…` | terms, privacy, aup |
| `[SOURCE CODE URL]` | The public repository URL | terms, privacy |
| `[HOSTING PROVIDER]` | Company name, ideally linked to its privacy policy | terms, privacy |
| `[SYNC RELAY PROVIDER]` | The company that hosts Mono's sync relay (the server in `relay/`), ideally linked to its privacy policy. If you deploy `relay/` as described in `relay/README.md` (Cloudflare Workers with Durable Objects), this is Cloudflare, Inc. | terms §6, §9; privacy §3, §4, §7, §11 |
| `[COUNTRY/JURISDICTION]` | Usually your country of residence. **In `terms.ru.md` use the genitive case:** «право Российской Федерации», «суды Российской Федерации». | terms §15 |
| `[LIABILITY CAP]` | A fixed amount, e.g. "EUR 50" / «50 евро». Ask the lawyer, because a zero cap may be void for consumers. | terms §13 |

**Effective date:** 4 December 2026 in all three documents (AI assistants, the connector for Claude and the update check were added then). Change it whenever you change the text.

Check that nothing is left unfilled:

```bash
grep -rnE "\[(AUTHOR NAME|CONTACT EMAIL|WEBSITE URL|SOURCE CODE URL|HOSTING PROVIDER|SYNC RELAY PROVIDER|COUNTRY/JURISDICTION|LIABILITY CAP)\]" legal NOTICE.md
```

Example replacement on macOS (`|` as the delimiter because URLs contain `/`):

```bash
sed -i '' 's|\[WEBSITE URL\]|https://example.org|g' legal/*.md NOTICE.md
```

## Facts the documents rely on

These statements were checked against the source code on 16 November 2026 and brought up to date on 18 November 2026 (the Windows app, scheduled macOS notifications, share links, backgrounds and your own sounds, what "Erase all data" removes), except the sync statements, which were written on 17 November 2026 from the feature's description (see the sync bullet below). If the app changes, update the documents so they stay true.

- **No network code, except calendar subscriptions, optional sync, the desktop update check and the optional connector for Claude.** Mono sends no analytics, telemetry or crash reports. `index.html` and the CSS load no third-party scripts, fonts or images. Apart from sync, the only requests the app makes are downloads of calendars the user subscribed to by link (`src/subscribe.rs`): a plain GET of that URL when subscribing, every 3 hours while Mono runs, and on "Refresh now" — desktop via the system `curl` (user agent "Mono calendar"), web via `fetch()` without cookies or referrer. Privacy §3 "Calendar subscriptions" describes this. Sync, AI assistants, the connector and updates are described in the bullets below.
- **Sync between devices** (`src/sync.rs`, `relay/`) is off by default (Settings → Data → Sync between devices), needs no account and pairs devices with a QR code or a pairing link/code carrying a 32-byte secret. Calendars (names, colours, icons, subscription links), events, tasks and "Recently deleted" are compressed and encrypted on the device with AES-256-GCM, key derived from the secret with HKDF-SHA256. Settings, the holidays calendar and the events of subscribed calendars are not synced. Per group of devices the relay keeps one box: box id, SHA-256 of the write token, ciphertext, size, ETag (hash of the ciphertext), time of last write. Against abuse it keeps per-IP counters (uploads, new boxes) for at most 24 hours and a total of the space used. Limits: 2 MB per box, rate limits per IP, new boxes refused when full. A box is deleted 180 days after the last sync. "Turn off on this device" forgets the secret but leaves the box; "Erase all data" turns sync off on that device first. Requests carry no cookies: `fetch()` on the web, the system `curl` on the desktop. Most of the Privacy Policy, Terms §6 "Sync between devices" and AUP §3 rely on this. **Check the numbers (2 MB, 24 hours, 180 days) and the per-IP counters against `relay/worker.js` (`MAX_BYTES`, `KEEP_MS`) and `relay/README.md` before publishing.**
- **Storage.** The web version uses browser `localStorage`. The desktop apps write plain, unencrypted JSON to `~/Library/Application Support/Mono/data.json` (macOS) or `%APPDATA%\Mono\data.json` (Windows); uninstalling leaves that folder in place.
- **Backgrounds and your own sounds** (`src/ui/backdrop.rs`, `src/sound.rs`, `src/platform.rs`). Photos, GIFs and videos picked as a background and sound files picked for Mono's sounds are copied onto the device: on the web into `localStorage` (photos) and IndexedDB (animations, videos, sounds), on the desktop into `bg-N.*` / `snd-*.media` files next to `data.json`. They are part of the settings side, so they are not synced and not in the `.json` backup. Privacy §1 says so.
- **"Erase all data"** (`sync::erased`, the Erase button in `src/ui/settings.rs`) deletes calendars, events and tasks. It keeps the settings (name, world clock, looks, sounds) and does not delete background or sound files. The Privacy summary and §10 and Terms §14 say this and point to clearing the site's data or deleting the `Mono` folder to remove everything.
- **Updates** (`src/update/service.rs`, `dl/`): the desktop apps fetch `latest.json` from `UPDATES` in `src/links.rs` (https://dl.monocalendar.app, a Cloudflare Worker with static files) about 60 s after start, then every 24 h while Mono runs, and on "Check now", with the system `curl` and the user agent `Mono/<version>`; nothing from the calendar. On by default; off with Settings → About → "Check for updates automatically" (`settings.auto_update`). Downloads are installed only on "Restart to update". Privacy §4 "Updates", §6, §10, §12 rely on this. Apart from updates, the desktop apps never contact the website.
- **AI assistants on this computer** (`src/mcp/`): off until "Allow AI assistants (MCP)" (`settings.mcp_enabled`). Assistant apps on the same computer start `Mono --mcp` and talk to the running Mono locally (`src/mcp/bridge.rs`); nothing goes through our servers. The tools (`src/mcp/tools.rs`) read calendars, events and tasks and create, change, complete and delete them; every change shows in Mono with Undo. What an assistant receives goes to its provider under their policy. Privacy §3 "AI assistants" and Terms §6 rely on this.
- **The connector for Claude** (`connect/worker.js`, `src/mcp/connect.rs`, desktop apps only): off until "Link Claude". Mono keeps a WebSocket to https://connect.monocalendar.app (`CONNECT` in `src/links.rs`), pinging every 40 s; Claude's requests and Mono's answers pass through the Worker's memory and are never stored or logged (no `console.log`, no `[observability]` in `connect/wrangler.toml` — keep both that way). Stored per room (Durable Object): random account id, SHA-256 of Mono's key, SHA-256 of tokens with the client's name and times, Mono's tools and instructions, version, "Mac"/"Windows", last-seen time; the pairing code while shown (10 min, single use, dropped on Cancel or on any hello without `pair`). Directory: pairing codes, self-registered clients (name, callbacks) until unused 180 days. Per-IP counters at most 24 h (`LIMITS`). Access tokens 1 h, refresh tokens 90 d and rotated (`ACCESS_TTL`, `REFRESH_TTL`). Unlink (`forget`) deletes the room; a room with no tokens left and no connection for 30 days is deleted (`IDLE_ROOM`). The key is in `connector.json` (0600) in the data folder, never synced. Privacy §3 "Mono's connector", §4, §6, §7, §9, §10, §11, Terms §6 and AUP §3 rely on this. **Check these numbers against `connect/worker.js` before publishing changes.**
- **Claude's name.** "Claude" is a trademark of Anthropic, PBC; Mono uses it only to say what it works with. Terms §6 and the connector's code page say Mono is independent and not affiliated with Anthropic. Do not use Anthropic's or Claude's logos, and do not call the connector official.
- **Notifications** use the browser Notification API on the web. On a Mac, `src/mac_notify.rs` schedules the reminders of the next 7 days (and the morning summary) with UserNotifications ahead of time, so they arrive while Mono is closed; outside an app bundle it falls back to `osascript`, shown while Mono runs. On Windows, `src/win.rs` shows toasts while Mono runs, also from the system tray after the window is closed. Privacy §3 "Reminders" relies on this.
- **UI labels** quoted in the documents exist in both languages: Settings → Data → Backup / Export .ics / Erase all data / Sync between devices → "Have your own sync server?" → "Your own sync server" / Turn off on this device, "Only show when I’m busy", "Recently deleted", and «Настройки → Данные → Резервная копия / Экспорт .ics / Стереть все данные / Синхронизация устройств → Есть свой сервер синхронизации? → Свой сервер синхронизации / Выключить на этом устройстве», «Показывать только занятость», «Недавно удалённые».
- **Share links** (`src/share.rs`, `src/ui/share_sheet.rs`) work: the calendar, including event notes and locations, is compressed and base64-encoded into `#share=…`. With "Only show when I’m busy" every title becomes "Busy" and notes, places and the calendar's description are left out. The share sheet can also save the calendar as an `.ics` file. It is not encrypted, which is why the documents say anyone with the link can read it. When the link is opened, the app clears it from the address bar. Keep the data only in the fragment, with no link shortener, server copy or analytics on the page that opens links.
- **Hosting.** Find out whether `[HOSTING PROVIDER]` sets any cookies (some CDNs add security cookies) or turns on visitor analytics by default. Switch analytics off. If any cookie remains, list it in Privacy §2 and §4, and add the provider's log retention period if it publishes one.
- **Backgrounds from the internet.** Backgrounds and sounds are only ever files the user picks on the device. If a picture or sound is ever fetched from an online service, the Privacy Policy must say so.
- **Promise in Privacy §12.** Sync, AI assistants and the connector were added on these terms: opt-in and explained in the policy and the app. The update check is the one stated exception (on by default, nothing from the calendar, can be turned off). Anything else that sends data somewhere new must be opt-in and explained beforehand too. Keep that promise or change the text.

## Questions for the lawyer

1. **Governing law and consumer law:** the choice of jurisdiction, and which mandatory consumer protections apply in the EU and in Russia (Закон РФ «О защите прав потребителей») to free software.
2. **Warranty disclaimer and liability cap:** whether they are enforceable for consumers, and what amount to choose.
3. **Personal data law:** GDPR for EU users, including whether you need a data processing agreement with `[SYNC RELAY PROVIDER]` (Cloudflare also hosts the connector and the update server; its customer DPA is offered as part of its terms) and whether the encrypted sync boxes and per-IP counters count as personal data. The connector passes calendar content through in plain form (in memory, over HTTPS): confirm the legal basis (Privacy §6) and the transfer wording (§11). Russia's 152-FZ «О персональных данных»: whether contact emails or the host's server logs make you an «оператор», and whether that brings duties such as database localisation (art. 18(5)), notifying Roskomnadzor, or a separate consent form.
4. **Name and icon:** whether it holds up to keep the icon artwork outside the GPL and reserve the name under GPL §7(c) and §7(e). The repository has no remote, so the icon has apparently never been published under the GPL. Settle this before the first public release. "Mono" is a common word and is also the name of a well-known open-source software project, so run a trademark search and consider registering the mark. A non-free icon may also keep Mono out of some Linux distributions and free-software app stores.
5. **Contributions:** if you accept outside code, decide whether you want a DCO (Developer Certificate of Origin) or a contributor agreement.
6. **App stores:** the Mac App Store's terms are widely considered incompatible with the GPL. Direct, notarised downloads avoid the problem. Any store listing will still ask for a privacy policy URL and privacy disclosures.

## Before publishing

- Publish the documents on the website. `src/links.rs` (being written separately) expects them at `SITE/terms.html`, `SITE/privacy.html` and `SITE/aup.html`, so use those names or change the code. Give each page an English/Russian switch, and link the pages from the site footer and from the app. The relative links between the Markdown files (`aup.en.md` and so on) will need updating once they become HTML pages.
- `src/links.rs` has its own placeholders, `SITE` (`https://YOUR-SITE.example`) and `REPO`. Give them the same values as `[WEBSITE URL]` and `[SOURCE CODE URL]`.
- **Sync relay.** Before you turn sync on for everyone (the Website workflow won't publish the site before): deploy `relay/` as described in `relay/README.md` and set `SYNC_RELAY` in `src/links.rs`; fill in `[SYNC RELAY PROVIDER]`; find out how long the provider keeps its own request logs, and whether it adds analytics or cookies, and add the retention period to Privacy §3 and §4 if it publishes one; and confirm that the deployed relay matches the limits and retention the documents state (see "Sync between devices" above).
- **GPL §7** requires the additional name and icon terms to be stated in the relevant source files, or a notice saying where to find them. Add a "License" section to the main `README.md` that points to `LICENSE` and `NOTICE.md`. Ideally also add a two-line header to each source file: `// SPDX-License-Identifier: GPL-3.0-or-later` and `// See NOTICE.md for the Mono name and icon terms.`
- **GPL §4** requires recipients to get a copy of the licence. `build-desktop.sh` puts `LICENSE` and `NOTICE.md` into `Mono.app/Contents/Resources/`, and the Windows `.zip` and installer carry `LICENSE.txt` and `NOTICE.txt` (`.github/workflows/release.yml`). The web `dist/` doesn't carry them yet; the website links them from every page (`license.html`, `LICENSE.txt`).
- Add `license = "GPL-3.0-or-later"` to the `[package]` section of `Cargo.toml`.
- None of the existing project files were changed. Only the files listed above were added.
