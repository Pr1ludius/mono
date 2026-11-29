#!/usr/bin/env python3
"""Checks the disk image's background pictures: python3 check_background.py <1x.png> <2x.png>

render.sh runs it on what it rendered, before the pictures in the repository are replaced.
It checks that
  - the 1x picture is the size of the Finder window (settings.py, WINDOW) and the 2x picture
    exactly twice that;
  - under each icon's name the picture is light enough for the name, which Finder draws in the
    light look's label colour (black at 85 %) whatever the system's look is (README.md, "The
    names under the icons"). The contrast is WCAG's: at least 7 : 1 at every pixel the name can
    cover, with some room around the place Finder puts it.
Only the standard library: a PNG as Chrome writes it (8 bits, RGB or RGBA, not interlaced).
"""
import os
import struct
import sys
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
MIN_CONTRAST = 7.0
LABEL_ALPHA = 0.85  # NSColor.labelColor in the light look: black, 85 % opaque
# The box a name can fall in, around the centre of its line: wide enough for "Applications"
# and for "Mono.app" (shown with its extension if the user asked Finder to), with 5 points of
# room above and below an 18-point line.
NAME_BOX = (112, 28)


def layout():
    """The window size, icon size and the centres of the icons in the window, from settings.py."""
    names = {"defines": {}}
    with open(os.path.join(HERE, "settings.py"), encoding="utf-8") as f:
        exec(compile(f.read(), "settings.py", "exec"), names)
    # The hidden files have places too, far below the picture: no name to check there.
    shown = {name: place for name, place in names["icon_locations"].items() if not name.startswith(".")}
    return names["WINDOW"], names["icon_size"], shown


def read_png(path):
    """(width, height, rows) where a row is a list of (r, g, b) tuples."""
    with open(path, "rb") as f:
        data = f.read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path}: not a PNG")
    pos, idat, head = 8, [], None
    while pos < len(data):
        (length,), kind = struct.unpack(">I", data[pos:pos + 4]), data[pos + 4:pos + 8]
        body = data[pos + 8:pos + 8 + length]
        if kind == b"IHDR":
            head = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            idat.append(body)
        pos += 12 + length
    width, height, depth, colour, _, _, interlace = head
    if depth != 8 or colour not in (2, 6) or interlace:
        raise ValueError(f"{path}: expected an 8-bit RGB or RGBA PNG without interlacing")
    n = 3 if colour == 2 else 4
    raw = zlib.decompress(b"".join(idat))
    stride = width * n
    rows, prev = [], bytearray(stride)
    for y in range(height):
        start = y * (stride + 1)
        kind, line = raw[start], bytearray(raw[start + 1:start + 1 + stride])
        for i in range(stride):
            a = line[i - n] if i >= n else 0
            b = prev[i]
            c = prev[i - n] if i >= n else 0
            if kind == 1:
                line[i] = (line[i] + a) & 255
            elif kind == 2:
                line[i] = (line[i] + b) & 255
            elif kind == 3:
                line[i] = (line[i] + (a + b) // 2) & 255
            elif kind == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append([tuple(line[x * n:x * n + 3]) for x in range(width)])
        prev = line
    return width, height, rows


def luminance(rgb):
    def lin(v):
        v /= 255
        return v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4
    r, g, b = rgb
    return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)


def contrast(a, b):
    la, lb = luminance(a), luminance(b)
    return (max(la, lb) + 0.05) / (min(la, lb) + 0.05)


def main(one, two):
    window, icon_size, icons = layout()
    ok = True
    for path, scale in ((one, 1), (two, 2)):
        width, height, rows = read_png(path)
        want = (window[0] * scale, window[1] * scale)
        if (width, height) != want:
            print(f"FAIL {os.path.basename(path)}: {width} x {height}, expected {want[0]} x {want[1]}")
            ok = False
            continue
        print(f"ok   {os.path.basename(path)}: {width} x {height}")
        for name, (cx, cy) in icons.items():
            line_y = cy + icon_size / 2 + 19
            x0, x1 = int((cx - NAME_BOX[0] / 2) * scale), int((cx + NAME_BOX[0] / 2) * scale)
            y0, y1 = int((line_y - NAME_BOX[1] / 2) * scale), int((line_y + NAME_BOX[1] / 2) * scale)
            worst = None
            for y in range(y0, y1):
                for x in range(x0, x1):
                    under = rows[y][x]
                    label = tuple(round(v * (1 - LABEL_ALPHA)) for v in under)
                    c = contrast(under, label)
                    if worst is None or c < worst[0]:
                        worst = (c, under, contrast(under, (0, 0, 0)), contrast(under, (255, 255, 255)))
            c, under, black, white = worst
            verdict = "ok  " if c >= MIN_CONTRAST else "FAIL"
            ok = ok and c >= MIN_CONTRAST
            print(f"{verdict}   name of {name}: lowest contrast {c:.2f} : 1 (on #{under[0]:02X}{under[1]:02X}{under[2]:02X};"
                  f" pure black {black:.2f}, white {white:.2f}), box {x0 // scale},{y0 // scale} to {x1 // scale},{y1 // scale}")
    return 0 if ok else 1


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__.splitlines()[0])
    sys.exit(main(sys.argv[1], sys.argv[2]))
