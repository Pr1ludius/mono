#!/usr/bin/env bash
# Renders the disk image's background picture from background.html:
#   packaging/macos/dmg/render.sh        → background.png (660 x 428) and background@2x.png
# Run it after changing background.html and commit the two pictures with it: the release
# workflow only packs them (build.sh), so it needs no browser.
#
# Needs a Mac with Google Chrome (or Chromium; CHROME=<path to its binary> picks another one):
# Chrome draws the page without opening a window. The text is set in the system font, which is
# why this runs on a Mac. python3 (any; no packages) checks the result (check_background.py).
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"

CHROME="${CHROME:-}"
if [ -z "$CHROME" ]; then
  for c in "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" \
           "/Applications/Chromium.app/Contents/MacOS/Chromium" \
           "$HOME/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"; do
    if [ -x "$c" ]; then CHROME="$c"; break; fi
  done
fi
if [ -z "$CHROME" ] || [ ! -x "$CHROME" ]; then
  echo "render: Google Chrome not found (set CHROME=<path to the browser's binary>)" >&2
  exit 1
fi

TMP="${TMPDIR:-/tmp}"
WORK="$(mktemp -d "${TMP%/}/mono-dmg-render.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

# The size of the page in points: the Finder window with its title bar (settings.py, WINDOW).
W=660
H=428
shot() { # <scale> <file>
  "$CHROME" --headless=new --user-data-dir="$WORK/profile" --mute-audio --no-first-run \
    --hide-scrollbars --disable-gpu --force-color-profile=srgb \
    --window-size="$W,$H" --force-device-scale-factor="$1" \
    --screenshot="$WORK/$2" "file://$HERE/background.html" >/dev/null 2>&1
  if [ ! -s "$WORK/$2" ]; then
    echo "render: Chrome made no picture for scale $1" >&2
    exit 1
  fi
}
shot 1 background.png
shot 2 background@2x.png

# 72 and 144 dots per inch, so that both pictures are 660 x 428 points: tiffutil (build.sh)
# keeps these numbers, and Finder picks the picture for the screen by them. sips also marks
# the pictures as sRGB, which is what Chrome drew.
sips -s dpiWidth 72 -s dpiHeight 72 "$WORK/background.png" >/dev/null
sips -s dpiWidth 144 -s dpiHeight 144 "$WORK/background@2x.png" >/dev/null

# The size and the colour under the two names, before anything is replaced.
python3 "$HERE/check_background.py" "$WORK/background.png" "$WORK/background@2x.png"
cp "$WORK/background.png" "$HERE/background.png"
cp "$WORK/background@2x.png" "$HERE/background@2x.png"
ls -l "$HERE/background.png" "$HERE/background@2x.png"
