#!/usr/bin/env bash
# Packs Mono.app into the disk image people download: a Finder window with a picture, Mono on
# the left, a link to Applications on the right, and the dark Mono icon as the disk's own.
#   packaging/macos/dmg/build.sh <path>/Mono.app <path>/Mono-macOS.dmg
# The release workflow runs it on the app build-desktop.sh made (docs/RELEASING.md, "The disk
# image"). README.md in this folder says how it works and how to change the picture.
#
# Finder is never started and no window opens: dmgbuild (requirements.txt) writes the window's
# layout into the image's .DS_Store itself. The image is then mounted once more, read-only and
# hidden from Finder, and checked: the layout, the picture, the disk's icon, and that Mono.app
# in it is byte for byte the app it was given, with its signature as valid as before.
#
# Needs macOS (hdiutil, ditto, tiffutil, SetFile, codesign) and python3 (3.9 or newer) with
# venv. The first run installs dmgbuild into a Python environment of its own (network needed):
#   MONO_DMG_VENV   where that environment lives (default: .venv in this folder, not committed)
#   PYTHON          the python3 that creates it (default: python3)
# Exits non-zero, leaving no image at the output path, if the image can't be made or checked.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../../.." && pwd)"
USAGE="usage: $0 <path>/Mono.app <path>/Mono-macOS.dmg"
APP="${1:?$USAGE}"
OUT="${2:?$USAGE}"
VOLUME="Mono"
ICON="$REPO/assets/icon/MonoDark.icns"

if [ ! -d "$APP/Contents/MacOS" ]; then
  echo "dmg: $APP is not an app bundle" >&2
  exit 1
fi
for f in "$HERE/background.png" "$HERE/background@2x.png" "$ICON"; do
  if [ ! -s "$f" ]; then echo "dmg: $f is missing" >&2; exit 1; fi
done

TMP="${TMPDIR:-/tmp}"
WORK="$(mktemp -d "${TMP%/}/mono-dmg.XXXXXX")"
MNT="$WORK/mnt"
VENV="${MONO_DMG_VENV:-$HERE/.venv}"
PY="$VENV/bin/python"

# Runs a command, showing what it printed only if it fails (hdiutil is chatty).
quiet() {
  local out
  if ! out="$("$@" 2>&1)"; then
    printf '%s\n' "$out" >&2
    return 1
  fi
}

# Detaches every disk image that lives in $WORK: the check's own mount, or dmgbuild's if it
# was stopped half-way. Nothing of this script stays mounted, whatever happens.
detach_ours() {
  [ -x "$PY" ] || return 0
  hdiutil info -plist 2>/dev/null | "$PY" -c '
import os, plistlib, sys
work = os.path.realpath(sys.argv[1]) + os.sep
for image in plistlib.loads(sys.stdin.buffer.read()).get("images", []):
    if os.path.realpath(image.get("image-path", "")).startswith(work):
        devices = [e["dev-entry"] for e in image.get("system-entities", []) if "dev-entry" in e]
        if devices:
            print(min(devices, key=len))
' "$WORK" 2>/dev/null | while read -r device; do
    for _ in 1 2 3 4 5; do
      if hdiutil detach "$device" >/dev/null 2>&1; then continue 2; fi
      sleep 2
    done
    hdiutil detach -force "$device" >/dev/null 2>&1 || true
  done
}
cleanup() {
  detach_ours
  rm -rf "$WORK"
}
trap cleanup EXIT

# ---- The Python environment with dmgbuild, made once and reused while requirements.txt
# ---- stays the same.
WANT="$(shasum -a 256 < "$HERE/requirements.txt" | cut -d' ' -f1)"
if [ ! -x "$VENV/bin/python" ] || [ "$(cat "$VENV/.mono-requirements" 2>/dev/null)" != "$WANT" ]; then
  echo "dmg: installing dmgbuild into $VENV"
  rm -rf "$VENV"
  # pip's own temporary files go into the work folder, which is removed at the end (the pip
  # that comes with an older Python leaves its certificate file behind).
  TMPDIR="$WORK" "${PYTHON:-python3}" -m venv "$VENV"
  TMPDIR="$WORK" "$VENV/bin/python" -m pip install --quiet --disable-pip-version-check --require-hashes \
    -r "$HERE/requirements.txt"
  echo "$WANT" > "$VENV/.mono-requirements"
fi

# ---- The app's signature before anything is done: it must come out the same.
SIGNED=0
if codesign --verify --strict "$APP" >/dev/null 2>&1; then SIGNED=1; fi

# ---- The picture: both sizes in one TIFF, so Finder takes the sharp one on a Retina screen.
quiet tiffutil -cathidpicheck "$HERE/background.png" "$HERE/background@2x.png" -out "$WORK/background.tiff"

# ---- The image.
echo "dmg: building the image"
quiet "$PY" -m dmgbuild -s "$HERE/settings.py" --no-hidpi --detach-retries 30 \
  -D "app=$APP" -D "background=$WORK/background.tiff" -D "icon=$ICON" \
  "$VOLUME" "$WORK/$VOLUME.dmg"

# ---- Check it: mounted read-only in the work folder, where Finder doesn't see it.
echo "dmg: checking the image"
mkdir "$MNT"
quiet hdiutil attach -nobrowse -noautoopen -readonly -mountpoint "$MNT" "$WORK/$VOLUME.dmg"
"$PY" "$HERE/check_image.py" "$MNT"
if ! cmp -s "$ICON" "$MNT/.VolumeIcon.icns"; then
  echo "dmg: the disk's icon is not $ICON" >&2
  exit 1
fi
# Mono.app must be exactly the app that was given: same files, same signature result.
if ! diff -r "$APP" "$MNT/Mono.app" >/dev/null; then
  echo "dmg: Mono.app in the image differs from $APP:" >&2
  diff -rq "$APP" "$MNT/Mono.app" >&2 || true
  exit 1
fi
echo "ok   Mono.app in the image has the same files as $APP"
if [ "$SIGNED" = 1 ]; then
  codesign --verify --strict --verbose=2 "$MNT/Mono.app"
  echo "ok   codesign --verify --strict passes on Mono.app in the image, as before packing"
elif codesign --verify --strict "$MNT/Mono.app" >/dev/null 2>&1; then
  echo "dmg: $APP failed codesign --verify --strict, yet the copy in the image passes?" >&2
  exit 1
else
  echo "note $APP does not pass codesign --verify --strict; the copy in the image is the same"
fi
detach_ours
quiet hdiutil verify "$WORK/$VOLUME.dmg"
echo "ok   hdiutil verify"

mkdir -p "$(dirname "$OUT")"
mv -f "$WORK/$VOLUME.dmg" "$OUT"
ls -l "$OUT"
