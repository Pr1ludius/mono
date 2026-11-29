#!/usr/bin/env python3
"""Render the Windows installer's two pictures, side.bmp and header.bmp, from side.html and
header.html in this folder.

    python3 packaging/windows/art/render.py                # both, with the dark app icon
    python3 packaging/windows/art/render.py --icon light   # with the light app icon
    python3 packaging/windows/art/render.py --png DIR      # also keep the PNG renders in DIR

Needs macOS: Google Chrome (or CHROME=/path/to/chrome) draws the pages without a window,
`sips` turns the PNG into a BMP, and this script rewrites that BMP the way NSIS wants it.
Pure standard library otherwise. Commit the two .bmp files with the .html: the release
workflow only reads them (packaging/windows/installer.nsi), it has no browser.

Why 3x. The installer is DPI-aware, so Windows shows its pictures at 100% to 300% and more,
and in a size that also depends on the dialog font. One large picture serves them all:
installer.nsi (SmoothImage) scales it down to the exact size on screen with averaging
(GDI's HALFTONE mode), keeping its proportions. The pages are 170 x 314 and 150 x 57 CSS
pixels, a little wider than the classic 164 x 314 and 150 x 57 of an NSIS installer at
100%, so the side picture always covers its place.

What NSIS (and Windows' LoadImage behind it) needs of a .bmp: a 40-byte BITMAPINFOHEADER,
24 bits per pixel, no compression, no alpha, rows bottom-up. sips writes the rows top-down,
so the file is rewritten here and then checked.
"""
import argparse, os, shutil, struct, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
SCALE = 3
# name: (CSS width, CSS height)
PICTURES = {'side': (170, 314), 'header': (150, 57)}
CHROME = os.environ.get('CHROME', '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome')


def read_bmp(path):
    """Width, height and the rows (top first), each `width * 3` bytes of B, G, R."""
    d = open(path, 'rb').read()
    assert d[:2] == b'BM', 'not a BMP'
    offset = struct.unpack_from('<I', d, 10)[0]
    width, height, planes, bpp, compression = struct.unpack_from('<iiHHI', d, 18)
    # 0 = BI_RGB; 3 = BI_BITFIELDS, which sips uses for 32-bit files (B, G, R, A in that order).
    assert planes == 1 and bpp in (24, 32) and compression in (0, 3), (planes, bpp, compression)
    top_down, height = height < 0, abs(height)
    px = bpp // 8
    stride = (width * px + 3) & ~3
    rows = []
    for y in range(height):
        row = d[offset + y * stride: offset + y * stride + width * px]
        if px == 4:
            row = b''.join(row[i:i + 3] for i in range(0, len(row), 4))
        rows.append(row)
    return width, height, rows if top_down else rows[::-1]


def write_bmp(path, width, height, rows):
    """A 24-bit, uncompressed, bottom-up BMP with a BITMAPINFOHEADER."""
    pad = b'\0' * (-(width * 3) % 4)
    body = b''.join(row + pad for row in reversed(rows))
    header = struct.pack('<IiiHHIIiiII', 40, width, height, 1, 24, 0, len(body), 2835, 2835, 0, 0)
    with open(path, 'wb') as f:
        f.write(b'BM' + struct.pack('<IHHI', 14 + 40 + len(body), 0, 0, 14 + 40) + header + body)


def check_bmp(path, width, height):
    d = open(path, 'rb').read()
    size, _, _, offset = struct.unpack_from('<IHHI', d, 2)
    hsize, w, h, planes, bpp, compression, image = struct.unpack_from('<IiiHHII', d, 14)
    stride = (width * 3 + 3) & ~3
    ok = (d[:2] == b'BM' and size == len(d) and offset == 54 and hsize == 40 and (w, h) == (width, height)
          and planes == 1 and bpp == 24 and compression == 0 and image == stride * height and len(d) == 54 + stride * height)
    if not ok:
        sys.exit(f'{path}: not the BMP NSIS needs: header {hsize} bytes, {w} x {h}, {bpp} bpp, compression {compression}, {len(d)} bytes')


def render(name, icon, tmp, png_dir):
    css_w, css_h = PICTURES[name]
    width, height = css_w * SCALE, css_h * SCALE
    png = os.path.join(tmp, name + '.png')
    url = 'file://' + os.path.join(HERE, name + '.html') + ('?icon=light' if icon == 'light' else '')
    subprocess.run([CHROME, '--headless=new', '--user-data-dir=' + os.path.join(tmp, 'profile'), '--mute-audio', '--no-first-run',
                    '--hide-scrollbars', f'--force-device-scale-factor={SCALE}', f'--window-size={css_w},{css_h}',
                    '--default-background-color=060914ff', '--virtual-time-budget=2000', '--screenshot=' + png, url],
                   check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=120)
    raw = os.path.join(tmp, name + '-sips.bmp')
    subprocess.run(['sips', '-s', 'format', 'bmp', png, '--out', raw], check=True, stdout=subprocess.DEVNULL)
    w, h, rows = read_bmp(raw)
    if (w, h) != (width, height):
        sys.exit(f'{name}: Chrome drew {w} x {h}, expected {width} x {height}')
    out = os.path.join(HERE, name + '.bmp')
    write_bmp(out, width, height, rows)
    check_bmp(out, width, height)
    if png_dir:
        os.makedirs(png_dir, exist_ok=True)
        shutil.copyfile(png, os.path.join(png_dir, name + '.png'))
    print(f'{name}.bmp: {width} x {height}, 24-bit, {os.path.getsize(out)} bytes')


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('--icon', choices=('dark', 'light'), default='dark', help='which app icon the pictures show (default: dark)')
    ap.add_argument('--png', metavar='DIR', help='also keep the PNG renders in DIR')
    args = ap.parse_args()
    if not os.path.exists(CHROME):
        sys.exit(f'Chrome not found at {CHROME}: set CHROME=/path/to/chrome')
    tmp = tempfile.mkdtemp(prefix='mono-installer-art-')
    try:
        for name in PICTURES:
            render(name, args.icon, tmp, args.png)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == '__main__':
    main()
