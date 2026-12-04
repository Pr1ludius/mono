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
    """Icon Composer's layers, top first: (name, svg)."""
    L = LOOKS[look]
    return [
        ('flap', svg(f'<path d="{G["flap"]}" fill="url(#f)"/>',
                     ugrad('f', *G['mid'], *G['tip'], [(0, L['flap'][0]), (1, L['flap'][1])]))),
        ('sheet', svg(f'<path d="{G["front"]}" fill="url(#p)"/><path d="{G["header"]}" fill="url(#h)"/>',
                      vgrad('p', *L['page']) + vgrad('h', *L['head']))),
        ('aurora', svg(f'<path d="{G["aurora"]}" fill="url(#a)"/>', ugrad('a', G['glow'][0], G['glow'][0], G['glow'][1], G['glow'][1], AURORA))),
        ('bg', svg('<rect width="1024" height="1024" fill="url(#g)"/>', vgrad('g', *L['bg']))),
    ]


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


def favicon_svg():
    """Full-bleed, for tabs (site/assets/favicon.svg, and the favicon in index.html)."""
    return ("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1024 1024'><defs>"
            + ugrad('a', G['glow'][0], G['glow'][0], G['glow'][1], G['glow'][1], AURORA)
            + ugrad('f', *G['mid'], *G['tip'], [(0, ART['flap'][0]), (1, ART['flap'][1])]) +
            f"</defs><rect width='1024' height='1024' rx='224' fill='{ART['bg'][1]}'/>"
            f"<path d='{G['aurora']}' fill='url(#a)'/><path d='{G['front']}' fill='{ART['page'][0]}'/>"
            f"<path d='{G['header']}' fill='{ART['head'][1]}'/><path d='{G['flap']}' fill='url(#f)'/></svg>").replace('"', "'")


def write_icon_document(root):
    """assets/icon/Mono.icon: four groups (Icon Composer's limit), light by default with dark
    specialisations; the page casts its shadow on the ground, the turned corner on the page."""
    shutil.rmtree(root, ignore_errors=True)
    os.makedirs(os.path.join(root, 'Assets'))
    for look in LOOKS:
        for name, s in layers(look):
            open(os.path.join(root, 'Assets', f'{name}-{look}.svg'), 'w').write(s + '\n')
    groups = []
    for name, _ in layers('light'):
        groups.append({
            'name': name,
            'layers': [{'name': name, 'image-name': f'{name}-light.svg', 'glass': False,
                        'image-name-specializations': [{'appearance': 'dark', 'value': f'{name}-dark.svg'}]}],
            'shadow': {'kind': 'neutral', 'opacity': 0 if name == 'bg' else .35},
            'translucency': {'enabled': False, 'value': .3},
        })
    fill = {'solid': LOOKS['light']['fill']}
    doc = {'fill': fill, 'groups': groups, 'supported-platforms': {'squares': ['macOS']},
           'fill-specializations': [{'value': fill}, {'appearance': 'dark', 'value': {'solid': LOOKS['dark']['fill']}}]}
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
        # The site's /favicon.ico (crawlers and favicon services ask for it): the app's own icon.
        shutil.copy(os.path.join(HERE, 'MonoDark.ico'), os.path.join(ROOT, 'site', 'favicon.ico'))
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
    print('icons ok')


if __name__ == '__main__':
    main()
