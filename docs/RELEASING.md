# Releasing Mono

The desktop apps are built by GitHub Actions (`.github/workflows/release.yml`) and published as a
GitHub Release. The website's Download buttons point at the latest release's files, so a new
release is live on the site as soon as the workflow finishes.

## How to publish (step by step)

Mono has three public parts, and each can be published for free:

| What | Where | Cost |
| --- | --- | --- |
| The website and the web app | GitHub Pages | free |
| The Mac and Windows downloads | GitHub Releases | free |
| The sync relay | Cloudflare Workers | free plan |

**Why the relay isn't on GitHub.** GitHub Pages only hands out files; it can't run a program
that keeps data. Sync needs a small program that stores each group of paired devices'
*encrypted* calendar (it can't read it) and passes it between them. That program runs on
Cloudflare's free plan. Until it is set up and its address is in the app (step 3), sync can't
start: the app says sync isn't available yet. Everything else in Mono works without it.

**Do the steps in this order.** The website describes sync as working and its Download buttons
point at the releases, so it should go online only once the relay and every address are in
place. The *Website* workflow checks this: while `src/links.rs` or a page of the site still has a
placeholder, it stops with a red ✕, names what is missing and publishes nothing.

### 1. The repository and GitHub Pages

1. Create a repository on <https://github.com>, for example `mono`. Make it **public**: Pages is
   free for public repositories. Don't push anything yet.
2. In the repository, open **Settings → Pages**. Under *Build and deployment*, set
   **Source** to **GitHub Actions**. (If GitHub only offers this once something has been pushed,
   set it right after step 4 and run the workflow again: **Actions → Website → Run workflow**.)

The addresses are known from now on: the website will be `https://<your GitHub name>.github.io/<repository>`
(for example `https://you.github.io/mono`) and the repository is
`https://github.com/<your GitHub name>/<repository>`.

### 2. The sync relay → Cloudflare Workers (free plan)

Follow [relay/README.md](../relay/README.md): about 15 minutes, no credit card. At the end you
get the relay's address, for example `https://mono-sync.yourname.workers.dev`.

### 3. Fill in the addresses

1. In `src/links.rs`:
   - `SITE`: the website address from step 1, **without** a slash at the end, for example
     `https://you.github.io/mono` (or your own domain);
   - `REPO`: the repository, for example `https://github.com/you/mono`;
   - `SYNC_RELAY`: the relay address from step 2.
2. In the website: replace `[REPO URL]` (the same repository address), `[RELEASES URL]`,
   `[WEBSITE URL]` (the same as `SITE`) and the other placeholders, the legal ones included
   (`[SYNC RELAY PROVIDER]` is Cloudflare, Inc. for the relay from step 2).
   [site/README.md](../site/README.md#placeholders-to-replace) lists every one, with ready-made
   commands; they end with rebuilding the legal pages and checking that nothing is left.

### 4. The website and the web app → GitHub Pages

1. Commit everything, including `Cargo.lock` and the files in `assets/icon/`, and push this
   project to the repository's `main` branch.
2. The *Website* workflow (`.github/workflows/pages.yml`) builds the web app and publishes the
   site in a few minutes (the first run takes longer). The address is shown on the Pages
   settings page and in the workflow run, for example `https://you.github.io/mono/`. The web app
   is at `…/web/` (until Round 41 it was `…/app/`, which now redirects there).

From then on, every push to `main` updates the website and the web app.

### 5. The downloads → GitHub Releases

Do this right after step 4: until the first release is out, the website's Download buttons lead
nowhere.

1. Set the version in `Cargo.toml` (for example `version = "0.1.0"`), commit and push.
2. Tag that commit and push the tag: `git tag v0.1.0 && git push --tags`.
3. The *Release* workflow builds the Mac and Windows apps (15–20 minutes) and attaches them to a
   new release. The website's Download buttons always point at the newest one.

More in [Cut a release](#cut-a-release) below.

### Changing an address later

Change it in `src/links.rs` (and on the website, if it appears there), commit and push: the
website and the web app update by themselves. The Mac and Windows apps carry the addresses
inside, so they need a new version: **raise the version in `Cargo.toml` first** (for example
from `0.1.0` to `0.1.1`), commit and push, then tag that version:
`git tag v0.1.1 && git push --tags`. A tag that already exists can't be used again, and a tag
that doesn't match the version in `Cargo.toml` stops the workflow.

## Cut a release

1. Set the new version in `Cargo.toml` (`version = "0.2.0"`) and commit it. `Cargo.lock` must be
   committed and up to date (the Windows build runs with `--locked`).
2. Tag that commit and push the tag:

   ```bash
   git tag v0.2.0 && git push --tags
   ```

   The tag must be `v` + the version in `Cargo.toml`, or the workflow stops at once. A version with
   a suffix (`0.3.0-beta.1`) is published as a pre-release, which the website's links skip. It
   never goes to the update folder either (only stable versions are uploaded, see below), and a
   stable Mono ignores a pre-release even if one ends up there by mistake: testers download a
   beta by hand.
3. Wait for the **Release** workflow (about 15–20 minutes). If its run fails for a reason outside
   the code — GitHub had no macOS runner free ("The job was not acquired by Runner"), a runner lost
   its connection — don't make a new version: re-run the failed jobs on the run's page, or push
   the tagged commit (or a later one with the same app) to `release/v<version>`
   (`git push origin HEAD:release/v0.2.0`). That run builds again and publishes the release of
   the tag that already exists; push again to try again. It creates the release "Mono 0.2.0" with
   notes generated from the commits; edit them on GitHub if you like. Running the workflow again
   for the same tag replaces the files.

To try the builds without publishing anything: Actions → Release → *Run workflow*, or push the
commit to a branch whose name starts with `try/` (`git push origin HEAD:try/0.2.0`). The files are
then attached to that run as artifacts. Such a run also tries the Windows window with the real
mouse (job *Try the window*: drag, double-click, — ▢ ✕, the top edge;
`packaging/windows/check/window-check.ps1`): its notes are in the run's summary, its pictures in
the *window-check* artifact. It never fails the run.

## How to ship an update

The desktop apps update themselves (Settings → About → Updates; `src/update.rs`): about a minute
after start and then once a day they read a small signed list of files, download in the
background only the files that changed (a typical update is the new program, about 5 MB
compressed; the 14 MB of focus-sound recordings come again only if they change), and install on
"Restart to update". The data stays where it is; before a new version first runs, Mono copies the
calendar to `backups/before-<version>-<date>/` in its data folder (the three newest are kept).
The web app updates through its service worker, nothing to do there.

**Once: set it up.**

1. Make the signing key, on your own computer:
   `cargo run --release --manifest-path tools/mono-update/Cargo.toml -- keygen`.
   It writes `mono-update.key` (the secret: never commit it — `.gitignore` ignores `*.key` —
   and keep a copy in your password manager) and prints a line for `src/links.rs`:
   `pub const UPDATE_KEYS: &[&str] = &["…"];`. Put it there.
2. Add the whole contents of `mono-update.key` as the repository secret **`MONO_UPDATE_KEY`**
   (Settings → Secrets and variables → Actions).
3. Make a Cloudflare R2 bucket (free plan is plenty) and give it a public address: a custom
   domain, or the bucket's `r2.dev` address, or a Worker in front. Use an unlisted folder, e.g.
   `https://<your bucket address>/mono-7f3k2/`. Put that address (no trailing slash) into
   `UPDATES` in `src/links.rs`. It must be https.
4. Release a version with both lines filled in. Copies older than that can't update themselves
   (they don't know the key or the address): their users download that one version by hand.

**Each update.**

1. Bump the version in `Cargo.toml` and commit (`Cargo.lock` too).
2. Optional: release notes as `release-notes/<version>.json`, e.g.
   `{"en": "Faster week view.", "ru": "Неделя открывается быстрее.", "uk": "…"}` — Mono shows the
   user's language, else English. Lines starting with `- ` become bullet points. The same file is
   built into the apps (web too): the new version's first start shows them once in a "What's
   new" card, and Settings → About → "What's new" again (`release-notes/README.md`).
3. Tag and push: `git tag v0.2.0 && git push --tags`.
4. The **Release** workflow builds both apps as before. Two small Linux jobs follow (nothing
   extra runs on the costly macOS runner): **Update tool** builds `mono-update`, and **Update
   files** — the only job that sees the key, with no compiler in it — unzips the very
   `Mono-macOS.zip` and `Mono-Windows.zip` the builds made, runs `mono-update publish` (which
   refuses a `Mono.app` whose Info.plist has another version), checks that the key's public half
   is in `UPDATE_KEYS`, verifies the result, and attaches **`Mono-update-<version>.tar.gz`** to the
   release. Without the `MONO_UPDATE_KEY` secret it only says so. On the first real release, look
   at that job's log: a warning from `unzip` about the Windows zip is fine as long as the step
   is green (it checks what came out).
5. Put the folder on R2 — **stable versions only**, never a `-beta`: every friend's Mono reads
   it — until the upload job in the workflow is configured (see below):

   ```bash
   mkdir upd && tar -xzf Mono-update-0.2.0.tar.gz -C upd
   cd upd
   # The files first (named by their content: they never change), the manifest last.
   for f in files/*.gz; do
     npx wrangler r2 object put "<bucket>/mono-7f3k2/$f" --file "$f" --remote \
       --content-type application/gzip --cache-control "public, max-age=31536000, immutable"
   done
   npx wrangler r2 object put "<bucket>/mono-7f3k2/stable/latest.json.sig" --file stable/latest.json.sig --remote --content-type text/plain --cache-control "public, max-age=60"
   npx wrangler r2 object put "<bucket>/mono-7f3k2/stable/latest.json" --file stable/latest.json --remote --content-type application/json --cache-control "public, max-age=60"
   ```

   (Or drag the folders into the bucket in the Cloudflare dashboard: `files/` first, `stable/`
   last.) Files of earlier releases can stay; unchanged files keep their names, so only new ones
   are added. Then check what the server really hands out, from any computer:
   `mono-update verify --pubkey "<public key>" --url "<UPDATES>"` downloads the manifest, its
   signature and every file (about 40 MB) with curl and checks them as the app would.
   (`mono-update verify --pubkey … <folder>` checks a folder on disk instead.) For a minute or
   so after an upload a cache may still hand out the old signature with the new manifest; the
   app then asks once more past the caches, and otherwise tries again an hour later.

**Uploading to Cloudflare from the workflow** (the job *Upload the update* in `release.yml`,
marked "to be configured"): create an API token with *R2 Object Read & Write* for the bucket, add
it as the secret `CLOUDFLARE_API_TOKEN`, add `CLOUDFLARE_ACCOUNT_ID` as a secret, and set the
repository variables `MONO_R2_BUCKET` (bucket name) and `MONO_R2_PREFIX` (the folder,
`mono-7f3k2`). From the next tag on, step 5 happens by itself: after the GitHub release is out
(so a failed upload never holds the release back, and no app installs a version whose downloads
aren't there yet), and only for stable versions. If the upload fails, run that job again from
the workflow run, or upload by hand.

**What's on the server.**

```text
<UPDATES>/stable/latest.json       the manifest: version, date, notes, every file per system
<UPDATES>/stable/latest.json.sig   its Ed25519 signature (base64)
<UPDATES>/files/<sha256>.gz        each file, gzip-compressed, named by its SHA-256
```

The app checks the signature against `UPDATE_KEYS` before reading anything else, takes only a
version newer than its own (an old manifest can't take anyone back), refuses any path that
could leave the app's folder, and checks every downloaded file's SHA-256. On a Mac the new
`Mono.app` is put together beside the old one (an APFS clone plus the changed files), compared
with the release file by file and with `codesign --verify`, and swapped in by two renames; on
Windows the changed files are swapped in one by one, each undone if a later one fails. A copy
that can't replace itself (run straight from the download, a folder it may not write to, a
`Mono.exe` taken out of its folder) says which version is out and offers the website's
Download button instead. A manifest whose files are exactly the running copy's (published under
the wrong number) counts as up to date.

**The signing key.** It is the one thing between a stolen key and code running on every
friend's computer (the apps are only signed ad hoc, and the updater trusts what the key signs),
so keep it small and apart:

- On your computer it lives in `mono-update.key` (mode 600) and in your password manager; never
  in the repository.
- In GitHub it is the secret `MONO_UPDATE_KEY`, seen only by the *Update files* job, which runs
  no compiler and only GitHub's own actions (`checkout`, `download-artifact`, `upload-artifact`).
  The tool it runs is built by the separate *Update tool* job.
- **To do once:** pin the third-party actions (`dtolnay/rust-toolchain`, `Swatinem/rust-cache`)
  and, ideally, GitHub's own to a full commit instead of a moving tag, e.g.
  `uses: dtolnay/rust-toolchain@<40-character commit> # stable`. Look the commits up with
  `gh api repos/dtolnay/rust-toolchain/commits/stable --jq .sha` (likewise for the others and
  their tags) and update them now and then. A tag can be moved by whoever controls that
  repository; a commit can't.
- Stricter still: sign on your own computer instead — download `Mono-macOS.zip` and
  `Mono-Windows.zip` from the release, run the same `unzip` / `publish` / `verify` commands as
  the *Update files* job with `--key mono-update.key`, and remove the secret from GitHub.

**Rotating the key** (a new key, routinely):

1. `mono-update keygen --out mono-update-2.key`; add its public line to `UPDATE_KEYS` *beside*
   the old one.
2. Release that version as usual (still signed with the old key): every copy that updates to it
   trusts both keys.
3. Once most people are on it, change the `MONO_UPDATE_KEY` secret to the new key and remove the
   old key from `UPDATE_KEYS` in the next release.

**If the key leaked** (or might have: a leaked GitHub secret, a lost laptop without disk
encryption):

1. Delete the `MONO_UPDATE_KEY` secret at once, so nothing more is signed with it.
2. Make a new key (`keygen --out mono-update-2.key`) and **replace** the old one in
   `UPDATE_KEYS` (don't keep it beside the new one). Release that version, signed with the new
   key (a new secret, or on your computer).
3. Copies that only know the old key can't be moved to the new one by an update: whoever holds
   the old key could sign "updates" for them. Tell your friends to download the new release by
   hand from the website, and say why.
4. If the server (R2) may have been reached as well, check what it hands out:
   `mono-update verify --pubkey "<new public key>" --url "<UPDATES>"`.

**Testing the updater** (`--features update-test`, never in a release): `MONO_UPDATE_URL` (also
`http://127.0.0.1:PORT/…`), `MONO_UPDATE_PUBKEY` and `MONO_UPDATE_AUTOTEST=1` (check, download and
restart without clicks, each step logged to `update-test.log` in the data folder). Such a build
refuses to start without `MONO_DATA_DIR`.

## What CI produces

| File | What it is |
| --- | --- |
| `Mono-macOS.dmg` | Disk image with `Mono.app` (one universal app for Apple silicon and Intel, macOS 11+) and a link to Applications, in a window of its own (see "The disk image") |
| `Mono-macOS.zip` | The same `Mono.app`, zipped with `ditto` |
| `Mono-Windows-Setup.exe` | Installer for Windows 10/11 (64-bit), per user, no admin rights: `%LOCALAPPDATA%\Programs\Mono`, Start menu shortcut, uninstaller in Settings → Apps; installs the WebView2 Runtime if it's missing |
| `Mono-Windows.zip` | Portable: `Mono\Mono.exe` + `LICENSE.txt` + `NOTICE.txt` (the name and icon terms) + `ambient\*.m4a` (the focus sounds), runs from any folder; it can update itself while those stay together in one folder |
| `SHA256SUMS.txt` | Checksums of the files above |
| `Mono-update-<version>.tar.gz` | Only with the `MONO_UPDATE_KEY` secret: the signed update folder for R2 (see "How to ship an update") |

The names never change, so `…/releases/latest/download/<name>` always gives the newest version.

How they're built:

- **macOS** (`macos-latest`): `./build-desktop.sh --universal` builds `aarch64` and `x86_64`, joins
  them with `lipo`, assembles `Mono.app` (Info.plist version from `Cargo.toml`, or from
  `MONO_VERSION`, which the workflow sets to the tag's version for the app too) and signs it ad hoc.
  The same script without `--universal` builds for your own Mac.
- **Windows** (`windows-latest`): `cargo build --profile desktop --no-default-features --features desktop`.
  `build.rs` embeds the icon (`assets/icon/MonoDark.ico`) and the version into `Mono.exe` with the
  Windows SDK's `rc.exe` (CI sets `MONO_REQUIRE_ICON=1`, so a missing icon fails the build).
  `.cargo/config.toml` links the C runtime statically (`+crt-static`): without it `Mono.exe`
  would need `VCRUNTIME140.dll`, which Windows doesn't include and Mono doesn't ship. CI checks
  the exe's imports with `dumpbin /dependents` and stops if it is back. (Don't set `RUSTFLAGS`
  for the build: it replaces the flags from `.cargo/config.toml`.) The installer is
  `packaging/windows/installer.nsi` (NSIS).

Locally on Windows, the same `cargo build` gives `target\desktop\mono.exe` (with the same static
runtime); to make the installer, install NSIS and run the `makensis` line from `release.yml`.

## The disk image

`Mono-macOS.dmg` opens as a Finder window made for it: 660 x 400, a dark picture, `Mono.app` on
the left, a link to Applications on the right, an arrow and "Drag Mono to Applications" between
and above them. The disk's own icon (desktop, Finder's sidebar, the window's title) is
`assets/icon/MonoDark.icns`. Everything for it is in `packaging/macos/dmg/` (its `README.md` has
the details):

- **How it is made.** `packaging/macos/dmg/build.sh <Mono.app> <out.dmg>`, which the macOS job
  runs in *Package .zip and .dmg*. It uses [dmgbuild](https://dmgbuild.readthedocs.io) (pinned
  with hashes in `requirements.txt`, installed into a Python environment of the script's own) to
  write the window's layout straight into the image's `.DS_Store`: Finder is never started, so
  nothing pops up and nothing depends on a desktop session. The layout is `settings.py`. The
  script then mounts the image hidden and read-only and checks it: layout, picture, disk icon,
  and that `Mono.app` inside is the app it was given, file for file, with
  `codesign --verify --strict` passing as before. `Mono.app` itself is never touched (a custom
  icon or any other change to the bundle would break its signature).
- **If it fails.** The workflow tries three times, then ships the plain image as before (a
  folder with `Mono.app` and the link) and puts a warning on the run: the window is looks only.
- **The names under the icons are always black.** Finder shows a window with a background
  picture in its light look, also while macOS is dark, so the lowest part of each glass tile in
  the picture is a light shelf for the name, and `render.sh` checks the contrast there. Keep
  that when changing the picture.
- **To change the picture:** edit `packaging/macos/dmg/background.html`, run
  `packaging/macos/dmg/render.sh` (a Mac with Google Chrome; it opens no window) and commit the
  page with `background.png` and `background@2x.png`. CI only packs the two pictures and needs
  no browser. Icon places are in `settings.py` and in the page: change both.
- **To test locally:** `packaging/macos/dmg/build.sh dist-desktop/Mono.app /tmp/Mono-macOS.dmg`
  (it prints its checks), then double-click the image and look at the window once with macOS
  light and once dark. No script can do that last part.

## The Windows installer

`Mono-Windows-Setup.exe` is made from `packaging/windows/installer.nsi` with NSIS 3 and only
what NSIS ships (Modern UI 2, nsDialogs, System, nsExec): no other plug-ins, so CI's stock
NSIS builds it. What a user gets:

- **One screen, then Mono.** A dark Welcome page (the picture on the left, a short text, an
  **Install** button), a progress bar for a second or two, then Mono opens and Setup closes.
  Per user, no administrator rights, as before.
- **Options, for who wants them.** The "Options…" link on that screen leads to a page with
  the folder, *Add a shortcut to the desktop* (off) and *Open Mono when it's installed* (on).
  With the last one off, Setup stays on "Installation Complete" until it is closed. On the
  command line: `/S` installs without a window (and doesn't start Mono), `/D=C:\folder`
  (last, no quotes) picks the folder.
- **Over a running Mono.** Clicking Install then asks to quit Mono first (Retry / Cancel); a
  silent install waits up to a minute and gives up with exit code 2.
- **Uninstalling** (Settings → Apps) asks once, says that the calendar stays in
  `%APPDATA%\Mono`, and removes everything else, a desktop shortcut only if Setup made it.

How it looks, and where to change it:

- **Colours.** `ART_BG` (`#060914`), `ART_TEXT`, `ART_TEXT_SOFT`, `ART_LINK` at the top of the
  script, with the first two again as Windows colour values for the title bar (Windows 11
  gets a title bar in exactly the page's colour, Windows 10 a dark one). The buttons' strip
  at the bottom and the Options page's controls stay Windows' own.
- **Pictures.** `packaging/windows/art/side.html` (the Welcome page's left part) and
  `header.html` (top right of the other pages) are the sources; `python3
  packaging/windows/art/render.py` (a Mac with Google Chrome; it opens no window) draws them
  at three times their size and writes `side.bmp` and `header.bmp`, checked to be the plain
  24-bit bitmaps NSIS takes. Commit the `.html` with the `.bmp`: CI has no browser. Each
  picture ends in `ART_BG` on the side where it meets the rest of the window. The installer
  scales them to their place on the screen itself (`SmoothImage`: averaged, proportions
  kept), so they are sharp from 100% up to about 250% display scaling and still smooth above
  it. (Modern UI's own stretch options only pick the nearest pixel, which leaves a picture
  shrunk to a third jagged; it is what shows if `SmoothImage` ever fails.) The pictures show
  the app icon, `assets/icon/mark.svg`: re-run `render.py` after the icon changes.
- **The icon** of the installer and the uninstaller is one line, `APP_ICON`: the app's own
  `MonoDark.ico`. The shortcuts and Settings → Apps show `Mono.exe`'s own icon (`build.rs`).
- **Texts.** Every text of Setup's own is a `LangString` in all seven languages; a new one
  needs all seven lines.

To check a change, push it (or run **Actions → Installer check**): the *Installer check*
workflow (`.github/workflows/installer-check.yml`) compiles the installer around the latest
release's `Mono.exe` on Windows, installs and uninstalls it without a window and checks the
files, the shortcut and the registry each time (`packaging/windows/check/check-install.ps1`;
a failure fails the run). Then it clicks through the installer with its window and keeps a
picture of every page, never failing the run (`check/screenshots.ps1`). Download the run's
**installer-check** artifact and look at the pictures and at `notes.txt` (lines starting with
`PROBLEM:` also appear as warnings on the run); the artifact has the built
`Mono-Windows-Setup.exe` too, to try on a real PC. Nothing on a Mac can build or show the
installer, so this run is the only look at it before a release.

## The app icon

One picture for light and dark mode alike (Round 44, "the Page": a white calendar page with a
blue header on a black tile, its corner turning over onto Mono's blue). Everything is drawn by
`python3 assets/icon/make_icon.py` (Xcode 26 or later: `actool`, `swiftc`; plus `iconutil` and
`sips`). The artwork's geometry and colours are at the top of that script; it writes:

- `assets/icon/Mono.icon/`: the Icon Composer document (`icon.json` plus four SVG layers);
- `assets/icon/MonoDark.icns`, `assets/icon/icon-1024.png`: the system's own drawing of it;
- `assets/icon/MonoDark.ico` (through `make_ico.py`): Windows;
- `assets/icon/mark.svg`: the flat artwork for Mono's own pages (Settings → About, the welcome,
  What's new; `src/ui/brand.rs`) and the Windows installer's pictures;
- the PWA and website icons, `site/assets/favicon.svg`, the favicon in `index.html`, and
  `docs/icon-preview.png` (look at it after a change).

Commit the outputs with the script. The word "Dark" in `MonoDark.icns`, `MonoDark.ico` and
`site/assets/icon-dark-*.png` is only a name now (the picture is the same): it stays because
`CFBundleIconFile`, `build.rs`, the installer, the disk image and the web page look the files
up by it, and the system's icon caches know Mono's icon under it.

- **macOS.** `build-desktop.sh` compiles `Mono.icon` with `xcrun actool` into
  `Contents/Resources/Assets.car` and sets `CFBundleIconName` = `Mono`: macOS 26+ draws the icon
  itself, with Liquid Glass, in every *Icon & widget style* (default, dark, clear, tinted);
  macOS 11–25 take the flat pictures `actool` puts beside it. `CFBundleIconFile` = `MonoDark`
  (`MonoDark.icns`) is the fallback. Without Xcode 26 the script warns and builds with the
  `.icns` alone; the release workflow sets `MONO_REQUIRE_ICON=1` to make that an error, picks
  the newest Xcode on the runner first, and checks `Assets.car` and both keys. Mono changes
  nothing about its icon for the system's look (a picked icon, below, is another matter).
- **Windows.** `build.rs` embeds `MonoDark.ico` in `Mono.exe` (Explorer, Start menu, taskbar,
  windows, Settings → Apps); `APP_ICON` in `packaging/windows/installer.nsi` names the same file
  for Setup and the uninstaller.
- **Web.** The PWA icons and the favicon are the same picture; the favicon is full-bleed.

**The other icons (Round 45).** Settings → Appearance → App icon (and, in the apps, a step of
the first run) offers five more: Black, Light, Colour, New Year and Night (`AppIcon` in
`src/model.rs`; `VARIANTS` in `make_icon.py`, the same page in other dress). `make_icon.py`
draws each through Icon Composer and the system as it draws Mono's own, into
`assets/icon/alt/`: `<name>.png` (512 px, the Dock's largest), `<name>.ico` and a flat
`<name>.svg` for Mono's own pages. Where the picked one shows:

- **macOS.** `build-desktop.sh` copies the PNGs to `Contents/Resources/AppIcons/`. While Mono
  runs it puts the picked one in the Dock and the app switcher (`setApplicationIconImage:`;
  `app_icon::choose` in `src/desktop.rs`). While it is quit, the Dock tile plug-in
  (`packaging/macos/dock-tile/`, `Contents/PlugIns/MonoDockTile.docktileplugin`, named by
  `NSDockTilePlugIn`) draws it on Mono's tile if Mono is kept in the Dock: Mono writes the pick
  to its preferences (`MonoAppIcon` in `app.mono.calendar`) and posts
  `app.mono.calendar.app-icon`; the plug-in reads that and nothing else. For Mono's own icon both
  leave the Dock to the bundle's icon (in the system's icon style). The plug-in needs clang;
  `MONO_REQUIRE_DOCKTILE=1` (the release workflow) makes a build without it an error. A test copy
  (`MONO_DATA_DIR` set) never writes the pick. Finder, Launchpad and Spotlight keep the
  bundle's icon: changing it would change the signed bundle.
- **Windows.** `build.rs` embeds the five `.ico` files in `Mono.exe` as icon resources
  101–105 (`ALT_ICONS`; `AppIcon::resource`), and Mono sets the picked one on its windows (the
  small icon) and their taskbar buttons (the big one). The Start menu, Explorer and a pinned
  button while Mono is closed keep `Mono.exe`'s own.
- **Web.** The tab's icon (every `<link rel="icon">`) becomes the picked one's SVG. Not offered
  on a phone or a tablet, whose home screen keeps the icon it was added with.

**Leftovers of the light/dark icons (up to 0.1.3), and how they go away.**

- Up to 0.1.3 Mono gave its own `Mono.app` a light custom icon while macOS was light (0.1.0 a
  dark one while it was dark): an `Icon\r` file plus Finder info, marked with the extended
  attribute `app.mono.calendar.light-icon` (0.1.0: `…dark-icon`; during a write
  `…icon-pending` on `Mono.app`). At its first start a newer Mono takes such an icon off
  (`bundle_icon::clean_up` in `src/desktop.rs`, on a background thread), only on a copy it may
  change (writable, not app-translocated, not quarantined) and only if the marks say it is
  Mono's: a custom icon someone else put on `Mono.app` stays. For that run the Dock may still
  show the old picture, so Mono gives it `MonoDark.icns` once. The in-app updater never carries
  `Icon\r` over, so updated copies usually have nothing to clean up. `build-desktop.sh` strips
  it and all extended attributes before signing (`codesign` refuses Finder info).
- Up to 0.1.3 the bundle also had a Dock tile plug-in
  (`Contents/PlugIns/MonoDockTile.docktileplugin`, named by `NSDockTilePlugIn`) that drew the
  light icon on a quit Mono's Dock tile in light mode, and the light `Mono.icns`. Both went in
  0.1.4 (Round 45 brings a plug-in of that name back for the picked icon, see above);
  the in-app updater removes files a release no longer has. But the Dock keeps a plug-in it has
  loaded, with the picture it has read, until the next login: until then a **quit** Mono can
  still show the old light icon in a light Dock. Logging out and in (or `killall Dock`) ends it.
- On Windows up to 0.1.3, `Mono.exe` carried a second, light icon for a light taskbar. A new
  process starts with the exe's own icon, so nothing is left over after an update.

## Placeholders to fill

- **The website** (`site/index.html`): `[REPO URL]` is the repository, e.g.
  `https://github.com/you/mono`; the Download buttons append `/releases/latest/download/<file>` to
  it. `[RELEASES URL]` is the releases page (`https://github.com/you/mono/releases/latest`). See
  `site/README.md` for the whole list and a `sed` one-liner.
- **The app** (`src/links.rs`): `SITE`, `REPO` and `SYNC_RELAY`; for updates also `UPDATES` and
  `UPDATE_KEYS` (until then Settings says updates aren't set up yet; see "How to ship an update").
  The Website workflow doesn't wait for those two.
- The *Website* workflow refuses to publish while any of these is left (its first step, *Check
  that the addresses are filled in*).

## Signing (later, optional)

Unsigned builds work; users confirm once on first launch (the site and FAQ explain how). Signing
removes those prompts.

**macOS: Developer ID + notarization** (Apple Developer Program, 99 USD a year).

1. Create a *Developer ID Application* certificate, export it as `.p12`, and add repository
   secrets: the certificate (base64), its password, your Apple ID, an app-specific password and your
   team ID.
2. In the macOS job, before packaging: import the certificate into a temporary keychain, then
   replace the ad-hoc signature:
   `codesign --force --deep --options runtime --timestamp --sign "Developer ID Application: …" dist-desktop/Mono.app`
   (Mono needs no extra entitlements: it doesn't use the camera, microphone or contacts).
3. Notarize and staple, then build the `.zip` / `.dmg` from the stapled app:
   `xcrun notarytool submit Mono-macOS.zip --apple-id … --team-id … --password … --wait` and
   `xcrun stapler staple dist-desktop/Mono.app` (staple the `.dmg` too).
4. Shorten the macOS first-launch note on the website and the macOS FAQ.

Keep the bundle id `app.mono.calendar`: notification permissions are tied to it.

**Windows: code signing.** An OV/EV certificate from a CA, or a cloud signing service (Azure
Trusted Signing, SignPath for open-source projects, …). Sign `target\desktop\mono.exe` *before*
it's zipped and packed into the installer, then sign `Mono-Windows-Setup.exe` too:
`signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 …`. SmartScreen warnings
fade as a signed app builds reputation. Then shorten the Windows note and FAQ on the website.
