#!/usr/bin/env python3
"""Reads a mounted Mono disk image back and compares it with settings.py:
    <python with ds_store> check_image.py <mount point>
build.sh runs it on every image it makes, with the Python environment it installed dmgbuild
into (ds_store and mac_alias come with it). It prints what Finder will read from .DS_Store
(the window, the view, where the icons are, which picture lies behind them), checks the picture
(two sizes in one TIFF) and the disk's icon, and exits with 1 if anything differs.
"""
import os
import re
import subprocess
import sys

from ds_store import DSStore
from mac_alias import Alias

HERE = os.path.dirname(os.path.abspath(__file__))


def settings():
    names = {"defines": {}}
    with open(os.path.join(HERE, "settings.py"), encoding="utf-8") as f:
        exec(compile(f.read(), "settings.py", "exec"), names)
    return names


def main(mount):
    want = settings()
    problems = []

    def check(what, got, expected):
        mark = "ok  " if got == expected else "FAIL"
        print(f"{mark} {what}: {got}")
        if got != expected:
            problems.append(f"{what}: {got!r}, expected {expected!r}")

    with DSStore.open(os.path.join(mount, ".DS_Store"), "r") as store:
        window = store["."]["bwsp"]
        view = store["."]["icvp"]
        places = {name: tuple(store[name]["Iloc"]) for name in want["icon_locations"]}
        try:
            has_bookmark = bool(store["."]["pBBk"])
        except KeyError:
            has_bookmark = False

    (x, y), (w, h) = want["window_rect"]
    check("window bounds", window["WindowBounds"], f"{{{{{x}, {y}}}, {{{w}, {h}}}}}")
    for key in ("ShowToolbar", "ShowSidebar", "ShowStatusBar", "ShowPathbar", "ShowTabView"):
        check(f"window {key}", window[key], False)
    check("icon size", view["iconSize"], float(want["icon_size"]))
    check("text size", view["textSize"], float(want["text_size"]))
    check("names under the icons", view["labelOnBottom"], True)
    check("arranged by", view["arrangeBy"], "none")
    check("background type (2 is a picture)", view["backgroundType"], 2)
    for name, place in want["icon_locations"].items():
        check(f"place of {name}", places[name], tuple(place))

    alias = Alias.from_bytes(view["backgroundImageAlias"])
    check("background picture (alias)", f"{alias.volume.name}:{alias.target.filename}", "Mono:.background.tiff")
    check("background picture (bookmark) present", has_bookmark, True)

    # The picture itself: one TIFF with the window-sized picture and one twice that size.
    info = subprocess.run(["/usr/bin/tiffutil", "-info", os.path.join(mount, ".background.tiff")],
                          capture_output=True, text=True).stdout
    sizes = [(int(a), int(b)) for a, b in re.findall(r"Image Width: (\d+) Image Length: (\d+)", info)]
    check("sizes in .background.tiff", sizes, [(w, h), (2 * w, 2 * h)])
    # 72 and 144 dots per inch make both of them w x h points (render.sh sets this).
    dpi = [(int(a), int(b)) for a, b in re.findall(r"Resolution: (\d+), (\d+)", info)]
    check("dots per inch in .background.tiff", dpi, [(72, 72), (144, 144)])

    # The disk's own icon: the file, and the "has a custom icon" flag on the disk's top folder
    # (bit 0x0400 of the Finder flags, bytes 8 and 9 of its Finder info).
    icon = os.path.join(mount, ".VolumeIcon.icns")
    check(".VolumeIcon.icns present", os.path.isfile(icon) and os.path.getsize(icon) > 0, True)
    finder_info = subprocess.run(["/usr/bin/xattr", "-px", "com.apple.FinderInfo", mount],
                                 capture_output=True, text=True).stdout.split()
    flags = int("".join(finder_info[8:10]) or "0", 16)
    check("custom icon flag on the disk", bool(flags & 0x0400), True)

    check("Applications link", os.readlink(os.path.join(mount, "Applications")), "/Applications")
    check("Mono.app present", os.path.isdir(os.path.join(mount, "Mono.app", "Contents", "MacOS")), True)
    visible = sorted(n for n in os.listdir(mount) if not n.startswith("."))
    check("what Finder shows", visible, ["Applications", "Mono.app"])
    # Every hidden file has a place below the window (settings.py), for people who have Finder
    # show hidden files: one without a place would land on the picture.
    hidden = sorted(n for n in os.listdir(mount) if n.startswith("."))
    check("hidden files without a place", [n for n in hidden if n not in want["icon_locations"]], [])
    lowest = min(place[1] for name, place in want["icon_locations"].items() if name.startswith("."))
    check("hidden files are placed below the window", lowest - want["icon_size"] / 2 > h, True)

    if problems:
        print("\n".join(["", "The image is not what settings.py describes:"] + problems), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__.splitlines()[1].strip())
    sys.exit(main(sys.argv[1]))
