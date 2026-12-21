#!/usr/bin/env python3
"""Draw the Mono icon ("the Page", Round 44) and render every file made from it.

    python3 assets/icon/make_icon.py            # from the repo root

Needs Xcode 26 or later (`xcrun actool` compiles Icon Composer icons, `swiftc` builds the
renderer, render.swift) plus macOS `iconutil` and `sips`. Pure standard library otherwise.

The artwork: a calendar page with a blue header, its bottom-right corner turning over, and
under it the next page in Mono's blue running into violet. Mono's days, and what you make of
them. The geometry and colours are in this file (ART below); everything else is drawn from it:

One look in light and dark mode alike (white paper on a black tile). Where a file name still
says "dark" (MonoDark.icns, MonoDark.ico, site/assets/icon-dark-*.png) it is kept for the
names other places use (CFBundleIconFile, build.rs, the installer, the disk image, the web
page) and holds the same picture.

  assets/icon/Mono.icon/          the Icon Composer document (open it in Icon Composer to
                                  look; edit ART here, not there). build-desktop.sh compiles
                                  it into Mono.app's Assets.car: on macOS 26+ the system draws
                                  it, also in the clear and tinted icon styles
  assets/icon/MonoDark.icns, icon-1024.png
                                  the system's drawing of it (macOS 11-25, the disk image,
                                  Windows icons)
  assets/icon/MonoDark.ico        Windows (make_ico.py), and the site's /favicon.ico
  assets/icon/mark.svg            the flat artwork for Mono's own pages (About, the welcome,
                                  What's new; src/ui/brand.rs) and the Windows installer's
                                  pictures (packaging/windows/art)
  assets/pwa/…, site/assets/…     web: 192/512, the full-bleed apple-touch, maskable and
                                  favicon-192 pictures, site/assets/favicon.svg and the
                                  favicon in index.html
  docs/icon-preview.png           1024 / 128 / 32 / 16, on light and dark
  assets/icon/alt/<name>.png, .ico, .svg
                                  Round 45: the other icons to pick (VARIANTS below; Settings →
                                  Appearance → App icon), each drawn by the system as above:
                                  512 px for the Dock (macOS), an .ico (Windows, build.rs) and
                                  a flat SVG for Mono's own pages
"""
import os, re, shutil, subprocess, sys, tempfile, json

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
PWA = os.path.join(ROOT, 'assets', 'pwa')
SITE = os.path.join(ROOT, 'site', 'assets')
DOCS = os.path.join(ROOT, 'docs')

# ---- the artwork (a 1024 canvas = the icon's tile) ----
# One look for light and dark alike: white paper on a black tile. (A white page on a white tile,
# or a dark page on a black one, can't be read; Round 44.) The page fills the tile but for a
# black frame of FRAME (72 filled it too much, 160 left it lost in black), its corners
# concentric with the tile's (radius 230).
FRAME = 112
_W = 1024 - 2 * FRAME
PAGE = dict(x0=FRAME, y0=FRAME, x1=1024 - FRAME, y1=1024 - FRAME, r=230 - FRAME,
            head=round(_W * .255), fold=round(_W * .57), tip=round(_W * .094))
# The page in Mono's own colours: the header in Mono's blue (the toolbar's + button), the next
# page blue to violet.
AURORA = [(0, '#2E8BFF'), (.35, '#1570D1'), (.62, '#5E5CE6'), (.9, '#9B6BF2')]
ART = dict(bg=('#19191C', '#0B0B0D'), fill='srgb:0.05490,0.05490,0.06275,1.00000', page=('#FFFFFF', '#EEF0F4'),
           flap=('#C3C7D0', '#FAFBFC'), head=('#4C9BFF', '#1570D1'), edge='rgba(255,255,255,.10)')
# Icon Composer gets the same artwork for its dark appearance too (said outright, so the
# system doesn't make a dark one of its own).
LOOKS = {'light': ART, 'dark': ART}


def geometry():
    p = PAGE
    x0, y0, x1, y1, r, f = p['x0'], p['y0'], p['x1'], p['y1'], p['r'], p['fold']
    p1, p2 = (x1, y1 - f), (x1 - f, y1)            # the fold cuts the corner from p1 to p2
    tip = (x1 - f + p['tip'], y1 - f + p['tip'])   # where the turned corner ends
    e = 24                                          # the colour page reaches under the fold
    return dict(
        front=(f'M {x0 + r} {y0} H {x1 - r} A {r} {r} 0 0 1 {x1} {y0 + r} V {p1[1]} L {p2[0]} {p2[1]} '
               f'H {x0 + r} A {r} {r} 0 0 1 {x0} {y1 - r} V {y0 + r} A {r} {r} 0 0 1 {x0 + r} {y0} Z'),
        header=(f'M {x0 + r} {y0} H {x1 - r} A {r} {r} 0 0 1 {x1} {y0 + r} V {y0 + p["head"]} H {x0} '
                f'V {y0 + r} A {r} {r} 0 0 1 {x0 + r} {y0} Z'),
        aurora=f'M {x1} {p1[1] - e} V {y1 - r} A {r} {r} 0 0 1 {x1 - r} {y1} H {p2[0] - e} Z',
        flap=(f'M {p1[0]} {p1[1]} Q {x1 - f * .42:.1f} {y1 - f - 6} {tip[0]} {tip[1]} '
              f'Q {x1 - f - 6} {y1 - f * .42:.1f} {p2[0]} {p2[1]} Z'),
        mid=((p1[0] + p2[0]) / 2, (p1[1] + p2[1]) / 2), tip=tip,
        glow=(x1 - f - 20, x1 + 8))


G = geometry()


def stops(pairs, var=None):
    return ''.join(f'<stop offset="{o}" stop-color="{c}"/>' for o, c in pairs)


def vgrad(i, a, b):
    return f'<linearGradient id="{i}" x1="0" y1="0" x2="0" y2="1">{stops([(0, a), (1, b)])}</linearGradient>'


def ugrad(i, x1, y1, x2, y2, pairs):
    return f'<linearGradient id="{i}" gradientUnits="userSpaceOnUse" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}">{stops(pairs)}</linearGradient>'


def svg(body, defs=''):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">'
            f'<defs>{defs}</defs>{body}</svg>')


def layers(look):
    """Icon Composer's layers, top first: (name, svg). `look`: a name in LOOKS, or a variant's
    artwork (VARIANTS)."""
    L = LOOKS[look] if isinstance(look, str) else look
    ground = (ugrad('g', 0, 0, 1024, 1024, L['bg_diag']) if 'bg_diag' in L else vgrad('g', *L['bg']))
    edge = (f'<path d="{G["front"]}" fill="none" stroke="{L["page_edge"]}" stroke-width="5"/>' if L.get('page_edge') else '')
    return [
        ('flap', svg(f'<path d="{G["flap"]}" fill="url(#f)"/>',
                     ugrad('f', *G['mid'], *G['tip'], [(0, L['flap'][0]), (1, L['flap'][1])]))),
        ('sheet', svg(f'<path d="{G["front"]}" fill="url(#p)"/>{L.get("on_page", "")}<path d="{G["header"]}" fill="url(#h)"/>{edge}{L.get("on_sheet", "")}',
                      vgrad('p', *L['page']) + vgrad('h', *L['head']) + L.get('sheet_defs', ''))),
        ('aurora', svg(f'<path d="{G["aurora"]}" fill="url(#a)"/>', ugrad('a', G['glow'][0], G['glow'][0], G['glow'][1], G['glow'][1], L.get('aurora', AURORA)))),
        ('bg', svg(f'<rect width="1024" height="1024" fill="url(#g)"/>{L.get("on_ground", "")}', ground)),
    ]


# ---- Round 45: the other icons, picked in Settings → Appearance → App icon ----
# Mono shows the one picked in the Dock and the app switcher while it runs (and, through its
# Dock tile plug-in, on the Dock while it is quit), in Mono.exe's windows and on the taskbar,
# and as the tab's icon on the web. The same page, in other dress. Finder, Launchpad and the
# Start menu keep the icon above (the app bundle and Mono.exe are signed as they are).
import random as _random


def _stars(seed, n, area, r=(1.6, 4.2), alpha=(.35, .95), keep=None):
    """n stars (round dots) in area (x0, y0, x1, y1), the same every run; keep(x, y) says
    where one may go."""
    rnd = _random.Random(seed)
    out = []
    while len(out) < n:
        x, y = rnd.uniform(area[0], area[2]), rnd.uniform(area[1], area[3])
        if keep and not keep(x, y):
            continue
        out.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{rnd.uniform(*r):.1f}" fill="#FFFFFF" fill-opacity="{rnd.uniform(*alpha):.2f}"/>')
    return ''.join(out)


def _sparkle(x, y, s, alpha=1.0):
    """A four-pointed glint, s from tip to tip."""
    h, w = s / 2, s * .09
    return (f'<path d="M {x} {y - h} Q {x + w} {y - w} {x + h} {y} Q {x + w} {y + w} {x} {y + h} '
            f'Q {x - w} {y + w} {x - h} {y} Q {x - w} {y - w} {x} {y - h} Z" fill="#FFFFFF" fill-opacity="{alpha}"/>')


def _flake(x, y, s, alpha=1.0, width=7):
    """A six-armed snowflake, s across."""
    import math
    h = s / 2
    d = []
    for k in range(6):
        a = math.pi / 3 * k - math.pi / 2
        ex, ey = x + h * math.cos(a), y + h * math.sin(a)
        d.append(f'M {x:.1f} {y:.1f} L {ex:.1f} {ey:.1f}')
        bx, by = x + h * .55 * math.cos(a), y + h * .55 * math.sin(a)
        for side in (-1, 1):
            b = a + side * math.pi / 4
            d.append(f'M {bx:.1f} {by:.1f} L {bx + h * .3 * math.cos(b):.1f} {by + h * .3 * math.sin(b):.1f}')
    return f'<path d="{" ".join(d)}" fill="none" stroke="#FFFFFF" stroke-opacity="{alpha}" stroke-width="{width}" stroke-linecap="round"/>'


def _in_frame(x, y, pad=26):
    """In the tile's black frame round the page, clear of the page and the tile's corners."""
    p = PAGE
    on_page = p['x0'] - pad < x < p['x1'] + pad and p['y0'] - pad < y < p['y1'] + pad
    return not on_page and 40 < x < 984 and 40 < y < 984 and not ((x < 150 or x > 874) and (y < 150 or y > 874))


def _snow_cap():
    """Snow settled along the top of the page: a soft drift over its edge, rounder at the
    ends, with three drips hanging into the header."""
    p = PAGE
    x0, x1, y0 = p['x0'], p['x1'], p['y0']
    base = y0 + 44                          # the drift's underside, inside the header
    crest = [-40, -54, -36, -50, -30, -46, -38]   # its top over the page edge, left to right
    n = len(crest)
    left, right = x0 + 6, x1 - 6
    xs = [left + 46 + (right - left - 92) * k / (n - 1) for k in range(n)]
    d = f'M {left} {base - 6} C {left - 4} {y0 - 6} {left + 14} {y0 + crest[0] + 8} {xs[0]:.1f} {y0 + crest[0]}'
    for k in range(1, n):
        mx = (xs[k - 1] + xs[k]) / 2
        dip = y0 + max(crest[k - 1], crest[k]) + 12
        d += (f' C {xs[k - 1] + 30:.1f} {y0 + crest[k - 1]} {mx - 20:.1f} {dip} {mx:.1f} {dip}'
              f' C {mx + 20:.1f} {dip} {xs[k] - 30:.1f} {y0 + crest[k]} {xs[k]:.1f} {y0 + crest[k]}')
    d += f' C {right - 14} {y0 + crest[-1] + 8} {right + 4} {y0 - 6} {right} {base - 6}'
    # The underside, right to left, with its drips.
    drips = [(x1 - 170, 46), (x0 + 430, 70), (x0 + 200, 38)]
    d += f' C {right - 2} {base + 2} {right - 16} {base} {right - 40} {base}'
    for dx, dl in drips:
        w = 17
        d += (f' L {dx + w + 14} {base} C {dx + w + 2} {base} {dx + w} {base + 4} {dx + w} {base + 12}'
              f' L {dx + w} {base + dl - w} A {w} {w} 0 0 1 {dx - w} {base + dl - w}'
              f' L {dx - w} {base + 12} C {dx - w} {base + 4} {dx - w - 2} {base} {dx - w - 14} {base}')
    d += f' L {left + 40} {base} C {left + 16} {base} {left + 2} {base + 2} {left} {base - 6} Z'
    return f'<path d="{d}" fill="url(#snow)"/><path d="{d}" fill="none" stroke="#B9C9EE" stroke-opacity=".35" stroke-width="3"/>'


NIGHT_PAGE = PAGE['y0'] + PAGE['head']
VARIANTS = {
    # Black: a graphite page on black, its header silver; only the next page keeps Mono's colour.
    'black': dict(bg=('#1A1A1D', '#030304'), fill='srgb:0.01176,0.01176,0.01569,1.00000',
                  page=('#2C2C31', '#17171A'), head=('#F4F5F8', '#C3C7D0'), flap=('#4A4C53', '#9EA2AC'),
                  page_edge='rgba(255,255,255,.10)'),
    # Light: the page on paper.
    'light': dict(bg=('#FFFFFF', '#E1E5EC'), fill='srgb:0.93333,0.94118,0.95686,1.00000',
                  page=('#FFFFFF', '#F8F9FB'), head=('#4C9BFF', '#1570D1'), flap=('#C3C7D0', '#F4F5F8'),
                  page_edge='rgba(25,25,28,.09)'),
    # Colour: the tile in Mono's blue to violet, the page's header and the next page black.
    'colour': dict(bg_diag=[(0, '#2E8BFF'), (.45, '#5E5CE6'), (1, '#9B6BF2')], bg=('#2E8BFF', '#9B6BF2'),
                   fill='srgb:0.36863,0.36078,0.90196,1.00000',
                   page=('#FFFFFF', '#EEF0F4'), head=('#2A2A30', '#0B0B0D'), flap=('#C3C7D0', '#FAFBFC'),
                   aurora=[(0, '#2A2A30'), (1, '#0B0B0D')]),
    # New Year: snow settled on the page, snowflakes in the night round it.
    'newyear': dict(bg=('#1A2350', '#070912'), fill='srgb:0.05490,0.07059,0.16078,1.00000',
                    page=('#FFFFFF', '#EEF0F4'), head=('#4C9BFF', '#1570D1'), flap=('#C3C7D0', '#FAFBFC'),
                    on_ground=(_flake(70, 300, 58, .9) + _flake(958, 210, 46, .75) + _flake(62, 760, 40, .6)
                               + _flake(952, 640, 62, .85) + _flake(300, 962, 44, .7) + _flake(760, 58, 40, .7)
                               + _stars(7, 26, (30, 30, 994, 994), r=(2, 5), alpha=(.3, .8), keep=_in_frame)),
                    on_sheet=_snow_cap(),
                    sheet_defs=vgrad('snow', '#FFFFFF', '#E6EEFF')),
    # Night: a dark page under the stars, a crescent moon, the header in Mono's indigo.
    'night': dict(bg=('#141633', '#040407'), fill='srgb:0.03137,0.03529,0.08627,1.00000',
                  page=('#23264A', '#13142A'), head=('#7B79F0', '#5E5CE6'), flap=('#8C90C4', '#E2E3F7'),
                  page_edge='rgba(255,255,255,.08)',
                  on_ground=_stars(11, 34, (30, 30, 994, 994), r=(1.8, 4.6), alpha=(.3, .95), keep=_in_frame)
                  + _sparkle(70, 230, 54, .95) + _sparkle(955, 820, 46, .8),
                  on_page=(_stars(3, 30, (PAGE['x0'] + 40, NIGHT_PAGE + 40, PAGE['x1'] - 40, PAGE['y1'] - 40), r=(2, 5.5), alpha=(.35, 1),
                                  keep=lambda x, y: x + y < PAGE['x1'] + PAGE['y1'] - PAGE['fold'] - 60)
                           + _sparkle(250, 720, 64, 1) + _sparkle(520, 480, 38, .85)
                           # The moon: a crescent high on the left, clear of the turning corner.
                           + f'<path d="M 330 {NIGHT_PAGE + 64} A 112 112 0 1 0 452 {NIGHT_PAGE + 230} A 92 92 0 1 1 330 {NIGHT_PAGE + 64} Z" fill="#FFF6DD"/>')),
}
# The order Settings shows them in, after Mono's own.
VARIANT_ORDER = ['black', 'light', 'colour', 'newyear', 'night']


def flat(look, scale=1.0, tile_radius=None):
    """The artwork as one SVG (bottom layer first). scale < 1 shrinks the page on its ground
    (maskable icons); tile_radius rounds the ground (favicon-192)."""
    parts = list(reversed(layers(look)))
    defs, body = '', ''
    for k, (_, s) in enumerate(parts):
        d = re.search(r'<defs>(.*?)</defs>', s, re.S).group(1)
        b = s.split('</defs>', 1)[1].replace('</svg>', '')
        d = re.sub(r'id="(\w+)"', lambda m: f'id="{m.group(1)}{k}"', d)
        b = re.sub(r'url\(#(\w+)\)', lambda m: f'url(#{m.group(1)}{k})', b)
        defs += d
        if k == 0:
            if tile_radius is not None:
                b = b.replace('<rect width="1024" height="1024"', f'<rect width="1024" height="1024" rx="{tile_radius}"')
            body += b
        else:
            body += f'<g transform="translate(512 512) scale({scale}) translate(-512 -512)">{b}</g>' if scale != 1 else b
    return svg(body, defs)


def mark():
    """assets/icon/mark.svg: the flat artwork for Mono's own pages (About, the welcome, What's
    new), with a hairline round the tile so the black tile keeps its edge on a dark panel."""
    defs = (vgrad('bm-g', *ART['bg']) + vgrad('bm-p', *ART['page']) + vgrad('bm-h', *ART['head'])
            + ugrad('bm-f', *G['mid'], *G['tip'], [(0, ART['flap'][0]), (1, ART['flap'][1])])
            + ugrad('bm-a', G['glow'][0], G['glow'][0], G['glow'][1], G['glow'][1], AURORA))
    body = (f'<rect width="1024" height="1024" rx="230" fill="url(#bm-g)"/>'
            f'<path d="{G["aurora"]}" fill="url(#bm-a)"/><path d="{G["front"]}" fill="url(#bm-p)"/>'
            f'<path d="{G["header"]}" fill="url(#bm-h)"/><path d="{G["flap"]}" fill="url(#bm-f)"/>'
            f'<rect x="3" y="3" width="1018" height="1018" rx="227" fill="none" stroke="{ART["edge"]}" stroke-width="6"/>')
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" aria-hidden="true">'
            f'<defs>{defs}</defs>{body}</svg>\n')


def variant_svg(name):
    """assets/icon/alt/<name>.svg: a variant drawn flat, as mark.svg draws Mono's own (the
    picker in Settings, and the tab's icon on the web), with the same hairline round the tile."""
    art = VARIANTS[name]
    s = flat(art, tile_radius=230)
    edge = 'rgba(25,25,28,.10)' if name == 'light' else ART['edge']
    s = s.replace('</svg>', f'<rect x="3" y="3" width="1018" height="1018" rx="227" fill="none" stroke="{edge}" stroke-width="6"/></svg>')
    # Unique ids per variant: several are inlined in one page.
    s = re.sub(r'id="(\w+)"', lambda m: f'id="ai-{name}-{m.group(1)}"', s)
    s = re.sub(r'url\(#(\w+)\)', lambda m: f'url(#ai-{name}-{m.group(1)})', s)
    s = s.replace(' width="1024" height="1024" viewBox', ' viewBox', 1).replace('<svg ', '<svg aria-hidden="true" ', 1)
    return s + '\n'


def favicon_svg():
    """Full-bleed, for tabs (site/assets/favicon.svg, and the favicon in index.html)."""
    return ("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1024 1024'><defs>"
            + ugrad('a', G['glow'][0], G['glow'][0], G['glow'][1], G['glow'][1], AURORA)
            + ugrad('f', *G['mid'], *G['tip'], [(0, ART['flap'][0]), (1, ART['flap'][1])]) +
            f"</defs><rect width='1024' height='1024' rx='224' fill='{ART['bg'][1]}'/>"
            f"<path d='{G['aurora']}' fill='url(#a)'/><path d='{G['front']}' fill='{ART['page'][0]}'/>"
            f"<path d='{G['header']}' fill='{ART['head'][1]}'/><path d='{G['flap']}' fill='url(#f)'/></svg>").replace('"', "'")


def write_icon_document(root, art=None):
    """assets/icon/Mono.icon: four groups (Icon Composer's limit), light by default with dark
    specialisations; the page casts its shadow on the ground, the turned corner on the page.
    `art`: a variant's artwork (VARIANTS) instead of Mono's own, the same in both looks."""
    looks = {'light': art, 'dark': art} if art else LOOKS
    shutil.rmtree(root, ignore_errors=True)
    os.makedirs(os.path.join(root, 'Assets'))
    for look in looks:
        for name, s in layers(looks[look]):
            open(os.path.join(root, 'Assets', f'{name}-{look}.svg'), 'w').write(s + '\n')
    groups = []
    for name, _ in layers(looks['light']):
        groups.append({
            'name': name,
            'layers': [{'name': name, 'image-name': f'{name}-light.svg', 'glass': False,
                        'image-name-specializations': [{'appearance': 'dark', 'value': f'{name}-dark.svg'}]}],
            'shadow': {'kind': 'neutral', 'opacity': 0 if name == 'bg' else .35},
            'translucency': {'enabled': False, 'value': .3},
        })
    fill = {'solid': looks['light']['fill']}
    doc = {'fill': fill, 'groups': groups, 'supported-platforms': {'squares': ['macOS']},
           'fill-specializations': [{'value': fill}, {'appearance': 'dark', 'value': {'solid': looks['dark']['fill']}}]}
    json.dump(doc, open(os.path.join(root, 'icon.json'), 'w'), indent=2)
    open(os.path.join(root, 'icon.json'), 'a').write('\n')


def run(*args, **kw):
    return subprocess.run(list(args), check=True, **kw)


def main():
    tmp = tempfile.mkdtemp(prefix='mono-icon-')
    try:
        doc = os.path.join(HERE, 'Mono.icon')
        write_icon_document(doc)
        open(os.path.join(HERE, 'mark.svg'), 'w').write(mark())

        # The system's own drawing of the icon, light and dark, at every size we need.
        car = os.path.join(tmp, 'car')
        os.makedirs(car)
        run('xcrun', 'actool', doc, '--compile', car, '--app-icon', 'Mono', '--enable-on-demand-resources', 'NO',
            '--development-region', 'en', '--target-device', 'mac', '--platform', 'macosx',
            '--minimum-deployment-target', '11.0', '--output-partial-info-plist', os.path.join(tmp, 'partial.plist'),
            stdout=subprocess.DEVNULL)
        renderer = os.path.join(tmp, 'render')
        run('xcrun', 'swiftc', '-O', os.path.join(HERE, 'render.swift'), '-o', renderer, stderr=subprocess.DEVNULL)
        out = os.path.join(tmp, 'png')
        os.makedirs(out)
        run(renderer, 'car', os.path.join(car, 'Assets.car'), 'Mono', out, *map(str, (16, 32, 64, 128, 192, 256, 512, 1024)))
        png = lambda look, size: os.path.join(out, f'{look}-{size}.png')

        shutil.copy(png('light', 1024), os.path.join(HERE, 'icon-1024.png'))
        iconset = os.path.join(tmp, 'MonoDark.iconset')
        os.makedirs(iconset)
        for s in (16, 32, 128, 256, 512):
            shutil.copy(png('light', s), os.path.join(iconset, f'icon_{s}x{s}.png'))
            shutil.copy(png('light', s * 2), os.path.join(iconset, f'icon_{s}x{s}@2x.png'))
        run('iconutil', '-c', 'icns', iconset, '-o', os.path.join(HERE, 'MonoDark.icns'))

        # Web: the system-drawn tile (with its margin and shadow) where a page shows the icon,
        # the flat full-bleed artwork where the platform rounds it itself.
        def flat_png(svg_text, size, path):
            src = os.path.join(tmp, 'flat.svg')
            open(src, 'w').write(svg_text)
            run(renderer, 'svg', src, str(size), path)

        shutil.copy(png('light', 192), os.path.join(PWA, 'icon-192.png'))
        shutil.copy(png('light', 512), os.path.join(PWA, 'icon-512.png'))
        flat_png(flat('light'), 180, os.path.join(PWA, 'apple-touch-icon.png'))
        flat_png(flat('light', scale=.86), 512, os.path.join(PWA, 'icon-maskable-512.png'))
        flat_png(flat('light', tile_radius=230), 192, os.path.join(PWA, 'favicon-192.png'))
        for look, suffix in (('light', ''), ('dark', '-dark')):
            for s in (192, 512):
                shutil.copy(png(look, s), os.path.join(SITE, f'icon{suffix}-{s}.png'))
        shutil.copy(png('light', 1024), os.path.join(SITE, 'icon-1024.png'))
        for f in ('apple-touch-icon.png', 'favicon-192.png'):
            shutil.copy(os.path.join(PWA, f), os.path.join(SITE, f))

        fav = favicon_svg()
        open(os.path.join(SITE, 'favicon.svg'), 'w').write(fav + '\n')
        index = os.path.join(ROOT, 'index.html')
        html = open(index).read()
        uri = 'data:image/svg+xml,' + fav.replace('%', '%25').replace('#', '%23').replace('<', '%3C').replace('>', '%3E').replace('"', '%22')
        html, n = re.subn(r'(<link rel="icon" href=")data:image/svg\+xml,[^"]*(" />)', lambda m: m.group(1) + uri + m.group(2), html)
        if n != 1:
            sys.exit('index.html: the SVG favicon <link> was not found')
        open(index, 'w').write(html)

        run(renderer, 'preview', os.path.join(DOCS, 'icon-preview.png'), out)
        run(sys.executable, os.path.join(HERE, 'make_ico.py'))

        # Round 45 — the other icons: each drawn by the system as Mono's own is (512 px: the
        # Dock's largest), for Windows as an .ico, and flat for Mono's own pages.
        import make_ico
        alt = os.path.join(HERE, 'alt')
        shutil.rmtree(alt, ignore_errors=True)
        os.makedirs(alt)
        for name in VARIANT_ORDER:
            # (actool names the icon after its document: each variant's is a Mono.icon too.)
            vdoc = os.path.join(tmp, f'doc-{name}', 'Mono.icon')
            write_icon_document(vdoc, VARIANTS[name])
            vcar = os.path.join(tmp, f'car-{name}')
            os.makedirs(vcar)
            run('xcrun', 'actool', vdoc, '--compile', vcar, '--app-icon', 'Mono', '--enable-on-demand-resources', 'NO',
                '--development-region', 'en', '--target-device', 'mac', '--platform', 'macosx',
                '--minimum-deployment-target', '11.0', '--output-partial-info-plist', os.path.join(tmp, f'{name}.plist'),
                stdout=subprocess.DEVNULL)
            vout = os.path.join(tmp, f'png-{name}')
            os.makedirs(vout)
            run(renderer, 'car', os.path.join(vcar, 'Assets.car'), 'Mono', vout, '16', '32', '512', '1024')
            shutil.copy(os.path.join(vout, 'light-512.png'), os.path.join(alt, f'{name}.png'))
            make_ico.build({16: os.path.join(vout, 'light-16.png'), 32: os.path.join(vout, 'light-32.png')},
                           os.path.join(vout, 'light-1024.png'), os.path.join(alt, f'{name}.ico'))
            open(os.path.join(alt, f'{name}.svg'), 'w').write(variant_svg(name))
        # The site's /favicon.ico (crawlers and favicon services ask for it): the app's own icon.
        shutil.copy(os.path.join(HERE, 'MonoDark.ico'), os.path.join(ROOT, 'site', 'favicon.ico'))
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
    print('icons ok')


if __name__ == '__main__':
    main()
