#!/usr/bin/env python3
"""Build the Windows icons, assets/icon/Mono.ico and MonoDark.ico, from the macOS renders.

    python3 assets/icon/make_ico.py             # Mono.ico (from the repo root; make_icon.py runs both)
    python3 assets/icon/make_ico.py dark        # MonoDark.ico, from MonoDark.icns / icon-dark-1024.png

Needs macOS `iconutil` and `sips`; pure standard library otherwise. build.rs embeds the
dark one, MonoDark.ico, into Mono.exe (Explorer, taskbar, Start menu, window icon); the
release installer must name the same one (APP_ICON in packaging/windows/installer.nsi).
Mono.exe carries the light Mono.ico as well and gives its windows that one while the Windows
taskbar is light (src/win.rs).

Sizes: 16 and 32 are the pixel-snapped small artwork from Mono.icns, 20 and 24 are scaled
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
# variant: (icns, 1024 px render, output)
VARIANTS = {'light': ('Mono.icns', 'icon-1024.png', 'Mono.ico'),
            'dark': ('MonoDark.icns', 'icon-dark-1024.png', 'MonoDark.ico')}


def sips(args):
    subprocess.run(['sips', *args], check=True, stdout=subprocess.DEVNULL)


def main(variant='light'):
    icns, render1024, ico = VARIANTS[variant]
    tmp = tempfile.mkdtemp(prefix='mono-ico-')
    try:
        iconset = os.path.join(tmp, 'Mono.iconset')
        subprocess.run(['iconutil', '-c', 'iconset', os.path.join(HERE, icns), '-o', iconset], check=True)
        files = {}
        for size, name in SMALL.items():
            files[size] = os.path.join(iconset, name)
        for size in FROM_SMALL_32:
            out = os.path.join(tmp, f'{size}.png')
            sips(['-z', str(size), str(size), files[32], '--out', out])
            files[size] = out
        cropped = os.path.join(tmp, 'crop.png')
        sips(['-c', str(CROP), str(CROP), os.path.join(HERE, render1024), '--out', cropped])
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
        path = os.path.join(HERE, ico)
        with open(path, 'wb') as f:
            f.write(out)
        print(f'Wrote {path} ({", ".join(map(str, sizes))} px, {len(out) // 1024} KB)')
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == '__main__':
    if len(sys.argv) > 2 or (len(sys.argv) == 2 and sys.argv[1] not in VARIANTS):
        sys.exit(f'usage: {sys.argv[0]} [{"|".join(VARIANTS)}]')
    main(*sys.argv[1:])
