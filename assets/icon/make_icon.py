#!/usr/bin/env python3
"""Draws the Mono app icon (1024px PNG) with no dependencies, then builds Mono.icns via sips/iconutil."""
import math, os, struct, subprocess, zlib
N = 1024
HERE = os.path.dirname(os.path.abspath(__file__))

def px(x, y):
    cx = cy = N / 2
    r, n = N * 0.45, 5.0
    dx, dy = abs(x + .5 - cx) / r, abs(y + .5 - cy) / r
    se = (dx ** n + dy ** n) ** (1 / n)
    if se > 1.0:
        return (0, 0, 0, 0)
    a = max(0.0, min(1.0, (1.0 - se) * r / 1.2))
    g = int(24 - 16 * (y / N))
    col = [g, g, g]
    R, ring = N * 0.23, N * 0.034
    d = math.hypot(x + .5 - cx, y + .5 - cy)
    def blend(c, v, al):
        return [int(c[i] * (1 - al) + v * al) for i in range(3)]
    if x + .5 < cx and d < R:
        col = blend(col, 245, max(0.0, min(1.0, R - d)))
    edge = abs(d - R)
    if edge < ring / 2 + 1:
        col = blend(col, 245, max(0.0, min(1.0, ring / 2 + .5 - edge)))
    return (col[0], col[1], col[2], int(255 * a))

raw = bytearray()
for y in range(N):
    raw.append(0)
    for x in range(N):
        raw.extend(px(x, y))
def chunk(t, d):
    return struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t + d) & 0xffffffff)
png = b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', N, N, 8, 6, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(bytes(raw), 9)) + chunk(b'IEND', b'')
src = os.path.join(HERE, 'icon-1024.png')
open(src, 'wb').write(png)
iconset = os.path.join(HERE, 'Mono.iconset')
os.makedirs(iconset, exist_ok=True)
for s in (16, 32, 128, 256, 512):
    for scale, suffix in ((1, ''), (2, '@2x')):
        subprocess.run(['sips', '-z', str(s * scale), str(s * scale), src, '--out', os.path.join(iconset, f'icon_{s}x{s}{suffix}.png')], check=True, capture_output=True)
subprocess.run(['iconutil', '-c', 'icns', iconset, '-o', os.path.join(HERE, 'Mono.icns')], check=True)
subprocess.run(['rm', '-rf', iconset])
print('icon ok')
