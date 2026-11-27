#!/usr/bin/env python3
"""Regenerate the macOS menu bar (status bar) icons: a small calendar page with today's
day number, one frame per day 1-31.

    python3 assets/tray/make_tray.py            # from the repo root
    RESVG=/path/to/resvg python3 assets/tray/make_tray.py

Needs the `resvg` CLI (`cargo install resvg`, same as assets/icon/make_icon.py).
Pure standard library otherwise.

The artwork is drawn here as SVG (outline, header band, two rings and hand-drawn stroke
digits, so no font file is involved and the output is identical on every machine) and
rendered at 36x36 px = 18x18 pt at 2x, the size tray-icon gives a status item image.

Writes (into this folder):
  tray-days.bin   the 31 frames as one zlib stream. Header: b"MTRY", width, height, count
                  (one byte each), then width*height alpha bytes per frame, day 1 first.
                  Template image: colour is black, only alpha matters, macOS tints it for
                  the light / dark menu bar. Loaded by src/tray.rs (include_bytes! +
                  miniz_oxide), under 3 KB in the binary.
  tray-day.svg    the master artwork for one day (16), for editing / review.
  preview.png     every frame on a light and a dark menu bar, at 2x and 1x.
"""
import os, shutil, struct, subprocess, sys, tempfile, zlib

HERE = os.path.dirname(os.path.abspath(__file__))
SIZE = 36            # px (18 pt @2x)
DAYS = range(1, 32)

# ---- artwork (36 x 36 user units = px) ---------------------------------------------------
OUT_L, OUT_R = 4.0, 32.0      # outer edge of the outline
OUT_T, OUT_B = 6.0, 33.0
RADIUS = 6.0                  # outer corner radius
LINE = 2.0                    # outline weight (1 pt; whole pixels keep it crisp)
HEADER_B = 12.0               # bottom edge of the filled header band
RING_X = (11.5, 24.5)         # binder rings (short rounded pegs above the header)
RING_T, RING_B, RING_W = 3.0, 9.0, 3.0
RING_GAP = 1.5                # transparent moat cut around each ring
DIGIT_W = 2.5                 # digit stroke weight
DIGIT_H = 10.5                # digit skeleton height (cap height = DIGIT_H + DIGIT_W = 13 px)
DIGIT_GAP = 1.2               # space between the two digits (between ink edges)
NUM_CY = (HEADER_B + OUT_B - LINE) / 2         # centre of the page below the header (21.5)

# Digit skeletons in a 6 x 10 box (y down), drawn with round caps / joins.
# (path, advance width of the skeleton box)
D = {
    '0': ('M3 0C5 0 6 1.7 6 4V6C6 8.3 5 10 3 10S0 8.3 0 6V4C0 1.7 1 0 3 0Z', 6.0),
    '1': ('M0.4 2.1L2.9 0V10', 2.9),
    '2': ('M0.25 2.6C0.5 1 1.5 0 3.05 0C4.75 0 5.8 1.05 5.8 2.65C5.8 3.85 5.2 4.75 4.1 5.85L0.15 10H6', 6.0),
    '3': ('M0.3 1.05C0.9 0.35 1.85 0 2.95 0C4.6 0 5.65 0.9 5.65 2.4C5.65 3.85 4.55 4.7 2.75 4.7H2.5'
          'M2.75 4.7C4.85 4.7 6 5.65 6 7.25C6 8.95 4.7 10 2.95 10C1.75 10 0.7 9.6 0.05 8.8', 6.0),
    '4': ('M4.55 10V0L0 7H6.1', 6.1),
    '5': ('M5.5 0H1.05L0.55 4.55C1.15 4 2 3.7 3 3.7C4.85 3.7 6 4.9 6 6.8C6 8.75 4.7 10 2.9 10'
          'C1.7 10 0.7 9.5 0.1 8.65', 6.0),
    '6': ('M5.15 0.75C4.6 0.25 3.9 0 3.15 0C1.15 0 0 1.95 0 5.2C0 8.35 1.1 10 3 10C4.8 10 6 8.75 6 6.85'
          'C6 5.05 4.85 3.85 3.1 3.85C1.65 3.85 0.55 4.65 0.08 5.95', 6.0),
    '7': ('M0 0H6C4.25 2.6 2.9 5.75 2.4 10', 6.0),
    '8': ('M3 4.65C1.5 4.65 0.4 3.75 0.4 2.33S1.5 0 3 0S5.6 0.9 5.6 2.33S4.5 4.65 3 4.65Z'
          'M3 4.65C1.2 4.65 0 5.65 0 7.3S1.2 10 3 10S6 8.95 6 7.3S4.8 4.65 3 4.65Z', 6.0),
}
# 9 = 6 turned half a turn.
D['9'] = (D['6'][0], 6.0)


def number_svg(n):
    s = DIGIT_H / 10.0
    text = str(n)
    widths = [D[c][1] * s + DIGIT_W for c in text]          # ink width of each digit
    total = sum(widths) + DIGIT_GAP * (len(text) - 1)
    x = round((OUT_L + OUT_R) / 2 - total / 2)   # left ink edge on a whole pixel
    y = NUM_CY - DIGIT_H / 2
    out = []
    for c, w in zip(text, widths):
        path, _ = D[c]
        ox = x + DIGIT_W / 2
        tf = f'translate({ox:.3f} {y:.3f}) scale({s:.4f})'
        if c == '9':
            tf += ' rotate(180 3 5)'
        out.append(f'<path transform="{tf}" d="{path}"/>')
        x += w + DIGIT_GAP
    return (f'<g fill="none" stroke="#000" stroke-width="{DIGIT_W / s:.4f}" '
            f'stroke-linecap="round" stroke-linejoin="round">{"".join(out)}</g>')


def svg(day, px=SIZE):
    h = LINE / 2
    # Outline path centred on the stroke so its outer edge sits on OUT_*.
    l, r, t, b, rad = OUT_L + h, OUT_R - h, OUT_T + h, OUT_B - h, RADIUS - h
    frame = (f'<rect x="{l}" y="{t}" width="{r - l}" height="{b - t}" rx="{rad}" '
             f'fill="none" stroke="#000" stroke-width="{LINE}"/>')
    # Header band: the top of the (outer) rounded rect down to HEADER_B.
    header = (f'<clipPath id="page"><rect x="{OUT_L}" y="{OUT_T}" width="{OUT_R - OUT_L}" '
              f'height="{OUT_B - OUT_T}" rx="{RADIUS}"/></clipPath>'
              f'<rect x="{OUT_L}" y="{OUT_T}" width="{OUT_R - OUT_L}" height="{HEADER_B - OUT_T}" '
              f'fill="#000" clip-path="url(#page)"/>')
    moats = ''.join(
        f'<line x1="{x}" y1="{RING_T - 3}" x2="{x}" y2="{RING_B}" stroke="#000" '
        f'stroke-width="{RING_W + 2 * RING_GAP}" stroke-linecap="round"/>' for x in RING_X)
    rings = ''.join(
        f'<line x1="{x}" y1="{RING_T}" x2="{x}" y2="{RING_B}" stroke="#000" '
        f'stroke-width="{RING_W}" stroke-linecap="round"/>' for x in RING_X)
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{px}" height="{px}" viewBox="0 0 {SIZE} {SIZE}">'
        f'<defs><mask id="cut" maskUnits="userSpaceOnUse" x="0" y="0" width="{SIZE}" height="{SIZE}">'
        f'<rect width="{SIZE}" height="{SIZE}" fill="#fff"/>{moats}</mask></defs>'
        f'<g mask="url(#cut)">{frame}{header}</g>{rings}{number_svg(day)}</svg>')


# ---- tiny PNG codec (8-bit RGBA, what resvg writes) ---------------------------------------

def png_read_rgba(path):
    data = open(path, 'rb').read()
    assert data[:8] == b'\x89PNG\r\n\x1a\n', path
    pos, idat, w = 8, b'', 0
    while pos < len(data):
        ln, typ = struct.unpack('>I4s', data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + ln]
        if typ == b'IHDR':
            w, h, depth, ctype, _, _, interlace = struct.unpack('>IIBBBBB', body)
            assert depth == 8 and ctype == 6 and interlace == 0, 'expected 8-bit RGBA PNG'
        elif typ == b'IDAT':
            idat += body
        pos += 12 + ln
    raw = zlib.decompress(idat)
    stride, bpp = w * 4, 4
    out, prev, i = bytearray(), bytearray(stride), 0
    while i < len(raw):
        f, line = raw[i], bytearray(raw[i + 1:i + 1 + stride])
        i += 1 + stride
        for x in range(stride):
            a = line[x - bpp] if x >= bpp else 0
            b = prev[x]
            c = prev[x - bpp] if x >= bpp else 0
            if f == 1:
                line[x] = (line[x] + a) & 255
            elif f == 2:
                line[x] = (line[x] + b) & 255
            elif f == 3:
                line[x] = (line[x] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        out += line
        prev = line
    return w, len(out) // stride, bytes(out)


def png_write_rgb(path, w, h, rgb):
    def chunk(t, b):
        return struct.pack('>I', len(b)) + t + b + struct.pack('>I', zlib.crc32(t + b) & 0xffffffff)
    raw = b''.join(b'\0' + rgb[y * w * 3:(y + 1) * w * 3] for y in range(h))
    with open(path, 'wb') as f:
        f.write(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0))
                + chunk(b'IDAT', zlib.compress(raw, 9)) + chunk(b'IEND', b''))


# ---- build ---------------------------------------------------------------------------------

def find_resvg():
    for c in (os.environ.get('RESVG'), shutil.which('resvg'), os.path.expanduser('~/.cargo/bin/resvg')):
        if c and os.path.exists(c):
            return c
    sys.exit('resvg not found: run `cargo install resvg` (or set RESVG=/path/to/resvg)')


def render(resvg, tmp, day, px):
    src, dst = os.path.join(tmp, f'{day}-{px}.svg'), os.path.join(tmp, f'{day}-{px}.png')
    open(src, 'w').write(svg(day, px))
    subprocess.run([resvg, '-w', str(px), '-h', str(px), src, dst], check=True)
    w, h, rgba = png_read_rgba(dst)
    assert (w, h) == (px, px)
    return rgba[3::4]           # alpha only


def preview(frames2x, frames1x):
    """All days on a light and a dark menu bar, 2x on top, 1x (downsampled by AppKit) below."""
    cols, cell2, cell1, pad = 16, 48, 24, 8
    rows = 2
    band2, band1 = rows * cell2, rows * cell1
    w = cols * cell2 + 2 * pad
    bands = [((236, 236, 236), (0, 0, 0)), ((40, 40, 42), (255, 255, 255))]
    h = len(bands) * (band2 + band1 + 3 * pad)
    img = bytearray(b'\xff' * (w * h * 3))

    def put(x0, y0, alpha, px, bg, fg):
        for y in range(px):
            for x in range(px):
                a = alpha[y * px + x] / 255.0
                o = ((y0 + y) * w + x0 + x) * 3
                img[o:o + 3] = bytes(round(bg[k] * (1 - a) + fg[k] * a) for k in range(3))

    y = 0
    for bg, fg in bands:
        bh = band2 + band1 + 3 * pad
        for yy in range(y, y + bh):
            img[yy * w * 3:(yy + 1) * w * 3] = bytes(bg) * w
        for i, day in enumerate(DAYS):
            cx, cy = pad + (i % cols) * cell2, y + pad + (i // cols) * cell2
            put(cx + (cell2 - SIZE) // 2, cy + (cell2 - SIZE) // 2, frames2x[day], SIZE, bg, fg)
            cx1, cy1 = pad + (i % cols) * cell1, y + 2 * pad + band2 + (i // cols) * cell1
            put(cx1 + (cell1 - SIZE // 2) // 2, cy1 + (cell1 - SIZE // 2) // 2, frames1x[day], SIZE // 2, bg, fg)
        y += bh
    png_write_rgb(os.path.join(HERE, 'preview.png'), w, h, bytes(img))


def main():
    resvg = find_resvg()
    tmp = tempfile.mkdtemp(prefix='mono-tray-')
    try:
        frames2x = {d: render(resvg, tmp, d, SIZE) for d in DAYS}
        frames1x = {d: render(resvg, tmp, d, SIZE // 2) for d in DAYS}
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
    blob = b'MTRY' + bytes([SIZE, SIZE, len(DAYS)]) + b''.join(frames2x[d] for d in DAYS)
    packed = zlib.compress(blob, 9)
    open(os.path.join(HERE, 'tray-days.bin'), 'wb').write(packed)
    open(os.path.join(HERE, 'tray-day.svg'), 'w').write(svg(16) + '\n')
    preview(frames2x, frames1x)
    print(f'tray-days.bin: {len(DAYS)} frames {SIZE}x{SIZE}, {len(packed)} bytes; preview.png written')


if __name__ == '__main__':
    main()
