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
3. Wait for the **Release** workflow (about 15–20 minutes). It creates the release "Mono 0.2.0" with
   notes generated from the commits; edit them on GitHub if you like. Running the workflow again
   for the same tag replaces the files.

To try the builds without publishing anything: Actions → Release → *Run workflow*. The files are
then attached to that run as artifacts.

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
| `Mono-macOS.dmg` | Disk image with `Mono.app` (one universal app for Apple silicon and Intel, macOS 11+) and a link to Applications |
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
  `build.rs` embeds the icon (`assets/icon/Mono.ico`) and the version into `Mono.exe` with the
  Windows SDK's `rc.exe` (CI sets `MONO_REQUIRE_ICON=1`, so a missing icon fails the build).
  `.cargo/config.toml` links the C runtime statically (`+crt-static`): without it `Mono.exe`
  would need `VCRUNTIME140.dll`, which Windows doesn't include and Mono doesn't ship. CI checks
  the exe's imports with `dumpbin /dependents` and stops if it is back. (Don't set `RUSTFLAGS`
  for the build: it replaces the flags from `.cargo/config.toml`.) The installer is
  `packaging/windows/installer.nsi` (NSIS).

Locally on Windows, the same `cargo build` gives `target\desktop\mono.exe` (with the same static
runtime); to make the installer, install NSIS and run the `makensis` line from `release.yml`.

## The app icon, light and dark

The icon has a light and a dark variant: `assets/icon/icon.svg` and `assets/icon/icon-dark.svg`
(same geometry). `python3 assets/icon/make_icon.py` renders everything from them (needs `resvg`):
`Mono.icns` / `MonoDark.icns`, `Mono.ico` / `MonoDark.ico`, `icon-1024.png` /
`icon-dark-1024.png`, the PWA icons and `docs/icon-preview.png`. Commit the renders with the SVGs.

- **macOS.** The bundle's icon (`CFBundleIconFile` = `Mono.icns`) is the light one;
  `build-desktop.sh` puts `MonoDark.icns` next to it in `Contents/Resources`. Whenever macOS is
  in dark mode, or the *Icon & widget style* (System Settings → Appearance, macOS 26+) is a dark
  one, Mono shows the dark icon, and switches back when that changes (`app_icon` in
  `src/desktop.rs`; no polling), in three ways:
  - while Mono runs, the Dock and ⌘-Tab get `MonoDark.icns` at run time;
  - Mono gives its own bundle `MonoDark.icns` as a custom icon, which Stage Manager's strip,
    Finder, Spotlight and Launchpad show (see *The bundle's custom icon* below);
  - while Mono is **quit**, a Dock tile plug-in draws a Mono kept in the Dock (see below).
- **Windows.** `Mono.exe` carries `MonoDark.ico` and gives its windows' taskbar buttons and
  Alt+Tab the dark icon while the taskbar is dark (*Choose your mode*: Dark), checked when a
  window comes to the front. The exe's own icon (Explorer, Start menu, a pinned taskbar button)
  stays the light one.
- **Web.** The favicon (in `index.html`, and `site/assets/favicon.svg`) switches by itself with
  an `@media (prefers-color-scheme: dark)` rule inside the SVG. A web manifest can't switch
  icons, so the PWA keeps the light one.

**The Dock tile plug-in (macOS, dark icon while Mono is quit).** The same trick the system
Calendar uses for its date. `packaging/macos/dock-tile/` holds a tiny Objective-C
`NSDockTilePlugIn` (`MonoDockTile.m` + `Info.plist`); `build-desktop.sh` compiles it with
`build.sh` there (clang from the Command Line Tools is enough; universal, macOS 11+, ad-hoc
signed), puts it in `Mono.app/Contents/PlugIns/MonoDockTile.docktileplugin` and adds
`NSDockTilePlugIn` to the Info.plist (without clang it warns and builds Mono without it; the
release workflow sets `MONO_REQUIRE_DOCKTILE=1` and checks the plug-in). The Dock loads it into
its own helper process whenever Mono is in the Dock, running or not; it reads the same two
global preferences as `app_icon` (`AppleInterfaceStyle`, `AppleIconAppearanceTheme`), draws
`MonoDark.icns` from Mono's Resources on the tile while they say dark, and redraws when the
system posts a change (no polling). In light mode it leaves the tile to the bundle icon, except
once `Mono.app` has carried its dark custom icon (below): then it draws the light `Mono.icns`
itself, because the bundle icon may still be the dark one until Mono runs again.

- The Dock reads `NSDockTilePlugIn` when it creates Mono's tile. After installing a build that
  adds it: `lsregister -f /Applications/Mono.app` (`lsregister` lives in
  `/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/`),
  then take Mono out of the Dock and put it back (or log out and in). Later updates keep it.
- To check: dark mode, quit Mono — the Dock keeps the dark icon; switch to light — it turns light.
  `log stream --predicate 'process CONTAINS "dock.external.extra"'` shows the helper's errors.
- The Dock may skip the plug-in of a downloaded Mono that macOS still holds in quarantine (not
  opened and allowed yet); it applies once Mono has been opened.

**The bundle's custom icon (Stage Manager, Finder, Spotlight, Launchpad).** These take an app's
icon from its bundle, never from the image a running app gives the Dock, so the run-time switch
alone left Stage Manager's strip light in dark mode. So in dark mode Mono gives its own
`Mono.app` `MonoDark.icns` as a custom icon (`NSWorkspace setIcon:forFile:options:`, what
Finder's Get Info does: an `Icon\r` file in the bundle plus Finder info on it, marked with the
extended attribute `app.mono.calendar.dark-icon`), and takes it off again in light mode
(`bundle_icon` in `src/desktop.rs`). It runs when Mono starts, before the first window, and on
every change of the system's look; it writes only when the icon must change (once per switch,
about 30–40 ms, on a background thread).

- Stage Manager reads the icon when Mono starts and keeps it while Mono runs: after switching
  between light and dark, the strip follows the next time Mono starts. Finder follows at once;
  Spotlight and Launchpad may take a moment to refresh their caches.
- A custom icon changes the bundle outside its code signature: `codesign --verify` still says
  valid, `codesign --verify --strict` doesn't (the Finder info), and `codesign` refuses to sign
  such a bundle. `build-desktop.sh` removes the icon and all extended attributes before
  signing, so builds are unaffected.
- **Only on copies that may safely change**: a writable `Mono.app` that is neither
  app-translocated (run straight from Downloads or a disk image) nor quarantined. A downloaded
  release stays quarantined (macOS keeps the flag after the first launch), and Gatekeeper
  could take a changed, quarantined bundle for a damaged one; so downloaded copies keep the
  light bundle icon in Stage Manager and Finder (the Dock and ⌘-Tab still turn dark). A copy
  built locally, or one whose quarantine flag the user removed
  (`xattr -d com.apple.quarantine /Applications/Mono.app`), gets the dark one.
- A custom icon someone else put on `Mono.app` (Get Info) is never replaced or removed.
- If a write fails (no permission), Mono stops trying until it starts again.

**Why the bundle has no real dark icon (an asset catalog).** macOS takes a built-in dark app
icon only from an asset catalog (`Assets.car`, `CFBundleIconName`)
compiled by `actool` from an Icon Composer `.icon` file (macOS 26+). This isn't done, because:

- `actool` and Icon Composer come with Xcode only; without them the result can't be built or
  looked at before it ships (the macOS runners have Xcode, but nobody would see the icon first).
- The `.icon` format (`icon.json` plus layers) isn't documented by Apple, so a hand-written one
  can't be checked; and macOS draws `.icon` icons with its own Liquid Glass lighting, masks
  and shadows, which changes how Mono's artwork looks.
- Since Xcode 26.1, `actool` also renders the images older macOS versions use from the `.icon`,
  and `CFBundleIconName` wins over `CFBundleIconFile` there too: the Liquid Glass rendering
  would replace today's icon on every macOS version, and differ by the Xcode on the runner.

To add it later: in Icon Composer (Xcode 26), build `assets/icon/Mono.icon` from layers
(background, the event block, the now line) with Default and Dark appearances; then, in the
macOS job after `./build-desktop.sh`, run
`xcrun actool assets/icon/Mono.icon --compile dist-desktop/Mono.app/Contents/Resources --app-icon Mono --platform macosx --target-device mac --minimum-deployment-target 11.0 --output-partial-info-plist "$RUNNER_TEMP/icon.plist"`
add `CFBundleIconName` = `Mono` to the Info.plist (keep `CFBundleIconFile` as the fallback)
and sign the app again (`codesign --force --deep --sign - dist-desktop/Mono.app`). Let that step
fall back to the plain `.icns` if `actool` fails, and look at the result on macOS 26 and on an
older macOS before the first release with it.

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
