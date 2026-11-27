# Palette source of truth -> CSS. Slots 0-5 = the six built-in calendars, 6-11 extra colours.
import sys, re
SLOTS = 12
import math
def _oklch(L, C, h):
    """OKLCH → #RRGGBB, lowering chroma until the colour fits in sRGB."""
    while True:
        a_, b_ = C*math.cos(math.radians(h)), C*math.sin(math.radians(h))
        l=(L+0.3963377774*a_+0.2158037573*b_)**3; m=(L-0.1055613458*a_-0.0638541728*b_)**3; s_=(L-0.0894841775*a_-1.2914855480*b_)**3
        lin_=(4.0767416621*l-3.3077115913*m+0.2309699292*s_, -1.2684380046*l+2.6097574011*m-0.3413193965*s_, -0.0041960863*l-0.7034186147*m+1.7076147010*s_)
        if all(-1e-4<=c<=1+1e-4 for c in lin_) or C<=0.001:
            enc=lambda c: 12.92*c if c<=0.0031308 else 1.055*c**(1/2.4)-0.055
            return '#'+''.join(f'{round(min(1,max(0,enc(max(0,c))))*255):02X}' for c in lin_)
        C-=0.002

# Calendar hues for the 12 slots (OKLCH hue°, relative chroma): blue, green, indigo, orange,
# pink, grey, sky, yellow, brown, mint, red, purple. Same lightness for all, so no colour
# shouts louder than another, and 15–25% less chroma than Apple's system colours (no neon).
HUES=[(255,1.0),(150,.9),(282,.95),(58,1.0),(8,.95),(260,.06),(228,.9),(92,.9),(62,.45),(182,.8),(27,1.0),(318,.9)]
def calm_set(bar_L, bar_C, txt_L, txt_C):
    return [(_oklch(bar_L, bar_C*k, h), _oklch(txt_L, txt_C*max(k,.3) if k>.1 else .012, h)) for h,k in HUES]

# Wood's slots: the same twelve families, nudged warm — slate blue, moss, plum, amber, rose,
# warm grey, teal, gold, walnut, sage, brick, mauve.
WOOD_HUES=[(242,.85),(132,.85),(300,.8),(62,1.0),(14,.85),(70,.08),(200,.85),(92,.9),(52,.5),(168,.7),(33,1.0),(335,.75)]
def wood_set(bar_L, bar_C, txt_L, txt_C):
    return [(_oklch(bar_L, bar_C*k, h), _oklch(txt_L, txt_C*max(k,.3) if k>.1 else .014, h)) for h,k in WOOD_HUES]

# blobs: the three glow lights at Intensity 100 % (Settings → Customization). The slider scales
# their alpha on a curve (≈ 0.07× at 20 %, 2× at 150 %, see ui::backdrop::glow_strength), so
# they must be visible on their own: in dark a soft white light; in light a white bloom at the
# top left and a faint shadow bottom right (white alone barely shows on a near-white sheet).
P = {
 # Glass — the Mac look: neutral greys in two steps (the calendar sheet lighter than the
 # frame), Apple-like hues tamed, a red "today" and blue buttons like Calendar.app.
 'glass': dict(
  d=dict(bg='#1A1A1C',grid='#202022',fg='227, 227, 230',ink='255, 255, 255',glass='rgba(36, 36, 38, .6)',accent=_oklch(.66,.17,27),onacc='#fff',now=_oklch(.66,.17,27),primary=_oklch(.66,.14,255),onprim='#fff',a='22%',base='#29292C',
    blobs=['rgba(255, 255, 255, .16)','rgba(255, 240, 225, .12)','rgba(255, 255, 255, .09)'],
    c=calm_set(.72,.125,.87,.06)),
  l=dict(bg='#E4E4E6',grid='#F0F0F1',fg='36, 36, 38',ink='0, 0, 0',glass='rgba(238, 238, 240, .7)',accent=_oklch(.59,.19,27),onacc='#fff',now=_oklch(.59,.19,27),primary=_oklch(.55,.17,255),onprim='#fff',a='16%',base='#F0F0F1',
    blobs=['rgba(255, 255, 255, .85)','rgba(40, 40, 60, .11)','rgba(40, 40, 60, .07)'],
    c=calm_set(.61,.15,.42,.10))),
 # Graphite — strictly monochrome; only the "now" line keeps a muted red.
 'graphite': dict(
  d=dict(bg='#19191A',grid='#1F1F20',fg='226, 226, 227',ink='255, 255, 255',glass='rgba(34, 34, 35, .6)',accent='#E2E2E3',onacc='#19191A',now=_oklch(.64,.13,27),primary='#E2E2E3',onprim='#19191A',a='14%',base='#29292A',
    blobs=['rgba(255, 255, 255, .15)','rgba(255, 255, 255, .11)','rgba(255, 255, 255, .08)'],
    c=[('#E2E2E3','#EDEDEE'),('#9C9CA0','#DCDCDF'),('#C2C2C6','#E6E6E8'),('#78787C','#D3D3D6'),('#5C5C60','#C9C9CC'),('#48484C','#B9B9BD'),
       ('#D2D2D5','#EAEAEC'),('#ADADB1','#E0E0E2'),('#8A8A8E','#D6D6D9'),('#B8B8BC','#E3E3E5'),('#68686C','#CECED1'),('#535357','#C4C4C8')]),
  l=dict(bg='#E3E3E3',grid='#EFEFEF',fg='34, 34, 35',ink='0, 0, 0',glass='rgba(236, 236, 236, .7)',accent='#2C2C2E',onacc='#EFEFEF',now=_oklch(.56,.16,27),primary='#2C2C2E',onprim='#EFEFEF',a='11%',base='#EFEFEF',
    blobs=['rgba(255, 255, 255, .85)','rgba(0, 0, 0, .10)','rgba(0, 0, 0, .06)'],
    c=[('#2C2C2E','#1F1F20'),('#6B6B70','#363639'),('#48484B','#2C2C2E'),('#8A8A8F','#424245'),('#A3A3A8','#4C4C50'),('#B9B9BD','#55555A'),
       ('#3A3A3C','#252527'),('#79797D','#3D3D40'),('#57575B','#313134'),('#98989D','#47474B'),('#626266','#353538'),('#AEAEB3','#505054')])),
 # Vivid — Google-Calendar-style solid blocks on Google's neutral greys (not Gemini's
 # blue-black): its classic event colours in light, desaturated brighter tones in dark.
 'vivid': dict(
  d=dict(bg='#1A1A1B',grid='#1F1F1F',fg='227, 227, 227',ink='255, 255, 255',glass='rgba(36, 36, 37, .6)',accent='#8AB4F8',onacc='#1F1F1F',now='#F28B82',primary='#8AB4F8',onprim='#1F1F1F',a='86%',base='#1F1F1F',
    blobs=['rgba(255, 255, 255, .15)','rgba(255, 255, 255, .11)','rgba(255, 255, 255, .08)'],
    c=[(_oklch(.78,.095,h),'#1F1F1F') for h,_ in [(245,0),(160,0),(300,0),(45,0),(15,0),(260,0),(215,0),(88,0),(55,0),(150,0),(25,0),(275,0)]][:5]
      +[('#B9BCC1','#1F1F1F')]
      +[(_oklch(.78,.095,h),'#1F1F1F') for h in (215,88,55,150,25,275)]),
  l=dict(bg='#E3E5E8',grid='#F1F2F4',fg='31, 31, 31',ink='0, 0, 0',glass='rgba(236, 238, 241, .7)',accent='#1A73E8',onacc='#fff',now='#D93025',primary='#1A73E8',onprim='#fff',a='100%',base='#F1F2F4',
    blobs=['rgba(255, 255, 255, .85)','rgba(30, 40, 70, .10)','rgba(30, 40, 70, .06)'],
    # Peacock, Sage-dark, Grape, Tangerine, Flamingo-dark, Graphite, Peacock-dark, Banana (dark text),
    # brown, Basil, Tomato, Blueberry.
    c=[('#1A73E8','#FFFFFF'),('#188038','#FFFFFF'),('#8E24AA','#FFFFFF'),('#C8500E','#FFFFFF'),('#C4405A','#FFFFFF'),('#5F6368','#FFFFFF'),
       ('#0277BD','#FFFFFF'),('#F2B824','#2B2200'),('#795548','#FFFFFF'),('#0B8043','#FFFFFF'),('#C5221F','#FFFFFF'),('#3F51B5','#FFFFFF')])),
 # Paper — a real paper planner: cream sheet, ink and pencil colours (no glass, no glow),
 # serif headings and a faint paper grain (see the paper block in style.css). Dark = kraft
 # paper with chalk.
 'paper': dict(
  d=dict(bg='#211E1A',grid='#28241F',fg='232, 224, 210',ink='240, 228, 208',glass='rgba(40, 36, 31, .96)',accent='#CF8B6E',onacc='#211E1A',now='#D07A66',primary='#E8E0D2',onprim='#211E1A',a='15%',base='#2F2A24',
    blobs=['rgba(0, 0, 0, 0)','rgba(0, 0, 0, 0)','rgba(0, 0, 0, 0)'],
    c=[('#93A6C4','#C3CFE0'),('#9DB394','#C8D6C1'),('#ADA0C4','#D3CBE0'),('#CC977F','#E6C3B3'),('#CDB27A','#E5D5AE'),('#A79F92','#D3CDC2'),
       ('#88B0AB','#BCD4D0'),('#C49AA8','#E0C7CF'),('#B89C82','#DAC8B6'),('#AAB283','#D1D6B8'),('#C98A7E','#E4BCB4'),('#9EA1C6','#CACCE2')]),
  l=dict(bg='#E7DFD1',grid='#F2ECE1',fg='47, 42, 36',ink='60, 48, 34',glass='rgba(236, 228, 214, .96)',accent='#A6503A',onacc='#F7F2E8',now='#A6503A',primary='#3B342C',onprim='#F2ECE1',a='13%',base='#F2ECE1',
    blobs=['rgba(0, 0, 0, 0)','rgba(0, 0, 0, 0)','rgba(0, 0, 0, 0)'],
    c=[('#3F5D8C','#2C4166'),('#5D7A51','#3D5434'),('#6D5285','#4B375E'),('#A65A3C','#783B24'),('#A6822C','#684F14'),('#7A7268','#4E4842'),
       ('#2F6F6C','#1F4D4B'),('#97546A','#6A3647'),('#7B5B40','#553D2A'),('#6E7836','#4A5122'),('#A23F33','#742A21'),('#4E5488','#353A62')])),
 # Aurora — the one expressive palette: deep night-blue with soft northern-light glows.
 'aurora': dict(
  d=dict(bg='#0E0F17',grid='#13141E',fg='232, 234, 248',ink='232, 234, 255',glass='rgba(22, 24, 38, .52)',accent='#8B8CFF',onacc='#0E0F17',now='#FB7185',primary='#8B8CFF',onprim='#0E0F17',a='22%',base='#1A1C2A',
    blobs=['rgba(99, 102, 241, .22)','rgba(20, 184, 166, .13)','rgba(236, 72, 153, .12)'],
    c=[('#818CF8','#C7CCFF'),('#2DD4BF','#A7F3E7'),('#C084FC','#E7CCFF'),('#FBBF24','#FDE3A0'),('#FB7185','#FFC4CD'),('#94A3B8','#D3DAE4'),
       ('#38BDF8','#B3E5FC'),('#A3E635','#DDF5A8'),('#F472B6','#FBCFE8'),('#34D399','#B4F1D9'),('#F87171','#FECACA'),('#E879F9','#F5D0FE')]),
  l=dict(bg='#E3E5F0',grid='#EEEFF7',fg='22, 23, 44',ink='20, 21, 43',glass='rgba(234, 236, 246, .6)',accent='#5B5BF0',onacc='#fff',now='#E11D48',primary='#5B5BF0',onprim='#fff',a='16%',base='#EEEFF7',
    blobs=['rgba(99, 102, 241, .13)','rgba(20, 184, 166, .09)','rgba(236, 72, 153, .08)'],
    c=[('#4F46E5','#3730A3'),('#0D9488','#0B6A62'),('#9333EA','#6B21A8'),('#D97706','#8A3C0C'),('#E11D48','#9F1239'),('#64748B','#3F4A5A'),
       ('#0284C7','#075985'),('#65A30D','#3F6212'),('#DB2777','#9D174D'),('#059669','#065F46'),('#DC2626','#991B1B'),('#C026D3','#86198F')])),

 # Wood — a walnut desk under warm light: espresso-brown frame, honey-tinted liquid glass,
 # olive-gold and amber glows with a hint of cool teal, cream text. Light = pale oak / maple
 # with a honey bloom. Calendar colours lean warm but keep their own hue families.
 'wood': dict(
  d=dict(bg=_oklch(.205,.021,58),grid=_oklch(.228,.022,60),fg='240, 230, 212',ink='255, 245, 226',glass='rgba(52, 38, 28, .55)',accent=_oklch(.79,.12,80),onacc=_oklch(.205,.021,58),now=_oklch(.70,.15,42),primary=_oklch(.77,.11,74),onprim=_oklch(.205,.021,58),a='24%',base=_oklch(.275,.03,60),
    blobs=['rgba(196, 164, 72, .27)','rgba(226, 128, 46, .19)','rgba(44, 122, 120, .16)'],
    c=wood_set(.735,.11,.885,.055)),
  l=dict(bg=_oklch(.905,.03,78),grid=_oklch(.953,.02,82),fg='60, 43, 28',ink='46, 29, 14',glass='rgba(244, 235, 219, .68)',accent=_oklch(.57,.13,62),onacc='#fff',now=_oklch(.56,.17,38),primary=_oklch(.50,.10,58),onprim='#fff',a='17%',base=_oklch(.953,.02,82),
    blobs=['rgba(255, 236, 198, .85)','rgba(206, 142, 56, .16)','rgba(48, 92, 84, .08)'],
    c=wood_set(.60,.14,.40,.095))),
}
def hx(h):
    h=h.lstrip('#'); 
    if len(h)==3: h=''.join(c*2 for c in h)
    return tuple(int(h[i:i+2],16)/255 for i in (0,2,4))
def lin(c): return c/12.92 if c<=0.03928 else ((c+0.055)/1.055)**2.4
def L(rgb): r,g,b=map(lin,rgb); return 0.2126*r+0.7152*g+0.0722*b
def cr(a,b): la,lb=L(a),L(b); return (max(la,lb)+0.05)/(min(la,lb)+0.05)
def _ok(rgb):
    r,g,b=map(lin,rgb)
    l=(0.4122214708*r+0.5363325363*g+0.0514459929*b)**(1/3); m=(0.2119034982*r+0.6806995451*g+0.1073969566*b)**(1/3); s_=(0.0883024619*r+0.2817188376*g+0.6299787005*b)**(1/3)
    return (0.2104542553*l+0.7936177850*m-0.0040720468*s_, 1.9779984951*l-2.4285922050*m+0.4505937099*s_, 0.0259040371*l+0.7827717662*m-0.8086757660*s_)
def _rgb(lab):
    L_,a,b=lab
    l=(L_+0.3963377774*a+0.2158037573*b)**3; m=(L_-0.1055613458*a-0.0638541728*b)**3; s_=(L_-0.0894841775*a-1.2914855480*b)**3
    lin_=(4.0767416621*l-3.3077115913*m+0.2309699292*s_, -1.2684380046*l+2.6097574011*m-0.3413193965*s_, -0.0041960863*l-0.7034186147*m+1.7076147010*s_)
    enc=lambda c: 12.92*c if c<=0.0031308 else 1.055*c**(1/2.4)-0.055
    return tuple(min(1,max(0,enc(max(0,c)))) for c in lin_)
def mix(c,bg,a):
    """Like CSS color-mix(in oklab, c a, bg)."""
    x,y=_ok(c),_ok(bg)
    return _rgb(tuple(x[i]*a+y[i]*(1-a) for i in range(3)))
def check():
    bad=0
    for n,p in P.items():
        for m in 'dl':
            v=p[m]; bg=hx(v.get('base',v['bg'])); a=float(v['a'].rstrip('%'))/100
            assert len(v['c'])==SLOTS,(n,m)
            for i,(c,t) in enumerate(v['c']):
                r=cr(hx(t),mix(hx(c),bg,a))
                if r<4.5: bad+=1; print(f'{n} {m} slot{i} {c}/{t}: {r:.2f}')
    print('contrast failures:',bad)
def css():
    out=['/* ---------- Palettes ----------\n   Generated from palettes.py (scratch). Each palette defines raw values for both\n   appearances (suffix -d / -l): 12 calendar colour slots (bar + text tone) and UI accents.\n   The blocks below pick the active set; any element with data-palette + .pal-scope\n   (settings previews) gets its own palette. */']
    for name,p in P.items():
        sel=':root,\n[data-palette="glass"]' if name=='glass' else f'[data-palette="{name}"]'
        L_=[]
        for m in 'dl':
            v=p[m]
            L_+=[f'  --p-bg-{m}: {v["bg"]};',f'  --p-fg-{m}: {v["fg"]};',f'  --p-ink-{m}: {v["ink"]};',f'  --p-glass-{m}: {v["glass"]};',
                 f'  --p-accent-{m}: {v["accent"]};',f'  --p-on-accent-{m}: {v["onacc"]};',f'  --p-now-{m}: {v["now"]};',
                 f'  --p-primary-{m}: {v["primary"]};',f'  --p-on-primary-{m}: {v["onprim"]};',f'  --p-ev-a-{m}: {v["a"]};',
                 f'  --p-ev-base-{m}: {v.get("base", v["bg"])};',f'  --p-grid-{m}: {v.get("grid", v["bg"])};']
            L_+=[f'  --p-blob{i+1}-{m}: {b};' for i,b in enumerate(v['blobs'])]
            L_+=[f'  --p-{i}-{m}: {c}; --p-{i}-t-{m}: {t};' for i,(c,t) in enumerate(v['c'])]
        out.append(sel+' {\n'+'\n'.join(L_)+'\n}')
    def pick(m,ind='  '):
        X=[f'--ink: var(--p-ink-{m});',f'--bg: var(--p-bg-{m});',f'--fg-rgb: var(--p-fg-{m});',f'--fg: rgb(var(--p-fg-{m}));',
           f'--fg-2: rgba(var(--p-fg-{m}), {".72" if m=="d" else ".70"});',f'--fg-3: rgba(var(--p-fg-{m}), {".52" if m=="d" else ".56"});',f'--fg-4: rgba(var(--p-fg-{m}), {".30" if m=="d" else ".32"});',
           f'--glass-tint: var(--p-glass-{m});',f'--accent: var(--p-accent-{m});',f'--on-accent: var(--p-on-accent-{m});',f'--now: var(--p-now-{m});',
           f'--primary: var(--p-primary-{m});',f'--on-primary: var(--p-on-primary-{m});',f'--ev-a: var(--p-ev-a-{m});',f'--ev-base: var(--p-ev-base-{m});',f'--grid-bg: var(--p-grid-{m});',
           f'--blob1: var(--p-blob1-{m}); --blob2: var(--p-blob2-{m}); --blob3: var(--p-blob3-{m});']
        X+=[f'--c-{i}: var(--p-{i}-{m}); --t-{i}: var(--p-{i}-t-{m});' for i in range(SLOTS)]
        return '\n'.join(ind+x for x in X)
    out.append('/* Active palette values — dark (default) */\n:root,\n:root .pal-scope {\n'+pick('d')+'\n}')
    out.append(':root[data-theme="light"],\n:root[data-theme="light"] .pal-scope {\n'+pick('l')+'\n}')
    out.append('@media (prefers-color-scheme: light) {\n  :root[data-theme="system"],\n  :root[data-theme="system"] .pal-scope {\n'+pick('l','    ')+'\n  }\n}')
    out.append('/* Calendar colour slots */\n'+'\n'.join(f'.cc-{i} {{ --c: var(--c-{i}); --ct: var(--t-{i}); }}' for i in range(SLOTS)))
    return '\n\n'.join(out)+'\n\n'
if sys.argv[1]=='check': check()
else:
    p=sys.argv[2]; s=open(p).read()
    a=s.index('/* ---------- Palettes ----------'); b=s.index('/* ---------- Dark (default) ---------- */')
    s=s[:a]+css()+s[b:]; open(p,'w').write(s); print('written')
