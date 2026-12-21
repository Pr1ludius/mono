#!/usr/bin/env python3
"""Build the Windows icon, assets/icon/MonoDark.ico, from the macOS renders.

    python3 assets/icon/make_ico.py             # from the repo root (make_icon.py runs it)

Needs macOS `iconutil` and `sips`; pure standard library otherwise. build.rs embeds it into
Mono.exe (Explorer, taskbar, Start menu, window icon); the release installer must name the
same file (APP_ICON in packaging/windows/installer.nsi). The name says "Dark" for those two
places only: since Round 44 the icon has one look (make_icon.py).

Sizes: 16 and 32 are the pixel-snapped small artwork from MonoDark.icns, 20 and 24 are scaled
from the small 32, and 40-256 from icon-1024.png. Windows icons fill their square, unlike the
macOS grid with its wide margin, so the large renders are cropped to the squircle (and the
edge of its shadow) first. Every entry is stored as PNG (supported since Windows Vista).
"""
import os, shutil, struct, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
CROP = 864          # of 1024: the squircle (824) plus a little of its shadow
SMALL = {16: 'icon_16x16.png', 32: 'icon_32x32.png'}
FROM_SMALL_32 = (20, 24)
LARGE = (40, 48, 64, 128, 256)
ICNS, RENDER_1024, ICO = 'MonoDark.icns', 'icon-1024.png', 'MonoDark.ico'


def sips(args):
    subprocess.run(['sips', *args], check=True, stdout=subprocess.DEVNULL)


def main():
    icns, render1024, ico = ICNS, RENDER_1024, ICO
    tmp = tempfile.mkdtemp(prefix='mono-ico-')
    try:
        iconset = os.path.join(tmp, 'Mono.iconset')
        subprocess.run(['iconutil', '-c', 'iconset', os.path.join(HERE, icns), '-o', iconset], check=True)
        build({size: os.path.join(iconset, name) for size, name in SMALL.items()}, os.path.join(HERE, render1024), os.path.join(HERE, ico))
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def build(small, render1024, path):
    """An .ico at `path` from the system's 16 and 32 px drawings (`small`: {16: png, 32: png})
    and its 1024 px one. Round 45 — also the other icons' (make_icon.py, VARIANTS)."""
    tmp = tempfile.mkdtemp(prefix='mono-ico-')
    try:
        files = dict(small)
        for size in FROM_SMALL_32:
            out = os.path.join(tmp, f'{size}.png')
            sips(['-z', str(size), str(size), files[32], '--out', out])
            files[size] = out
        cropped = os.path.join(tmp, 'crop.png')
        sips(['-c', str(CROP), str(CROP), render1024, '--out', cropped])
        for size in LARGE:
            out = os.path.join(tmp, f'{size}.png')
            sips(['-z', str(size), str(size), cropped, '--out', out])
            files[size] = out

        sizes = sorted(files)
        images = [open(files[s], 'rb').read() for s in sizes]
        for s, data in zip(sizes, images):
            # Width, height (IHDR) and RGBA, 8 bits per channel: what Windows expects of a PNG icon.
            w, h, depth, colour = struct.unpack('>IIBB', data[16:26])
            assert data[:8] == b'\x89PNG\r\n\x1a\n' and (w, h) == (s, s) and (depth, colour) == (8, 6), (s, w, h, depth, colour)

        # ICONDIR, then one 16-byte ICONDIRENTRY per image, then the images.
        out = bytearray(struct.pack('<HHH', 0, 1, len(sizes)))
        offset = 6 + 16 * len(sizes)
        for s, data in zip(sizes, images):
            dim = 0 if s >= 256 else s
            out += struct.pack('<BBBBHHII', dim, dim, 0, 0, 1, 32, len(data), offset)
            offset += len(data)
        for data in images:
            out += data
        with open(path, 'wb') as f:
            f.write(out)
        print(f'Wrote {path} ({", ".join(map(str, sizes))} px, {len(out) // 1024} KB)')
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == '__main__':
    if len(sys.argv) > 1:
        sys.exit(f'usage: {sys.argv[0]}')
    main()
