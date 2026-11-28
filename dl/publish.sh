#!/usr/bin/env bash
# Puts a release's signed update files on dl.monocalendar.app, where the desktop apps look
# for updates (UPDATES in src/links.rs).
#   dl/publish.sh 0.1.0
# Takes Mono-update-<version>.tar.gz from that GitHub release (the Release workflow made and
# signed it), unpacks it into dl/public/<folder>/ and deploys the "mono-dl" Worker.
# Stable versions only, never a -beta: every installed Mono reads this folder.
# Needs: curl, tar, and wrangler signed in (npx wrangler login). See README.md.
set -euo pipefail
cd "$(dirname "$0")"

VERSION="${1:?usage: dl/publish.sh <version>, e.g. dl/publish.sh 0.1.0}"
case "$VERSION" in *-*) echo "error: $VERSION is a pre-release; only stable versions go here" >&2; exit 1 ;; esac

REPO="$(sed -n 's/^pub const REPO: &str = "\(.*\)";$/\1/p' ../src/links.rs | head -n 1)"
UPDATES="$(sed -n 's/^pub const UPDATES: &str = "\(.*\)";$/\1/p' ../src/links.rs | head -n 1)"
FOLDER="${UPDATES##*/}"
if [ -z "$REPO" ] || [ -z "$FOLDER" ]; then echo "error: REPO or UPDATES not found in src/links.rs" >&2; exit 1; fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
echo "Downloading Mono-update-$VERSION.tar.gz from $REPO …"
curl -fsSL -o "$WORK/update.tar.gz" "$REPO/releases/download/v$VERSION/Mono-update-$VERSION.tar.gz"
mkdir "$WORK/update"
tar -xzf "$WORK/update.tar.gz" -C "$WORK/update"
for f in stable/latest.json stable/latest.json.sig; do
  if [ ! -f "$WORK/update/$f" ]; then echo "error: $f is missing in the update package" >&2; exit 1; fi
done
if ! grep -q "\"version\": *\"$VERSION\"" "$WORK/update/stable/latest.json"; then
  echo "error: the package's manifest is not for version $VERSION" >&2; exit 1
fi

# The files are named by their content and never change: earlier ones stay, so a copy that
# read the previous manifest a moment ago still finds its files. The manifest goes in last.
DEST="public/$FOLDER"
mkdir -p "$DEST/files" "$DEST/stable"
cp "$WORK/update/files/"*.gz "$DEST/files/"
cp "$WORK/update/stable/latest.json.sig" "$DEST/stable/latest.json.sig"
cp "$WORK/update/stable/latest.json" "$DEST/stable/latest.json"
echo "Files in $DEST/files: $(ls "$DEST/files" | wc -l | tr -d ' ')"

npx wrangler deploy
echo "Published $VERSION → $UPDATES/stable/latest.json"
