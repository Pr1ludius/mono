# Mono Privacy Policy

**Effective date:** 4 December 2026

> **In short**
>
> - Your calendars, events and tasks stay on your device.
> - Sync between your devices is optional and off by default. When it is on, your calendar is end-to-end encrypted on the device, and our sync server keeps only data it cannot read.
> - No account, no analytics, no advertising, no tracking cookies.
> - We do not sell data. We have none to sell.
> - Shared links carry the calendar inside the link, after the "#" sign. Browsers do not send that part to any server.
> - AI assistants are optional and off by default too. If you connect one, such as Claude, it can read and change your calendar when you ask it to, and what it reads goes to the company that runs it, under that company's own policy. If you link Claude through Mono's connector, its requests and Mono's answers pass through our server on their way and are not stored there.
> - The desktop apps look for updates once a day, sending nothing from your calendar. You can turn this off.
> - Like any website, our hosting providers (for the website, the update server and, if you use them, the sync server and the connector) may keep standard server logs.
> - To delete your calendars, events and tasks on a device: Settings → Data → Erase all data. To remove everything, including settings, backgrounds and your own sounds, clear the website's data in your browser or delete Mono's folder. A synced copy is deleted automatically 180 days after your last device stops syncing.

This policy explains what happens to information when you use Mono (the web version, the installable web app, the macOS app and its widget, and the Windows app), the website at https://monocalendar.app, Mono's update server, Mono's sync server and Mono's connector for Claude. Mono is made by Pr1ludius ("we", "us"). You can reach us at hello@monocalendar.app.

## 1. What Mono keeps on your device

Mono works with what you type in or import: event titles, times, places, notes, any names you write down, tasks, calendars with their colours and icons, and settings such as language, theme and reminders.

- **Where it is stored.** In the web version: your browser's local storage for the website. In the macOS app: the file `~/Library/Application Support/Mono/data.json`. In the Windows app: the file `%APPDATA%\Mono\data.json`.
- **Backgrounds and your own sounds.** Pictures, GIFs and videos you choose as a background, and sound files you pick for Mono's sounds, are copied onto the device: into the browser's storage for the website in the web version, and next to `data.json` in the desktop apps. They stay on that device: they are not synced and are not part of a backup.
- **Where it goes.** Nowhere, unless you turn on sync between your devices or connect an AI assistant. Both are off by default. With sync, Mono encrypts your calendar on the device before it leaves, and the sync server keeps only data it cannot read. An AI assistant you connect gets what it asks Mono for, and if you link Claude through Mono's connector, those requests and answers pass through our server without being stored (see section 3). Apart from that, Mono contains no code that sends your content to us or to anyone else, and it works offline.
- **Language.** On first launch Mono reads your system language, on your device, to choose the interface language.
- **Offline copy.** An installed web app keeps Mono's program files (not your data) in the browser so it opens offline.

## 2. What Mono does not do

- No account, sign-in or email address is needed.
- No analytics, telemetry, crash reports or fingerprinting.
- No cookies for tracking, analytics or advertising.
- No ads, no data brokers, no selling or sharing of data for marketing.
- The app does not load scripts, fonts or images from other companies' servers.

## 3. Features that involve your device, other apps or servers

- **Reminders.** Your browser (once you allow it), macOS or Windows shows them. Mono hands the system only the reminder text, such as the event title and time. On a Mac, Mono hands macOS the reminders of the next seven days ahead of time, so they arrive even when Mono is closed; macOS keeps them on the device until they are shown or replaced. On Windows, Mono shows them while it runs, including from the system tray after you close its window.
- **Import.** Files such as `.ics`, `.vcs`, CSV or a Google Takeout `.zip` are read and converted on your device. Mono does not connect to Google or any other service to fetch them.
- **Calendar subscriptions.** If you subscribe to a calendar by link (for example a university timetable), Mono downloads it from that address on your device: when you subscribe, about every three hours while Mono is open, and when you choose Refresh now. The server at that address receives an ordinary request, as when you open the link in a browser: your IP address, the time, the link and the name of your browser or of the app ("Mono calendar"). Mono sends nothing from your own calendars. That server belongs to whoever published the link and follows their policies. To stop the requests, unsubscribe.
- **Export and backup.** `.ics` and `.json` files are saved where you choose. They are ordinary, unencrypted files, and anyone you give them to can read them.
- **Shared links.** The calendar is encoded after the "#" in the link: its events with their titles, times, places and notes or, if you choose "Only show when I’m busy", only the times, with titles, places and notes left out. You can also send the calendar as an `.ics` file instead. Browsers do not send the part after the "#" to the server, so our hosting provider sees only a request for the page. Anyone holding the link can read what it contains, and it may stay in browser history and in the apps used to send it. We cannot revoke it.
- **Widget.** The "Today" widget reads the same data on your device.

### Sync between devices (optional, off by default)

Sync keeps the same calendar on your own devices. It stays off until you turn it on in Settings → Data → Sync between devices. There is no account. You pair your devices with a QR code or with a pairing link or code. It carries a 32-byte secret, and everything else is derived from that secret on the device.

- **What leaves your device.** Your calendars (names, colours, icons and the links of subscribed calendars), events, tasks and "Recently deleted". Mono compresses them and then encrypts them on the device with AES-256-GCM, using a key derived from the pairing secret (HKDF-SHA256). Not synced: your settings (such as theme, language, hidden calendars and default reminder), the generated public-holidays calendar and the events of subscribed calendars. Each device downloads a subscribed calendar itself.
- **What the sync server keeps.** One "box" for each group of paired devices: a random-looking box id derived from the secret, a SHA-256 hash of the write token, the encrypted data, its size, a version tag (a hash of the encrypted data) and the time of the last write. The server never has the key, so it cannot read your calendar. Neither can we.
- **What the sync server sees.** Like any web server, the sync server and its host see your IP address and the time and size of each request. To protect the server from abuse, it keeps counters per IP address (how many uploads and how many new boxes) for at most 24 hours. It also keeps the total space used by all boxes, which is not personal data. In the web version, Mono talks to the sync server with the browser's `fetch()`; the desktop app uses the system's `curl`. Requests carry no cookies.
- **Who runs it.** Our sync server is hosted by Cloudflare, Inc. (https://www.cloudflare.com/privacypolicy/), which processes this data on our behalf and may keep its own logs under its own policy. You can run your own sync server instead (see `relay/README.md` in the source code) and enter its address under Settings → Data → Sync between devices → "Have your own sync server?" → "Your own sync server". Then nothing goes to our server, and whoever runs your server sees what ours would.
- **How long it is kept.** A box is deleted automatically 180 days after the last time any paired device synced with it. "Turn off on this device" makes that device forget the secret: it stops syncing, and its calendar stays on it. It does not delete the box. We cannot tell whose box is whose, so we cannot find or delete a particular box on request.
- **Who can read it.** Anyone with the pairing code, link or QR code can read and change the synced calendar. Pair only your own devices. A pairing link from someone else would give that person access to your calendar, and the app warns you about this. If you lose all your devices and the code, the synced copy cannot be recovered, because nobody else has the key.

### AI assistants (optional, off by default)

Mono can work with AI assistants that support the Model Context Protocol (MCP), such as Claude, Claude Code or Cursor. Nothing is connected until you set it up under Settings → Data → AI assistants, and you can turn AI assistants off there at any time.

- **What an assistant can do.** A connected assistant can read your calendars, events and to-dos and add, change, complete or delete them, when you ask it to in a conversation. While it works on your request it may also look things up on its own. Every change shows in Mono at once, and you can undo it there.
- **Where your data goes.** What Mono gives an assistant, for example a week's events or the result of a search, goes to the company that runs the assistant (Anthropic, PBC for Claude) and is handled under that company's terms and privacy policy (for Claude: https://www.anthropic.com/legal/privacy). The assistant may keep it in your conversation history. We do not control what an assistant or its provider does with it. Connect only assistants you trust.
- **Assistants on your computer**, such as Claude Desktop or Claude Code set up under "Allow AI assistants (MCP)", talk to Mono directly on the computer. Nothing passes through our servers.

#### Mono's connector for Claude on the web and on the phone

"Link Claude" (Settings → Data → AI assistants, in the desktop apps) lets Claude use Mono from claude.ai and the Claude apps on any device. It works through Mono's connector at https://connect.monocalendar.app, which we run on Cloudflare, Inc. (https://www.cloudflare.com/privacypolicy/). Cloudflare processes this data on our behalf.

- **How it works.** While it runs, Mono on your computer keeps a connection open to the connector. When Claude uses one of Mono's tools, Anthropic's servers send the request to the connector, which hands it to Mono over that connection. Mono does the work on your computer and sends the answer back the same way. So Mono has to be running (in the background is enough); when it is not, Claude is told that Mono isn't open.
- **What passes through.** Claude's requests and Mono's answers, which can include the titles, times, places and notes of your events, your to-dos and the names of your calendars. They are encrypted in transit (HTTPS) and pass through the connector's memory on their way. The connector does not store them, does not log them and has no analytics, and we do not look at them.
- **What the connector keeps**, for each Mono that is linked: a random account number; a SHA-256 hash of the secret key Mono made for itself; SHA-256 hashes of the access and refresh tokens it gave Claude, with the name Claude gave itself (such as "Claude") and when they were issued and expire; Mono's list of tools and its instructions for Claude, its version and whether it runs on a Mac or Windows; and when Mono last connected. While you link Claude, it also keeps the 8-letter code Mono shows, until the code is used, you press Cancel or 10 minutes pass. When Claude registers itself with the connector, it keeps Claude's name and the address Claude returns to, until they have gone unused for 180 days; these describe Claude, not you. Against abuse, it keeps counters per IP address for at most 24 hours. None of this contains your calendar.
- **What it sees.** Like any web server, the connector and its host see the IP address and time of each request: from your computer (Mono's connection), from the browser where you type the code, and from Anthropic's servers (Claude's requests).
- **How long it is kept.** Access tokens expire after one hour. Claude swaps its refresh token for a new one each time it renews access, and a refresh token unused for 90 days expires. Unlink in Mono deletes everything the connector keeps for your Mono at once, and Claude can no longer reach it. When no valid token is left and Mono has not connected for 30 days, everything is deleted automatically. Removing Mono from Claude's connectors stops Claude from using it; to delete what the connector keeps, press Unlink in Mono.
- **Who can link.** Anyone who has the code while it is valid could link their Claude to your Mono. Type it only into your own Claude and do not share it. Mono shows which Claude is linked and when it last made a request.

## 4. What the website, the servers and their hosts may log

The website is hosted by Cloudflare, Inc. (https://www.cloudflare.com/privacypolicy/). When your browser loads Mono, the provider's servers receive standard technical details: your IP address, the date and time, the file requested (without the "#" part), your browser and system type and the referring page. Hosting providers keep such logs to run and protect their service, under their own privacy policy. We do not use logs to identify or profile visitors and look at them, if at all, only to fix problems or deal with abuse.

If you turn on sync, your devices also contact the sync server, which is hosted by Cloudflare, Inc. (https://www.cloudflare.com/privacypolicy/). With each request it receives your IP address, the time and the size of the request, along with the encrypted data described in section 3. The provider may keep its own logs under its own privacy policy.

If you link Claude, Mono on your computer, your browser (when you type the code) and Anthropic's servers contact the connector, which is hosted by Cloudflare, Inc. (https://www.cloudflare.com/privacypolicy/). Section 3 describes what it receives and keeps. The provider may keep its own logs under its own privacy policy.

**Updates.** The desktop apps look for a new version at https://dl.monocalendar.app, hosted by Cloudflare, Inc. (https://www.cloudflare.com/privacypolicy/): about a minute after Mono starts, then once a day while it runs, and when you choose Check now. Each request carries your IP address, the time and Mono's version (in the form "Mono/0.1.4"), and nothing from your calendar. A new version is downloaded from the same address and installed only when you choose to restart Mono. To stop the daily check, turn off Settings → About → "Check for updates automatically".

Apart from this, the desktop apps do not contact the website themselves. Links they show, such as these documents, open in your browser.

## 5. If you contact us

If you email us, we receive your address and message and use them only to deal with your request. We do not add you to any mailing list, and we delete the correspondence when it is no longer needed, unless the law requires us to keep it. Issues posted where the source code is hosted may be public and follow that platform's policies.

## 6. Legal basis

Where the law requires a legal basis, we rely on our legitimate interest in running a secure website and answering messages.

If you turn on sync, we store your encrypted data and handle your devices' requests to provide the feature you asked for (to perform our agreement with you, or at your request). We keep the per-IP-address counters on the basis of our legitimate interest in keeping the sync server secure and free from abuse.

If you link Claude, we pass on its requests and Mono's answers and keep the details described in section 3 to provide the feature you asked for (to perform our agreement with you, or at your request), and keep the per-IP-address counters on the basis of our legitimate interest in protecting the connector from abuse. We check for updates on the basis of our legitimate interest in keeping Mono secure and working; you can turn the check off.

Without sync or the connector, your content in Mono never reaches us. With sync, it reaches the sync server only in a form we cannot read. With the connector, it passes through our server without being stored.

## 7. Sharing

We do not sell, rent or share personal data. Information reaches others only through our hosting provider (server logs), Cloudflare, Inc. (https://www.cloudflare.com/privacypolicy/) if you turn on sync (encrypted data and request details) or link Claude (the requests and answers passing through and the details in section 3), our email provider (your messages) and authorities where the law requires it. What an AI assistant receives from Mono goes to its provider, such as Anthropic, because you connected the assistant and asked it; we do not send your data to them ourselves.

## 8. Children

Mono is for a general audience. It does not ask anyone's age or collect personal data from anyone, including children, beyond the technical details described in sections 3 and 4. If a child has emailed us and a parent or guardian asks us to delete the message, we will.

## 9. Security

On your device, your data is as safe as the device itself. Mono does not encrypt the data it keeps on the device, so protect your device with a screen lock and disk encryption and keep your browser up to date. Sync is different: Mono adds its own end-to-end encryption (AES-256-GCM) before anything leaves the device, so the sync server only ever holds data it cannot read. Keep the pairing code, link and QR code private, because they unlock your synced calendar. The same goes for the code Mono shows to link Claude. The connector keeps only hashes of Mono's key and of Claude's tokens, so a copy of its storage would not let anyone reach your Mono; on your computer, Mono's key is in the file `connector.json` in Mono's folder, readable only by your user account. Anyone with access to your user account or browser profile can open Mono, and browser extensions with access to all websites can read Mono's pages. Download Mono only from https://monocalendar.app or https://github.com/pr1ludius/mono, where anyone can inspect the source code.

## 10. Your rights and choices

Depending on where you live, you may have the right to access, correct, delete, restrict or object to the use of your personal data, to receive it in a portable format and to complain to a data protection authority. Because your content stays with you, and only your devices have the key to the synced copy, you can exercise most of these rights directly:

- **See and correct:** in the app.
- **Take it with you:** Settings → Data → Export `.ics` or Backup.
- **Delete:** Settings → Data → Erase all data deletes your calendars, events and tasks on that device. Your settings, backgrounds and your own sounds stay. To remove those too, clear the website's data in your browser, or delete the `Mono` folder: `~/Library/Application Support/Mono` on a Mac, `%APPDATA%\Mono` on Windows. If sync is on, Erase all data first turns sync off on that device, so it erases only that device. Your other devices keep their calendar.
- **Stop sync:** Settings → Data → Sync between devices → Turn off on this device. Do this on every device. The synced copy on the sync server is then deleted automatically 180 days after the last device stopped syncing. We cannot find or delete a particular box on request, because we cannot tell whose box is whose.
- **Unlink Claude:** Settings → Data → AI assistants → Unlink. This deletes everything the connector keeps for your Mono. To stop all AI assistants, turn off "Allow AI assistants (MCP)" there.
- **Update checks:** turn off Settings → About → "Check for updates automatically".
- **Notifications:** turn them off in your browser or system settings.

For emails, server logs, the sync server or the connector, write to hello@monocalendar.app. We may not be able to link a log entry or a box to you, because logs do not identify people by name and boxes are not linked to any person.

## 11. International use

Without sync or AI assistants, your content stays on your device, wherever you are. If you turn on sync or link Claude, Cloudflare, Inc. (https://www.cloudflare.com/privacypolicy/) may process the data and request details described in section 3 in many countries, including the United States. An AI assistant's provider processes what it receives where it operates. Server logs and emails may be processed in countries where Cloudflare, Inc. and our email provider operate, whose data protection laws may differ from yours. Where required, we rely on the safeguards those providers offer, such as standard contractual clauses.

## 12. Changes to this policy

We may update this policy. Each version is posted, with its effective date, on the website and in the source repository, and significant changes are pointed out there or in the release notes. Sync between devices and AI assistants, the connector for Claude included (section 3), were added this way: they are explained here and in the app, and they stay off until you turn them on. The desktop apps' update check (section 4) is the one exception that is on from the start, because it keeps Mono secure: it sends nothing from your calendar, and you can turn it off. If Mono ever needs to send data anywhere else, we will explain it here and in the app first, and it will be opt-in.

## 13. Contact

Pr1ludius\
Email: hello@monocalendar.app\
Website: https://monocalendar.app
