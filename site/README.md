# Mono website

A one-page site for Mono plus its legal pages, made of plain static files. There's no build step and no framework, and nothing is loaded from other servers: no CDNs, analytics or embeds. The two typefaces, Lora and Inter, are served from `assets/fonts` with their licences (SIL OFL). It works on Cloudflare Pages, GitHub Pages or any other static host.

```
site/
├── index.html          the one-pager (English only)
├── style.css           the home page's styles ("Claude Duet": near black, Lora, one hand-drawn line)
├── main.js             the home page's script: the opening, the line, the films and their tabs, questions, download cards
├── legal.css, legal.js the legal pages' own styles and script (the site's look before the redesign)
├── app-sw-retired.js   served as /app/sw.js: retires the old web app's service worker (it moved to web/)
├── app-moved.js        the old /app/ page: on to web/ in a tab, runs in place in an app installed from /app/
├── terms.html          generated from legal/terms.{en,ru}.md
├── privacy.html        generated from legal/privacy.{en,ru}.md
├── aup.html            generated from legal/aup.{en,ru}.md
├── license.html        generated from NOTICE.md (licence summary, name and icon terms)
├── LICENSE.txt         copy of ../LICENSE (GPL-3.0 text)
├── assets/             app icon (192, 512, 1024, apple-touch; icon-dark-* hold the same picture); favicon.svg + favicon-192.png
├── assets/duet/        the home page's films of the real app (.mp4) and their first frames (.jpg)
├── assets/fonts/       Lora and Inter (Latin, woff2) and their OFL licences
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

Opening `index.html` straight from disk works too. Safari plays the films only from a server that answers byte ranges, as every real host does (`http.server` does not); Chrome plays them from either.

## Language and theme

The website is **English only**. The legal pages still hold their Russian text, shown only when a link asks for it (`?lang=ru` or a `#ru-…` anchor, as the app's Russian interface may link); there is no language switch.

The home page is always dark and stores nothing in the browser. The legal pages keep the light and dark theme they had (`legal.js`); the only thing stored there is that choice, in `localStorage` under `mono-site.theme`, and it never leaves the browser.

## The home page

"Claude Duet": near black, Lora headings, and one uneven hand-drawn line that draws Mono's mark in the opening and then runs down the whole page, through every section, to wind round the mark again at the end ("All yours."). Only Mono's own colours: black, paper, the blue and the indigo-violet of the icon. Few words: a heading, at most one short line, the picture.

- **Made on the design canvas.** The page was designed and reviewed as a Claude Design canvas and turned into these three files. `main.js` is the page's own code (the class `Duet`) plus a short boot at the end that hands it its elements (`data-ref`), its tabs (`data-pick`) and its two buttons (`data-act`).
- **No inline styles or scripts.** The page's Content-Security-Policy allows styles and scripts only from the site's own files. What the markup would carry in `style=""` is a rule `#id{...}` at the end of `style.css` (elements without an id of their own have `z1`, `z2`...): an id beats every class rule, as an inline style does, and still gives way to `!important`, as an inline style does.
- **Everything that shows Mono is the real app**, filmed from the web build with a demo calendar in a separate headless Chrome. Each film loops (`assets/duet/*.mp4`, first frame as `.jpg`), plays only while it is on screen, and comes out of a soft blur as it reaches the middle of the window. A computer sees only the computer's films, a phone only the phone's (`.dk`, `.mm`).
- **The first screen is words only**: the heading, one line, Download and Open in browser (on a phone, the browser first). The first film is "Put anything behind your calendar.": Mono over a moving backdrop (`cur.mp4`, `cur-ph.mp4`). Make sure the rights to that backdrop are in order; to change it, replace those two films and their `.jpg`.
- **Tabs that change a film** ("Then bring it to life.": Black magic, Snow, Water; "See a day or a whole year.": Week, Day, Month, Year). Every tab has a film of its own; the new one opens in a circle from the tab that was pressed. A new film lies over its first frame on a dark ground and fades in only once it really plays, so nothing white ever shows between two films (Safari shows an empty video until its first frame). The views take turns every few seconds until the visitor presses a tab, and then stay.
- **The line** (`thread()` in `main.js`) is routed through the page's `<i data-th>` markers: `.dk` ones on a computer, `.mt` ones on a phone. The shape of each bend follows its marker's number, so a new marker reshapes every bend after it; a marker with `data-sk` does not count, and the bends after it keep their shapes. Whenever a section changes, check that the line crosses no words at phone and computer widths.
- **The opening** plays when a visitor arrives at the top of the page: the line draws the mark, then the first screen comes up. Skip it with the button; a click on "Mono" in the corner plays it again. It does not play with "reduce motion", which also stops every film on its first frame.
- **Download.** The visitor's system (macOS or Windows, from the browser's own description of the device; nothing is sent anywhere) gets its card marked as recommended, with a pen ring. Phones get the web app.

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
- **The page says only what the app does.** Every film and every line of the home page shows the app as it is: a photo, GIF or video behind the calendar with blur and sound, the living effects, the morning summary, quick add, Now mode with the focus timer and sounds, finding free time, the views, end-to-end encrypted sync, assistants over MCP. When a feature changes, change its text or its film here.
- **Sync needs the relay.** The site describes sync as working. Deploy `relay/` (see `relay/README.md`) and set `SYNC_RELAY` in `src/links.rs` before you publish, or the app will say sync isn't available yet. The Website workflow won't publish while `SYNC_RELAY` (or any other address) is still a placeholder; `docs/RELEASING.md` gives the order.
- **Downloads.** The Download section links straight to the latest GitHub release's files, so they work once the first `v*` tag has been released. `main.js` marks the visitor's system's card (macOS or Windows, from the browser's own description of the device; nothing is sent anywhere).
- **The first-launch answer** ("Why does my computer warn me?") says what to click on a Mac and on Windows, because Mono isn't notarized (macOS) or code-signed (Windows SmartScreen). If Mono gets signed later, shorten it. Until then, ad-hoc signing the bundle in `build-desktop.sh` (`codesign --force --deep -s - dist-desktop/Mono.app`) usually turns the "damaged" message into the ordinary "unidentified developer" prompt.
- **Icon files.** `site/assets/` holds copies of the app icon. NOTICE.md reserves the icon artwork and lists them (`site/assets/favicon.svg`, `site/assets/*.png`); keep that list in step if you add icon files here.
- **LICENSE.txt** is a copy of `../LICENSE`. Re-copy it if that file ever changes: `cp LICENSE site/LICENSE.txt`.
- **Accessibility.** The films stand still for visitors who prefer reduced motion, every film has a description that follows its tab, and the tabs are buttons that say which one is pressed. Keep all three if you change them.
