# The macOS disk image

`Mono-macOS.dmg` opens as a small Finder window: a picture, Mono on the left, a link to
Applications on the right, an arrow between them. The disk itself (on the desktop, in Finder's
sidebar, in the window's title) carries the dark Mono icon.

```
packaging/macos/dmg/build.sh <path>/Mono.app <path>/Mono-macOS.dmg
```

The release workflow runs this on the app `build-desktop.sh` made (step *Package .zip and .dmg*
in `.github/workflows/release.yml`). If it fails three times, the workflow ships the plain image
(a folder with `Mono.app` and the link) and prints a warning: the window is looks only and never
holds a release back.

| File | What it is |
| --- | --- |
| `build.sh` | Makes the image and checks it |
| `settings.py` | The layout, for dmgbuild: window size, icon size and places, text size |
| `requirements.txt` | dmgbuild and its two libraries, pinned with hashes |
| `background.html` | The picture's source |
| `render.sh` | Renders `background.png` and `background@2x.png` from it (headless Chrome) |
| `background.png`, `background@2x.png` | The rendered picture, committed |
| `check_background.py` | Checks a rendered picture: size, and contrast under the two names |
| `check_image.py` | Reads a mounted image back and compares it with `settings.py` |

## How the image is made

Nothing here starts Finder or opens a window, so it works the same on a CI machine and on a Mac
somebody is using.

1. `build.sh` makes a Python environment of its own (`.venv` here, or `MONO_DMG_VENV`) and
   installs [dmgbuild](https://dmgbuild.readthedocs.io) into it, exactly the versions and files
   named in `requirements.txt` (`pip --require-hashes`). Later runs reuse it.
2. `tiffutil -cathidpicheck` joins the two pictures into one TIFF, so Finder takes the sharp
   one on a Retina screen.
3. dmgbuild creates an HFS+ image, mounts it hidden from Finder, copies `Mono.app` in with
   `ditto`, adds the `Applications` link, the picture (`.background.tiff`) and the disk's icon
   (`.VolumeIcon.icns`, a copy of `assets/icon/MonoDark.icns`, plus the "custom icon" flag on the
   disk), and writes `.DS_Store` itself: the file where Finder keeps a folder's window size, view
   options, icon places and background. Then it compresses the image (zlib, as before).
4. `build.sh` mounts the result once more, read-only and hidden, and checks it
   (`check_image.py`, then the app). Only an image that passes is moved to the output path.

**`Mono.app` is never changed.** No custom icon on the bundle, no "hide extension" flag, no
extra files: any of these changes the bundle next to its code signature, and macOS then tells
people who downloaded it that Mono is damaged. `build.sh` compares the copy in the image with
the app it was given (`diff -r`) and runs `codesign --verify --strict` on it; it fails if the
original passed and the copy doesn't. Which icon Mono shows in the window is the app's own
business (`docs/RELEASING.md`, "The app icon, light and dark").

**The window opens by itself** when someone double-clicks the image: macOS does that for every
read-only disk image. (The older way to ask for it, `bless --openfolder`, doesn't exist on
Apple silicon, which is what the release runs on; it isn't needed.)

## The window

All numbers are points from the top left of the window's content. `settings.py` and
`background.html` both have them: change them together.

- The window is 660 x 428 with its title bar, which leaves 660 x 400 for the content under a
  28-point title bar. The picture is 660 x 428 as well. Finder pins it to the top left and never
  scales it, so the lowest 28 points lie under the window's edge; with a taller or shorter title
  bar a little more or less of that margin shows, never a blank strip.
- Icon view, no toolbar, sidebar, status bar, path bar or tab bar. Icons are 128 points, names
  13 points, under the icons.
- `Mono.app` is centred on (190, 204), `Applications` on (470, 204).

## The names under the icons

Finder draws the two names itself, and a picture can't tell it which colour to use. What Finder
does (read from the Finder of macOS 27.2, and what the author of DropDMG describes for older
versions):

- A window that has a background picture is always shown in the **light** look, also while
  macOS is dark: Finder sets the light appearance on the icon view whenever the background is a
  picture or a colour. So the names are **black** (the label colour, black at 85 %) in both
  looks. They don't turn white in dark mode.
- A name's box starts `icon size / 16 + 2` points below the icon (10 for 128-point icons) and is
  one line, about 18 points at this text size: its middle is 83 points below the icon's centre.

A dark picture alone would therefore leave the names unreadable. So in `background.html` the
lowest 38 points of each glass tile are a light, frosted shelf in the tile's own colour (blue
under Mono, violet under Applications), and the name lies in its middle; everything else stays
dark. The shelf is as dark as the names allow, so that it reads as part of the glass and not as
a button. `check_background.py` (run by `render.sh`) measures the rendered picture: at every
pixel a name can cover, with 5 points of room above and below the line, the contrast with that
black must be at least 7 : 1. It is about 8.1 : 1 at the darkest pixel.

No script here opens a real Finder window, so after changing the layout, open the image on a
Mac in both looks (see "Testing"). If a later macOS starts drawing the names white in dark
mode, light shelves stop working (white on them is about 2 : 1); a mid-grey shelf (about
`#767676`) is then the one colour that keeps 4.5 : 1 against both black and white.

## The hidden files

Besides `Mono.app` and the link, the image holds `.background.tiff`, `.VolumeIcon.icns` and
`.DS_Store`. Finder hides them, unless someone has it show hidden files (Cmd-Shift-. , and it
stays on). `settings.py` gives these three a place far below the window, so such a person gets
a window that scrolls and not three icons lying on the picture. `check_image.py` fails if the
image has a hidden file without a place.

## Changing the picture

1. Edit `background.html`. It is a plain page, 660 x 428 CSS pixels; open it in a browser to
   look at it. Keep the shelves light and under the names, and move the tiles together with
   the icon places in `settings.py`.
2. Run `packaging/macos/dmg/render.sh` (a Mac with Google Chrome; no window opens). It renders
   both sizes, checks them and replaces `background.png` and `background@2x.png`.
3. Build an image and look at it (below). Commit the page and the two pictures together.

The text in the picture is set in the system font, so `render.sh` has to run on a Mac. The fine
grain over the picture is there on purpose: without it the long dark gradients show steps.

## Testing

```
./build-desktop.sh                                    # or unpack a released Mono-macOS.zip with ditto
packaging/macos/dmg/build.sh dist-desktop/Mono.app /tmp/Mono-macOS.dmg
```

`build.sh` prints every check it makes and exits non-zero if one fails. To see what Finder will
read without opening anything:

```
mkdir /tmp/mono-dmg
hdiutil attach -nobrowse -noautoopen -readonly -mountpoint /tmp/mono-dmg /tmp/Mono-macOS.dmg
packaging/macos/dmg/.venv/bin/python packaging/macos/dmg/check_image.py /tmp/mono-dmg
codesign --verify --strict --verbose=2 /tmp/mono-dmg/Mono.app
hdiutil detach /tmp/mono-dmg
```

Then the part no script can do: double-click the image and look. The window should be the
picture with both icons on their tiles and both names, in black, in the middle of the light
shelves, with no toolbar or sidebar; check it once with macOS light and once dark, and look at
the disk's icon on the desktop or in Finder's sidebar. Eject it afterwards.

Eject any other disk called Mono before building a test image (an older download, say). While
one is mounted, dmgbuild's work image is mounted as `/Volumes/Mono 1`, and that path goes into
the record that tells Finder where the picture is. The record also names the file by its
number on the disk, which is what finds it, so such an image should still show its picture;
but CI always builds with `/Volumes/Mono` free, and a test image should be made the same way.

## Updating dmgbuild

Change the versions in `requirements.txt`, take the new hashes
(`pip download --no-deps <name>==<version>`, then `pip hash <file>`), build an image and test
it as above. `build.sh` rebuilds its Python environment whenever `requirements.txt` changes.
