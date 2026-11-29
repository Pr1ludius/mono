#!/usr/bin/env python3
"""Regenerate every Mono icon raster from the master SVGs (assets/icon/icon.svg and icon-dark.svg).

    python3 assets/icon/make_icon.py            # from the repo root
    RESVG=/path/to/resvg python3 assets/icon/make_icon.py

Needs the `resvg` CLI (install once with `cargo install resvg`) plus macOS `sips`
and `iconutil`. Pure standard library otherwise.

Writes:
  assets/icon/icon-1024.png, assets/icon/Mono.icns (16-512 @1x/@2x; the light variant: Mono
                                                  shows it while macOS is light, see src/desktop.rs)
  assets/icon/icon-dark-1024.png, MonoDark.icns  (the dark variant: the desktop app's own icon)
  assets/icon/Mono.ico, MonoDark.ico             (Windows, via make_ico.py; MonoDark.ico is
                                                  Mono.exe's own, Mono.ico = light taskbar)
  assets/pwa/icon-192.png, icon-512.png          (transparent, macOS-style squircle)
  assets/pwa/apple-touch-icon.png                (180px, opaque, full-bleed; iOS rounds it)
  assets/pwa/icon-maskable-512.png               (full-bleed, art inside the 80% safe zone)
  docs/icon-preview.png                          (both variants at 1024/128/32/16 on light and dark)

Each SVG carries two artworks: `.large-only` ("Light glass": frosted white squircle, one glass
event block crossed by the red now line; the dark one is "Graphite glass") and `.small-only`
(the same, pixel-snapped for 16/32 px). Small renders inject a <style> override to swap them.
The web pages and PWA keep the light icon (a manifest can't switch with the theme); their SVG
favicon adapts by itself.
"""
import base64, os, re, shutil, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
PWA = os.path.join(ROOT, 'assets', 'pwa')
DOCS = os.path.join(ROOT, 'docs')
MASTERS = {'light': open(os.path.join(HERE, 'icon.svg')).read(),
           'dark': open(os.path.join(HERE, 'icon-dark.svg')).read()}
SMALL_MAX = 32          # renders at or below this size use the simplified artwork
# Mid stop of each icon's base gradient (fills the corners of the full-bleed renders).
BASE_COLOUR = {'light': '#F6F6F9', 'dark': '#2A2A2F'}


def squircle(svg):
    return re.search(r'<path id="squircle" d="([^"]*)"', svg).group(1)


if squircle(MASTERS['light']) != squircle(MASTERS['dark']):
    sys.exit('icon-dark.svg must use the same squircle path as icon.svg')


def find_resvg():
    for c in (os.environ.get('RESVG'), shutil.which('resvg'), os.path.expanduser('~/.cargo/bin/resvg')):
        if c and os.path.exists(c):
            return c
    sys.exit('resvg not found: run `cargo install resvg` (or set RESVG=/path/to/resvg)')


RESVG = find_resvg()
TMP = tempfile.mkdtemp(prefix='mono-icon-')


def variant(small=False, full_bleed=False, scale=1.0, look='light'):
    svg = MASTERS[look]
    css = []
    if small:
        css.append('.small-only{display:inline}.large-only{display:none}')
    if full_bleed:
        svg = re.sub(r'<g id="shadow">.*?</g>', '', svg, flags=re.S)
        svg = re.sub(r'(<path id="squircle" d=")[^"]*(")', r'\1M0 0H1024V1024H0Z\2', svg)
        css.append('.rim{display:none}')
    if css:
        svg = svg.replace('</defs>', '<style>' + ''.join(css) + '</style></defs>', 1)
    if scale != 1.0:
        head, body = svg.split('</defs>', 1)
        body = body.replace('</svg>', '')
        svg = (f'{head}</defs><rect width="1024" height="1024" fill="{BASE_COLOUR[look]}"/>'
               f'<g transform="translate(512 512) scale({scale:.5f}) translate(-512 -512)">{body}</g></svg>')
    return svg


def render(svg, size, out):
    src = os.path.join(TMP, 'in.svg')
    open(src, 'w').write(svg)
    subprocess.run([RESVG, '-w', str(size), '-h', str(size), src, out], check=True)
    return out


def mac(size, out, look='light'):
    return render(variant(small=size <= SMALL_MAX, look=look), size, out)


def icns(name, look):
    iconset = os.path.join(TMP, f'{name}.iconset')
    os.makedirs(iconset)
    for s in (16, 32, 128, 256, 512):
        for k, suffix in ((1, ''), (2, '@2x')):
            mac(s * k, os.path.join(iconset, f'icon_{s}x{s}{suffix}.png'), look)
    subprocess.run(['iconutil', '-c', 'icns', iconset, '-o', os.path.join(HERE, f'{name}.icns')], check=True)


# macOS (the bundle's icon is the dark one; the light one is set on the Dock while Mono runs
# and macOS is light)
icon1024 = mac(1024, os.path.join(HERE, 'icon-1024.png'))
icns('Mono', 'light')
dark1024 = mac(1024, os.path.join(HERE, 'icon-dark-1024.png'), 'dark')
icns('MonoDark', 'dark')

# PWA / web
mac(192, os.path.join(PWA, 'icon-192.png'))
mac(512, os.path.join(PWA, 'icon-512.png'))
render(variant(full_bleed=True, scale=1024 / 824), 180, os.path.join(PWA, 'apple-touch-icon.png'))
render(variant(full_bleed=True), 512, os.path.join(PWA, 'icon-maskable-512.png'))

# preview sheet: for each variant, 1024 / 128 / 32 / 16 at actual size, plus 32 and 16 magnified
# (nearest neighbour), on a light and a dark background
previews = {}
for look, big in (('light', icon1024), ('dark', dark1024)):
    previews[look] = {s: mac(s, os.path.join(TMP, f'p-{look}-{s}.png'), look) for s in (128, 32, 16)}
    previews[look][1024] = big


def uri(path):
    return 'data:image/png;base64,' + base64.b64encode(open(path, 'rb').read()).decode()


def img(path, x, y, w, pixelated=False):
    r = ' image-rendering="optimizeSpeed"' if pixelated else ''
    return f'<image x="{x}" y="{y}" width="{w}" height="{w}"{r} href="{uri(path)}"/>'


PW, PH = 1520, 1144
parts = []
for row, (look, title) in enumerate((('light', 'Light'), ('dark', 'Dark (macOS in dark mode, dark Windows taskbar)'))):
    sizes, oy = previews[look], row * PH
    for i, (bg, ink) in enumerate((('#F2F2F7', '#3A3A3C'), ('#1C1C1E', '#C7C7CC'))):
        ox = i * PW
        t = lambda x, y, s: f'<text x="{ox + x}" y="{oy + y}" fill="{ink}" font-family="Helvetica Neue, Helvetica, Arial" font-size="22">{s}</text>'
        parts += [f'<rect x="{ox}" y="{oy}" width="{PW}" height="{PH}" fill="{bg}"/>',
                  img(sizes[1024], ox + 48, oy + 60, 1024), t(48, 40, f'{title}: 1024' if i == 0 else '1024'),
                  img(sizes[128], ox + 1160, oy + 80, 128), t(1160, 60, '128'),
                  img(sizes[32], ox + 1160, oy + 290, 32), t(1160, 270, '32'),
                  img(sizes[16], ox + 1240, oy + 298, 16), t(1240, 270, '16'),
                  img(sizes[32], ox + 1160, oy + 420, 256, True), t(1160, 400, '32 px, zoomed 8x'),
                  img(sizes[16], ox + 1160, oy + 760, 256, True), t(1160, 740, '16 px, zoomed 16x')]
sheet = f'<svg xmlns="http://www.w3.org/2000/svg" width="{2 * PW}" height="{2 * PH}">' + ''.join(parts) + '</svg>'
os.makedirs(DOCS, exist_ok=True)
src = os.path.join(TMP, 'preview.svg')
open(src, 'w').write(sheet)
subprocess.run([RESVG, src, os.path.join(DOCS, 'icon-preview.png')], check=True)

shutil.rmtree(TMP)
# Windows icons from the renders above.
for look in ('light', 'dark'):
    subprocess.run([sys.executable, os.path.join(HERE, 'make_ico.py'), look], check=True)
print('icons ok')
