# Mono website

A one-page site for Mono plus its legal pages, made of plain static files. There's no build step and no framework, and nothing is loaded from other servers: no web fonts, CDNs, analytics or embeds. It works on Cloudflare Pages, GitHub Pages or any other static host.

```
site/
├── index.html          the one-pager (English only)
├── style.css           the home page's styles: liquid glass over daylight, light and dark theme
├── main.js             the home page's script: the opening, theme, drawn previews, quick-add demo, card carousel, questions, backdrop video, download buttons
├── legal.css, legal.js the legal pages' own styles and script (the site's look before the redesign)
├── app-sw-retired.js   served as /app/sw.js: retires the old web app's service worker (it moved to web/)
├── app-moved.js        the old /app/ page: on to web/ in a tab, runs in place in an app installed from /app/
├── terms.html          generated from legal/terms.{en,ru}.md
├── privacy.html        generated from legal/privacy.{en,ru}.md
├── aup.html            generated from legal/aup.{en,ru}.md
├── license.html        generated from NOTICE.md (licence summary, name and icon terms)
├── LICENSE.txt         copy of ../LICENSE (GPL-3.0 text)
├── assets/             app icon (192, 512, 1024, apple-touch; icon-dark-* hold the same picture); favicon.svg + favicon-192.png
├── assets/clips/       real pictures of the app for "Make it yours" and the carousel, and the backdrop video (see below)
├── web/                placeholder page; the Website workflow puts the real web app here
├── tools/build_legal.py     renders the legal Markdown into the pages above
├── tools/stamp.py           stamps index.html's links to style.css and main.js (run after changing either; see "Publish")
├── tools/legal-shell.html   the previous home page: the legal pages take their sprite, backdrop and footer from it
└── .nojekyll           tells GitHub Pages to serve the files as they are
```

## Preview locally

```bash
python3 -m http.server 8090 --directory site
# open http://localhost:8090
# After an edit, reload with the cache off (Cmd+Shift+R): this server sends no cache headers,
# and a browser may go on showing an older style.css or main.js for minutes, even hours.
```

Opening `index.html` straight from disk works too.

## Language and theme

The website is **English only**. The legal pages still hold their Russian text, shown only when a link asks for it (`?lang=ru` or a `#ru-…` anchor, as the app's Russian interface may link); there is no language switch.

Theme: the visitor's saved choice, otherwise the system setting; it follows the system until the visitor picks one. The toggle switches theme with a circular reveal where the browser supports it, and the app icon and the screen recording change with it. The only thing stored is that choice, in `localStorage` under `mono-site.theme`, and it never leaves the browser.

## The home page

- **No inline styles or scripts.** The page's Content-Security-Policy allows styles and scripts only from the site's own files, so everything visual is a class in `style.css`; `main.js` only sets classes, a few CSS variables and the positions of the demo events.
- **What is drawn and what is real.** The Mac window and phone in the first screen and the "Try it" calendar are HTML and CSS. Everything else that shows Mono is the real app, captured from the web build with a demo calendar in a separate headless Chrome (its own throw-away profile; `.wip/site-redesign/rec.mjs` shows how):
  - **"Make it yours"** is Mono's window put together in layers, the way the app draws it: `backdrop.mp4` (blurred 7 px in light and 10 px in dark and dimmed to 70 % by `style.css`, in units of the frame's width), glass boxes where the sidebar and the toolbar are, and on top the app's interface as a still with transparency, `mono-ui-{light,dark}{,-phone}.webp` (2560×1600 and 1176×2400, twice the size they are shown at). A theme change cross-fades the two stills over the running video. It replaced a screen recording of the whole window, whose text went soft. **Check that you have the rights to the backdrop video before publishing**, and put another file in its place if not.
  - **The carousel** ("See it move"): the assistant, quick add, theme and sync cards are small drawn scenes; the focus card (`focus-now.jpg`, on phones `focus-now-phone.jpg`), the sidebar card (`blocks-a.webp`, `blocks-b.webp`: sidebar blocks, in two columns that drift) and the sounds card (`sounds-settings.webp`: Settings → Reminders & sounds) are crops of real screenshots.
- **The opening.** A visitor who arrives at the top of the page from outside sees two short acts on an empty window (`style.css`, "The opening"; `main.js`, `initIntro`). First Mono's mark is put together out of small digits on a canvas (`digitsIntro`), with a few more circling around it, never behind it. Then the mark lets go: its digits fly to where the parts of the first screen will be and become their dashed outlines, and the first screen is built by "agents" (below). About six seconds until the page can be used. While it runs the page cannot be scrolled (the pointers aim at where things are on the screen). A click, a tap or a key skips the rest, without hurry: the digits fade, the pointers and outlines withdraw, and what is still to come simply comes up, slowly and evenly, one part a moment after another (`.b-calm`: a plain fade of 1.3 s with no quick start and hardly any movement), in about two seconds. Once the page can be scrolled, the opening's layer lies on the page over the first screen (`.intro.free`), so the pointers still leaving stay where they are on the page and do not follow the window. On a phone (`@media (pointer: coarse)`) nothing of the opening is fixed to the window at any time: the layer lies on the page from the start, as tall as the window (`--ih`), and so does "Tap to skip". Safari on an iPhone paints its own bars, over the clock and under the address, in the colour of whatever is fixed along those edges, in place of the page, and keeps that colour for a second and a half after the fixed thing has gone; with a fixed layer the first screen was built between two plain bands (near black in the dark theme). The strip over the clock is `<html>`'s colour: the veil's while the mark is put together, the page's top colour once the veil clears. It does not play with "reduce motion", after a click inside the site, or over a link to a section; `?intro=1` plays it regardless, `?intro=0` never. If the script fails, everything held back shows by itself after nine seconds.
- **Agents above and at the very end; a quiet page between (the owner's choice, one switch).** `AGENTS_BELOW` in `main.js` is `false`: the opening builds the first screen with agents and the footer is always drawn by them (a fifth faster than the other sections would be: `quick` in `initBuilds`), but the sections between are not. "Try it" and "Make it yours" arrive part by part, each when it comes into view itself, in reading order, a breath apart and a third slower than the agents would do it (`gentle` in `initBuilds`). The computer's window in "Make it yours" comes into focus out of a blur (`.b-k-focus`), the phone's frame is lifted into place; the later sections arrive softly as a whole. The other version, agents building every section, is kept whole behind the switch: set `AGENTS_BELOW` to `true`, or look at it with `?agents=1` in the address (`?agents=0` for the quiet one).
- **Built by agents.** The first screen (the opening's second act) and every later section, the first time it comes into view, are put together in front of the visitor (`style.css`, "Built in front of the visitor"; `main.js`, `Build` and `PLANS`). An agent is a pointer with a name and a colour: layout, type, copy, ui, motion. A part waits unseen behind a dashed outline in its agent's colour; the pointer glides to it along a soft arc and the part arrives the way such a thing is made: a heading is written word by word, text is wiped in, a control is clicked into being, a picture is lifted into place. `PLANS` names the parts of each section and says who builds what, in which order; to change a section's build, change its plan. An agent comes in from the nearer side, level with its first job, and leaves that way. In "See it move" the card in front is set down and the others fan out from behind it (`.b-fold`). Sections are not locked while they build, and a section the visitor has already scrolled past finishes quickly. A visitor in a hurry is not made to watch: a section that comes by while the page is scrolled fast (over 1500 px a second), or that a link in the page only passes on its way elsewhere, simply appears softly with no pointers; the section the link leads to is built when it arrives. At the very end of the page, whatever is in view and still waiting starts at once (`atEnd`): on a tall window (a 4K screen, a screen stood on its side) the footer never gets as far up the window as the observers ask. Nothing is held back for "reduce motion", without the script, or in print.
- **"Try it".** Events at the same time share the column side by side, up to four; the examples offered always have room on the board, and an example that was used gives way to another. A new event glides from the field or the example to its hour.
- **Questions.** One answer is open at a time; `main.js` animates the height and moves the page in step with it, frame by frame, so the question's first line stays on screen (`overflow-anchor: none` on `<body>` keeps the browser from moving the page a second time). The question boxes have no live backdrop blur, unlike the other glass panels: they all move when one opens, and a blur behind each would have to be worked out again on every frame.
- **Flicked fast on a phone.** Safari on an iPhone is a moment late drawing the part of the page that comes up from below, and until it is drawn a flat block stands there in `<html>`'s colour. That colour is the page's edge colour (`--top`, for the strip over the clock and the pull past the end), a bright blue on near black in the dark theme: the blocks were plain to see. So on phones (`@media (pointer: coarse)`), away from the page's two ends, `<html>` takes the page's base colour instead (`.mid`, set by `initMid` in `main.js`; the edge colour is back 400 px before either end). On a computer nothing changes.
- **The carousel under a finger.** In "See it move" a tap on a card brings it forward and a swipe along the row turns it one card (to the left: the next one), round and round; a finger moved up or down over the cards scrolls the page as everywhere (`touch-action: pan-y` on `.cover`). Both act on the touch itself (`initReel`: `pointerdown` / `pointermove` / `pointerup`), not on the click a browser makes of a tap: Safari on an iPhone may take a first tap for a mere pointing-at when something in the page changed at that moment, and the cards play little scenes, so the card lit up and stayed where it was. A tap that lands on the card in front while it is still on its way there (a second quick tap on the same spot) turns the row one more card that way (`pick`, `side`). The mouse, the keyboard, the arrows and the dots work as before.
- **Phones.** Below 700 px the first button opens the web app, the Web card comes first in Download and says a phone runs Mono in the browser, the Mac preview is left out, the phone's frame replaces the computer's in "Make it yours", and the carousel shows one card with its neighbours peeking in. Everything to tap is at least 44 px tall, on a wide touch screen too (a phone on its side, a tablet: `@media (pointer: coarse)`). The cards' pictures are fetched as the visitor comes near the carousel (`initReelPictures`), not when a card first shows. Checked from 320 to 440 px wide, on its side, on tablets, and in Safari on an iPhone (the simulator).
- **Past the page's edges.** `<html>` is the colour of the page's first and last row (`--top`), so the gap a phone shows when the page is pulled past its top or its end matches the page, in both themes. On a computer the page is not pulled past its ends at all (`overscroll-behavior-y: none` under `hover: hover` and `pointer: fine`).
- **Wide and tall windows.** Checked up to 5120 px wide and on windows taller than the page.
- **One class, one meaning.** A class with a rule of its own must not double as an extra class on another kind of element: the phone screen in "Make it yours" was once `.vstage.phone`, and the first screen's `.phone` rules (its place, its height, its padding) moved and stretched it on every phone. It is `.vstage.tall` now.
- **Less motion.** With "reduce motion" on, there is no opening, the animations stand still, the field stops typing examples and the backdrop video is not fetched: its blurred first frame stays.

## Placeholders to replace

| Placeholder | Where | What to put there |
| --- | --- | --- |
| `[RELEASES URL]` | index.html (Download section, footer) | The releases page, e.g. `https://github.com/you/mono/releases/latest` |
| `[REPO URL]` | index.html (Download buttons, Trust, FAQ build steps, footer) | Public repository URL. **Same value as `[SOURCE CODE URL]`** and as `REPO` in `src/links.rs`. The Download buttons become `[REPO URL]/releases/latest/download/Mono-macOS.dmg` (and `Mono-macOS.zip`, `Mono-Windows-Setup.exe`, `Mono-Windows.zip`): the file names the release workflow gives them, see `docs/RELEASING.md` |
| `[WEBSITE URL]` | index.html (`og:url`, `og:image`), legal pages | Site address without a trailing slash, e.g. `https://mono.example`. **Same value as `SITE` in `src/links.rs`** |
| `[AUTHOR NAME]` | footer of every page, legal pages | Your name |
| `[CONTACT EMAIL]` | footer "Contact" link, legal pages | Contact address |
| `[SOURCE CODE URL]` | legal pages (from `legal/*.md`) | Same as `[REPO URL]` |
| `[HOSTING PROVIDER]` | legal pages | e.g. GitHub Pages (GitHub, Inc.) |
| `[SYNC RELAY PROVIDER]` | legal pages (Privacy, Terms) | The company that hosts the sync relay, e.g. Cloudflare, Inc. if you deploy `relay/` as described in `relay/README.md` |
| `[COUNTRY/JURISDICTION]` | Terms §15 | Russian version needs the genitive, see `legal/README.md` |
| `[LIABILITY CAP]` | Terms §13 | e.g. EUR 50 / «50 евро» |

The legal pages are **generated**, so fill the placeholders in the Markdown and regenerate them. The generator then turns the URLs and the email address into links.

```bash
# 1. The legal texts and NOTICE.md (see legal/README.md for each value)
sed -i '' 's|\[WEBSITE URL\]|https://mono.example|g' legal/*.md NOTICE.md site/index.html
sed -i '' 's|\[SOURCE CODE URL\]|https://github.com/you/mono|g' legal/*.md NOTICE.md
# …and the same for the other placeholders…

# 2. The home page's own placeholders
sed -i '' -e 's|\[REPO URL\]|https://github.com/you/mono|g' \
          -e 's|\[RELEASES URL\]|https://github.com/you/mono/releases/latest|g' \
          -e 's|\[AUTHOR NAME\]|Your Name|g' \
          -e 's|\[CONTACT EMAIL\]|hello@mono.example|g' site/index.html

# 3. Rebuild the legal pages. They copy their footer from index.html, so run this last.
python3 site/tools/build_legal.py

# 4. Check that nothing is left
grep -rnoE "\[(AUTHOR NAME|CONTACT EMAIL|WEBSITE URL|REPO URL|RELEASES URL|SOURCE CODE URL|HOSTING PROVIDER|SYNC RELAY PROVIDER|COUNTRY/JURISDICTION|LIABILITY CAP)\]" site legal NOTICE.md
```

While any placeholder is left, the browser console shows a warning, and the Website workflow refuses to publish (it lists what is left). Also set `SITE`, `REPO` and `SYNC_RELAY` in `src/links.rs`, because the app uses them for share links, for links to these pages and for sync; the workflow checks those too. (`UPDATES` and `UPDATE_KEYS` there are for the desktop apps' updates; the workflow doesn't wait for them, and updates stay off until they're set: `docs/RELEASING.md`, "How to ship an update".)

> The legal texts are templates written by an AI. Have a lawyer review them before you publish (see `legal/README.md`).

## The web app at `web/`

The "Open in browser" buttons link to `web/`, and share and sync-pairing links made by the desktop app point to `SITE/web/#…`. If someone opens such a link on the home page (`SITE/#share=…` or `SITE/#sync=…`), `main.js` forwards it to `web/`, and the data stays in the `#` part of the link the whole time.

Until Round 41 the app lived at `app/`. The Website workflow writes a `_redirects` file that sends `/app` and everything under it to `/web/` (301; browsers keep the `#` part, so old share and pairing links still work), and serves a small service worker at `/app/sw.js` (`site/app-sw-retired.js`) that replaces the old one there: it drops the old app's cached files and unregisters itself, so nothing stale is served from `/app/`. The page `/app/` itself is not a redirect but `app-moved/`, the web app's page with `<base href="/web/">` and `site/app-moved.js`: a browser tab goes straight on to `/web/` (the `#` part kept), while Mono added to the Home Screen back when it lived at `/app/` keeps running there in its own window (that installed app counts only `/app/` as its own, so a redirect would open `/web/` in a browser view with Safari's bars around it). The calendar itself is kept: the browser stores it per site (origin), not per folder.

Everything the web build makes uses relative paths, and the service worker only covers the folder it is in, so the app works from `web/` — also when the whole site lives in a sub-folder, like a GitHub project page (`https://you.github.io/mono/web/`).

`site/web/index.html` in the repository is only a small "on its way" page. The Website workflow replaces it with the real build on every publish (see below), so the build files never go into git. To put the app there by hand, for another host:

```bash
./build.sh release            # builds the web app into dist/
rm -rf site/web && mkdir site/web
cp -R dist/. site/web/        # index.html, mono.js, mono_bg.wasm, snippets/, icons/, sw.js, manifest…
rm -f site/web/*.br site/web/*.gz   # optional: the pre-compressed copies are for serve.py
```

(Then `git checkout site/web` to get the placeholder back.)

## Publish

Before committing a change to `style.css` or `main.js`, run `python3 site/tools/stamp.py`. The host lets a browser keep those two files for four hours but asks for the page itself afresh every time; the stamp in the page's links (`style.css?v=…`) changes with the file, so nobody gets the new page with the old styles or script. `python3 site/tools/stamp.py --check` says whether the stamps are up to date.

### GitHub Pages (recommended, free)

`.github/workflows/pages.yml` ("Website") does everything on every push to `main`: it builds the web app (`./build.sh release`), puts `site/` at the root and the app under `web/` (without this README and `tools/`), and publishes the result on GitHub Pages. You can also start it by hand: Actions → Website → *Run workflow*.

One-time setup: in the repository, Settings → Pages → *Build and deployment* → Source: **GitHub Actions**. The site is then at `https://<your name>.github.io/<repository>/` (shown on that settings page and in the workflow run). The repository has to be public for free Pages.

For a custom domain, enter it under Settings → Pages → *Custom domain* and set up DNS as GitHub describes. Keep "Enforce HTTPS" on. Then use that address for `SITE` in `src/links.rs` and for `[WEBSITE URL]`.

### Any other static host

Upload the contents of `site/`, with `web/` filled in, to the web root. That works on Netlify, Cloudflare Pages, a plain nginx or Apache server, or an S3 bucket. No server configuration is needed, but **turn off any visitor analytics the host offers**. The Privacy Policy and this site say there are none. Also check whether the host sets cookies (see `legal/README.md`).

## Keep the site honest

- **No third parties.** Each page has a Content-Security-Policy `<meta>` that blocks connections (`connect-src 'none'`) and allows scripts, styles, images and video only from the site itself. If you ever add something external, the home page's claims (0 trackers, 0 ads, 0 accounts), the Privacy Policy and the CSP all have to change.
- **The page says only what the app does.** Every clip in "See it move" and every line of the home page was checked against the code: quick add in seven languages, six palettes, the focus timer and eight ambient sounds, assistants over MCP on the desktop apps, end-to-end encrypted sync, the living effects. When a feature changes, change its text here.
- **Sync needs the relay.** The site describes sync as working. Deploy `relay/` (see `relay/README.md`) and set `SYNC_RELAY` in `src/links.rs` before you publish, or the app will say sync isn't available yet. The Website workflow won't publish while `SYNC_RELAY` (or any other address) is still a placeholder; `docs/RELEASING.md` gives the order.
- **Downloads.** The Download section links straight to the latest GitHub release's files, so they work once the first `v*` tag has been released. `main.js` marks the visitor's system (macOS or Windows, from the browser's own description of the device; nothing is sent anywhere) and points the first screen's button at that file; other visitors get the Download section. Each card links to its first-launch answer in the questions below it.
- **macOS and Windows FAQ.** They explain how to open an app that isn't notarized (macOS) or code-signed (Windows SmartScreen). If Mono gets signed later, shorten those answers and the notes in the Download section. Until then, ad-hoc signing the bundle in `build-desktop.sh` (`codesign --force --deep -s - dist-desktop/Mono.app`) usually turns the "damaged" message into the ordinary "unidentified developer" prompt.
- **Build steps in the FAQ** pin `wasm-bindgen-cli 0.2.130`, the version in `Cargo.lock` today. Update the FAQ when that version changes.
- **Icon files.** `site/assets/` holds copies of the app icon. NOTICE.md reserves the icon artwork and lists them (`site/assets/favicon.svg`, `site/assets/*.png`); keep that list in step if you add icon files here.
- **LICENSE.txt** is a copy of `../LICENSE`. Re-copy it if that file ever changes: `cp LICENSE site/LICENSE.txt`.
- **Accessibility.** The moving previews stand still for visitors who prefer reduced motion, and the carousel and the quick-add demo work from the keyboard. Keep both if you change them.
