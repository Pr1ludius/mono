// Mono's living effects (Settings → Effects, see effects.rs): water on the glass, black ink
// smoke, a storm (Round 45: clouds lit by lightning, rain), snow (Round 44), a starry sky and
// noir (Round 45). Installed once per page as window.__monoFx.
//
// Two canvases, neither takes clicks:
//  - the field (WebGL at about a third of the resolution, scaled up) sits inside .backdrop,
//    under the glass, which blurs it like the rest of the background. Nothing is added to an
//    ancestor of a glass panel, so their backdrop blur keeps working;
//  - the top canvas (2D) lies over the app: what lives along each panel's rounded border
//    (a film of water and drops on the glass, pooled ink, sparks), and the small bursts where
//    you press a button. A panel over another (a sheet, a menu) hides the effects of the one
//    below it.
// Energy: about 30 frames a second (60 for the first moments of a burst; the slow smoke field
// redraws at 15); nothing at all while the window is hidden or not in front (html.idle), nor
// after three minutes without input (html.untouched: they ease to a stop, see `napAt`). Off
// in Battery saver (html.low-power) and with "Reduce motion". The pixel ratio is capped.
// Quality (Settings → Effects): Best is all of the above; Balanced draws at pixel ratio 1, the
// field at about 15 frames a second and fewer particles; Saver about 20 frames a second and a
// few particles. Auto: Best while plugged in, Balanced on battery (html.on-battery: set by the
// desktop apps, or from the browser's battery API here).
(function () {
  if (window.__monoFx) return;
  const root = document.documentElement;
  const reduce = window.matchMedia ? matchMedia('(prefers-reduced-motion: reduce)') : null;
  const TAU = Math.PI * 2;
  const rnd = (a, b) => a + Math.random() * (b - a);
  const clamp = (x, a, b) => (x < a ? a : x > b ? b : x);
  const hex = (h) => {
    const m = /^#?([0-9a-f]{6})$/i.exec(h || '');
    if (!m) return null;
    const n = parseInt(m[1], 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  };
  const mix = (a, b, k) => [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k];
  const rgba = (c, a) => `rgba(${c[0] | 0},${c[1] | 0},${c[2] | 0},${clamp(a, 0, 1).toFixed(3)})`;
  const WHITE = [255, 255, 255], BLACK = [0, 0, 0];
  // Where the light comes from (up, a little to the left): drops, ripples and the water's
  // edge are lit from here.
  const LX = -0.42, LY = -0.907;

  let cfg = {
    kind: 'off', strength: 100, speed: 100, size: 100, density: 100, colour: '#7fc8dc', edges: true, back: true, clicks: false, flash: true,
    click_size: 70, click_any: false, back_strength: 100, edge_width: 100, rain: 100, smoke: 100, tendrils: 100, flash_rate: 100, wind: 100, garland: false,
    drift: 100, drift_rate: 100, lumps: 100, frost: 100, icicles: false, spill: true, blink: true, warm: false, sound: false, volume: 100, quality: 'auto',
    flash_power: 100, far_flash: true,
    twinkle: 100, front: true, milky: true, aurora: false, meteors: true, shower: false, grain: 100, vignette: 100, film: false, headlights: true, wet: false,
  };
  let kind = 'off';
  // dens: the particles actually drawn (the slider × the quality's share); dens0: the slider.
  // click: a burst's reach; back: the field's share of the strength; edge: how far the edge
  // effects reach; rain, smoke, tend, fl: Water's drops, the smoke's density, the tendrils'
  // reach, the storm's lightning rate (fp: how bright, Round 45); wind: how hard it blows the
  // snow (the storm's rain and clouds); dh, dr, lump, frost:
  // the snow's drifts (depth, how fast they build, how lumpy) and its frost; vol: its sound's
  // volume. 1 = as designed. Round 45: tw, how much the stars twinkle; grain and vig, noir's film
  // grain and vignette.
  let K = { str: 1, spd: 1, size: 1, dens: 1, dens0: 1, click: 0.7, back: 1, edge: 1, rain: 1, smoke: 1, tend: 1, fl: 1, fp: 1, wind: 1, dh: 1, dr: 1, lump: 1, frost: 1, vol: 1, tw: 1, grain: 1, vig: 1 };

  // ---- quality ----
  // dpr: the top canvas's pixel ratio at most; frame / burst: the shortest gap between frames
  // (ms), calm and while a burst is young; field: between redraws of the field (0: every frame;
  // the smoke always rests 60); px: the field's pixel budget; parts: the share of particles.
  const LEVELS = {
    best: { dpr: 1.5, frame: 30, burst: 14, field: 0, px: 200000, parts: 1 },
    balanced: { dpr: 1, frame: 30, burst: 14, field: 64, px: 160000, parts: 0.6 },
    saver: { dpr: 1, frame: 48, burst: 48, field: 96, px: 110000, parts: 0.3 },
  };
  let Q = 'best', QL = LEVELS.best;
  const onBattery = () => root.classList.contains('on-battery');
  // Which level to draw at now; true if it changed (the canvases are then sized again).
  function applyQuality() {
    const q = LEVELS[cfg.quality] ? cfg.quality : onBattery() ? 'balanced' : 'best';
    K.dens = K.dens0 * LEVELS[q].parts;
    if (q === Q) return false;
    Q = q; QL = LEVELS[q];
    if (W && resize()) redrawNow();
    return true;
  }
  // Plugged in or on battery: the desktop apps tell (power()); in a browser, its battery API
  // (where there is one; without it, plugged in).
  let nativePower = false;
  const setBattery = (b) => { if (onBattery() !== !!b) root.classList.toggle('on-battery', !!b); };
  try {
    if (navigator.getBattery) {
      navigator.getBattery().then((bt) => {
        const u = () => { if (!nativePower) setBattery(!bt.charging); };
        u();
        bt.addEventListener('chargingchange', u);
      }, () => {});
    }
  } catch (e) {}
  let tint = [127, 200, 220];
  let dark = true;
  let raf = 0, last = 0, T = 0, rt = 0;
  let W = 0, H = 0, dpr = 1;

  // ---- canvases ----
  const top = document.createElement('canvas');
  top.className = 'fx-top';
  top.setAttribute('aria-hidden', 'true');
  // (Round 24: `ctx` is the effects' layer instead while the sidebar slides; see the loop.)
  let ctx = top.getContext('2d');
  const field = document.createElement('canvas');
  field.className = 'fx-field';
  field.setAttribute('aria-hidden', 'true');
  let gl = null, prog = null, U = {}, f2d = null, glTried = false;

  const mount = () => {
    if (!top.isConnected) document.body.appendChild(top);
    const bd = document.querySelector('.backdrop');
    if (bd && field.parentNode !== bd) bd.insertBefore(field, bd.querySelector('.grain'));
  };

  // Round 39 — sizing a canvas clears it: only when its size really changes (a phone's browser
  // tells of a resize for its toolbars too), and then both are drawn again at once, in the same
  // frame, so the window never shows them empty for a frame.
  const resize = () => {
    const w = innerWidth, h = innerHeight, d = Math.min(window.devicePixelRatio || 1, QL.dpr);
    const k = Math.min(0.34, Math.sqrt(QL.px / Math.max(1, w * h)));
    const tw = Math.max(1, Math.round(w * d)), th = Math.max(1, Math.round(h * d));
    const fw = Math.max(2, Math.round(w * k)), fh = Math.max(2, Math.round(h * k));
    W = w; H = h; dpr = d;
    if (top.width === tw && top.height === th && field.width === fw && field.height === fh) return false;
    top.width = tw;
    top.height = th;
    // The field is soft: a third of the size (at most ~200k pixels) is plenty.
    field.width = fw;
    field.height = fh;
    if (gl) gl.viewport(0, 0, field.width, field.height);
    fieldAt = 0;
    endXf();
    return true;
  };
  let resizeQueued = false;
  addEventListener('resize', () => {
    if (resizeQueued) return;
    resizeQueued = true;
    requestAnimationFrame(() => { resizeQueued = false; refreshAt = 0; if (resize()) redrawNow(); });
  });

  // ---- the field shader ----
  const VS = 'attribute vec2 p;varying vec2 v;void main(){v=p*.5+.5;gl_Position=vec4(p,0.,1.);}';
  const FS = `
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying vec2 v;
uniform vec2 uRes;
uniform float uTime, uMode, uStr, uSize, uDark, uCell, uDens, uWind;
uniform vec3 uTint, uFlash, uFlash2;
// (Round 45: the starry sky's and noir's options, see drawField.)
uniform vec4 uOpt;
uniform vec4 uRip[4];
vec2 hsh(vec2 p){p=vec2(dot(p,vec2(127.1,311.7)),dot(p,vec2(269.5,183.3)));return fract(sin(p)*43758.5453)*2.-1.;}
float gn(vec2 p){vec2 i=floor(p),f=fract(p);vec2 u=f*f*(3.-2.*f);
 return mix(mix(dot(hsh(i),f),dot(hsh(i+vec2(1.,0.)),f-vec2(1.,0.)),u.x),
            mix(dot(hsh(i+vec2(0.,1.)),f-vec2(0.,1.)),dot(hsh(i+vec2(1.,1.)),f-vec2(1.,1.)),u.x),u.y);}
const mat2 M=mat2(1.6,1.2,-1.2,1.6);
float fbm(vec2 p){float s=0.,a=.5;for(int i=0;i<5;i++){s+=a*gn(p);p=M*p;a*=.5;}return s;}
float fbm3(vec2 p){float s=0.,a=.5;for(int i=0;i<3;i++){s+=a*gn(p);p=M*p;a*=.5;}return s;}
// Water: the floor of a pool, lit through a moving surface. The light gathers into a web of
// bright lines; here, the borders between cells whose centres wander (0 on a border).
vec2 cell(vec2 i,float t){vec2 h=hsh(i)*.25+.5;return h+.24*vec2(sin(t+6.283*h.x),cos(t*.83+6.283*h.y));}
float web(vec2 p,float t){
 vec2 i=floor(p),f=fract(p);
 float d1=8.,d2=8.;
 for(int y=-1;y<=1;y++)for(int x=-1;x<=1;x++){
  vec2 o=vec2(float(x),float(y));
  vec2 c=o+cell(i+o,t)-f;
  float d=dot(c,c);
  if(d<d1){d2=d1;d1=d;}else if(d<d2)d2=d;
 }
 return sqrt(d2)-sqrt(d1);
}
void main(){
 vec2 asp=vec2(uRes.x/uRes.y,1.);
 vec2 p=v*asp;
 float edge=smoothstep(.15,.95,length(v-.5)*1.45);
 vec4 o=vec4(0.);
 if(uMode<.5){
  // Water: sunlight through a moving surface, gathered on the floor below into a web of
  // bright lines that the slow swell bends; a finer web crosses it, brightest where they
  // meet. Each colour's line is a touch wider or narrower (the light's dispersion). A press
  // sends a ring of waves across the surface, which bends the web with it.
  float t=uTime*.5;
  vec2 pp=p;
  for(int i=0;i<4;i++){
   vec4 r=uRip[i];
   if(r.w>0.){
    vec2 d=p-r.xy*asp;
    float l=length(d)+1e-3;
    float x=l-r.z*.42;
    float env=r.w*exp(-r.z*1.4)*exp(-x*x*240.);
    pp+=d/l*sin(x*120.)*env*.014;
   }
  }
  vec2 q=pp*uCell/uSize;
  q+=1.3*vec2(fbm3(q*.3+vec2(t*.07,0.)),fbm3(q*.3+vec2(5.1,-t*.06)));
  // The lines thin and thicken along their length; a second, finer web only brightens
  // them where it crosses (the bright knots of real caustics).
  float e1=web(q,t*.9)*(.75+.5*gn(q*.9+vec2(t*.2,1.3)));
  float e2=web(q*1.9+vec2(3.1,1.7),t*1.2);
  vec3 l1=exp(-e1*vec3(14.,17.,20.));
  float k2=exp(-e2*7.);
  vec3 ln=l1*(.45+.75*k2)+exp(-e2*22.)*.12;
  ln=clamp(ln,0.,1.);
  float L=dot(ln,vec3(.3,.4,.3));
  float sun=(.7+.3*fbm3(p*.8+vec2(t*.05,-t*.03)))*(.6+.4*v.y);
  float dim=clamp(1.-L*2.,0.,1.);
  // (Round 26: dark, light, or both blended while a theme switch glides: uDark between 0 and 1.)
  vec4 oL=vec4(0.);
  if(uDark>0.){
   float wash=(.07+.09*(1.-v.y))*uStr;
   vec3 lc=mix(uTint,vec3(1.),.5)*ln*sun*.48*uStr;
   float a=clamp(wash+L*sun*.48*uStr,0.,1.);
   o=vec4(min(uTint*.3*wash+lc,vec3(a)),a);
  }
  if(uDark<1.){
   float wash=(.06+.05*(1.-v.y)+.07*dim)*uStr;
   vec3 body=mix(mix(uTint,vec3(1.),.3),mix(uTint,vec3(0.,.04,.1),.4),dim*.7);
   vec3 lc=mix(vec3(1.),mix(uTint,vec3(1.),.7),.35)*ln*sun*.5*uStr;
   float a=clamp(wash+L*sun*.5*uStr,0.,1.);
   oL=vec4(min(body*wash+lc,vec3(a)),a);
  }
  o=mix(oL,o,uDark);
 } else if(uMode<1.5){
  // Black magic: ink in still water. Dense smoke folded twice over itself, thin dark threads
  // curling out of it, its rims lit faintly; a deep vignette around it all.
  float t=uTime*.045;
  vec2 q=p*1.4/uSize;
  vec2 a1=vec2(fbm(q+vec2(0.,t)),fbm(q+vec2(5.2,1.3)-vec2(t*.7,0.)));
  vec2 a2=vec2(fbm(q+2.8*a1+vec2(1.7,9.2)+t*.6),fbm(q+2.8*a1+vec2(8.3,2.8)-t*.5));
  float f=fbm(q+2.6*a2+vec2(0.,-t*.8));
  // Thicker smoke (uDens > 1) fills more of the folds; thinner leaves more clear water.
  float sd=uDens-1.;
  float ink=smoothstep(-.1-sd*.22,.24-sd*.18,f);
  float th=pow(1.-abs(fbm3(q*2.2+2.4*a2+vec2(t*.4,-t*.2))),9.);
  float rim=smoothstep(.0,.35,length(a2))*smoothstep(.5,.08,abs(f-.03)*2.);
  float vig=smoothstep(.35,1.45,length((v-.5)*vec2(1.15,1.))*2.);
  float s=min(uStr,1.5);
  vec4 oL=vec4(0.);
  if(uDark>0.){
   float a=clamp(((ink*.78+th*(1.-ink)*.5)*(.8+.3*edge)+vig*.72)*s,0.,.96);
   vec3 col=mix(vec3(0.),uTint,.08)*a+mix(uTint,vec3(.92),.4)*(rim*ink*.75+th*(1.-ink)*.16)*uStr*(1.-vig*.7);
   a=max(a,max(col.r,max(col.g,col.b)));
   o=vec4(col,a);
  }
  if(uDark<1.){
   float a=clamp(((ink*.5+th*(1.-ink)*.32)*(.8+.3*edge)+vig*.42)*s,0.,.85);
   oL=vec4(mix(vec3(.05,.035,.08),uTint*.45,.3)*a,a);
  }
  o=mix(oL,o,uDark);
 } else if(uMode<2.5){
  // Dark storm (Round 45): heavy clouds rolling slowly with the wind, thicker towards the top,
  // their undersides faintly lit from below. Lightning is never drawn as a bolt: only the clouds
  // it lights from inside (uFlash: where, and how bright now), brightest where the cloud is
  // thin; uFlash2 a far flicker or a press's. Far behind, a fine slanted rain shows in the gaps.
  // By day the same as a grey overcast that the flashes bleach.
  float t=uTime*.03;
  float s=min(uStr,1.6);
  vec2 q=p*1.3/uSize+vec2(t*(.45+.6*uWind),-t*.08);
  vec2 a1=vec2(fbm(q*.6+vec2(0.,t)),fbm(q*.6+vec2(5.2,1.3)-vec2(t*.7,0.)));
  vec2 w=q+1.5*a1;
  float f=fbm(w);
  float fu=fbm(w+vec2(.03,.11));
  float th=(uDens-1.)*.24;
  float hy=v.y-.5;
  float dens=smoothstep(-.3-th,.3-th*.5,f+.42*hy);
  float densU=smoothstep(-.3-th,.3-th*.5,fu+.42*(hy+.06));
  // The underside of a cloud: more of it just above.
  float under=clamp((densU-dens)*3.,0.,1.);
  float det=fbm3(w*2.6+vec2(t*2.,0.));
  float S2=uSize*uSize;
  vec2 dd=(p-uFlash.xy*asp)*vec2(1.,1.35);
  float d2=dot(dd,dd);
  float L=uFlash.z;
  float lit=L*exp(-d2*5.5/S2)*(.22+dens*(.85+.6*det)+2.2*dens*(1.-dens));
  float core=L*exp(-d2*38./S2)*dens*.9;
  vec2 de=(p-uFlash2.xy*asp)*vec2(1.,1.5);
  float lit2=uFlash2.z*exp(-dot(de,de)*13./S2)*(.3+dens*(.8+.5*det));
  float fl=lit+core+lit2;
  // The far rain: one layer of fine streaks, slanted with the wind, falling along their slant.
  float sl=.12+.22*uWind;
  vec2 rp=vec2((p.x+p.y*sl)*80./uSize,p.y*3.6+uTime*2.6);
  vec2 rh=hsh(mod(floor(rp),64.));
  float rain=smoothstep(.07,0.,abs(fract(rp.x)-.5-rh.x*.3))*smoothstep(.32,.05,abs(fract(rp.y)-.5-rh.y*.15))*step(.15,rh.y);
  vec4 oD=vec4(0.),oL=vec4(0.);
  if(uDark>0.){
   vec3 ink=vec3(.012,.010,.024)+uTint*.015;
   vec3 body=mix(vec3(.035,.03,.055),uTint*.13+vec3(.02),.55);
   vec3 cl=mix(ink,body,dens);
   cl+=(uTint*.08+vec3(.02,.02,.03))*under*dens;
   cl*=.85+.3*det;
   vec3 fc=mix(uTint,vec3(1.),.62);
   vec3 c=cl+fc*fl*1.15+mix(uTint,vec3(.8,.85,1.),.5)*rain*(.045+fl*.5);
   float a=clamp((.3+.62*dens)*s*(.8+.25*edge)+fl*.55,0.,.97);
   oD=vec4(clamp(c,0.,1.)*a,a);
  }
  if(uDark<1.){
   vec3 sky=vec3(.80,.82,.87);
   vec3 body=mix(vec3(.50,.51,.58),uTint*.5+vec3(.3),.18);
   vec3 cl=mix(sky,body,dens)-vec3(.06)*under*dens;
   cl*=.92+.16*det;
   cl=mix(cl,vec3(1.,1.,1.02),clamp(fl*.9,0.,1.));
   cl=mix(cl,vec3(.42,.45,.52),rain*.3);
   float a=clamp((.22+.42*dens)*s*(.8+.25*edge)+fl*.25,0.,.9);
   oL=vec4(clamp(cl,0.,1.)*a,a);
  }
  o=mix(oL,oD,uDark);
 } else if(uMode<3.5){
  // Snow (Round 44): big soft flakes far behind the glass, in three depths, drifting down and
  // swaying, blown sideways by the wind; the nearest are the biggest and softest. Each layer
  // is a grid of cells moving down, a flake in some of them. The grid repeats every 64 cells
  // (its hash too), so the offsets wrap there without a seam and stay small (precision).
  // In the dark they glow faintly over a cold haze low down; in the light a pale winter haze
  // shows them as lighter flakes.
  float t=uTime;
  float acc=0.;
  for(int i=0;i<3;i++){
   float fi=float(i);
   float n=(7.+fi*4.5)/uSize;
   vec2 off=vec2(mod(-uWind*t*(.035-fi*.008)*n,64.),mod(t*(.05-fi*.011)*n,64.));
   vec2 pp=p*n+off;
   vec2 id=mod(floor(pp),64.),f=fract(pp);
   vec2 h=hsh(id+vec2(fi*17.3,fi*5.1));
   if(h.x*.5+.5<uDens*(.42+fi*.08)){
    vec2 h2=hsh(id.yx+vec2(3.7+fi,9.2));
    vec2 c=vec2(.5)+h2*.24;
    c.x+=.12*sin(t*(.45+.25*h.y)+h.x*6.283);
    float r=.13+.05*h.y;
    // (Round 47: they fade out softly, no edge: on black the discs looked like stains.)
    float q=max(0.,1.-length(f-c)/(r*1.45));
    acc+=(.7-fi*.14)*q*q*(1.6-.6*q);
   }
  }
  acc=min(acc,1.);
  float hz=(.05+.1*(1.-v.y))*(.7+.3*edge);
  float af=clamp(acc*mix(.8,.62,uDark)*uStr,0.,1.);
  vec4 oD=vec4(0.),oL=vec4(0.);
  if(uDark>0.){
   float ah=clamp(hz*uStr,0.,1.);
   vec3 ch=mix(uTint,vec3(.55,.66,.86),.5)*.45;
   vec3 cf=mix(uTint,vec3(1.),.62);
   oD=vec4(cf*af+ch*ah*(1.-af),af+ah*(1.-af));
  }
  if(uDark<1.){
   float aw=clamp((.14+.16*(1.-v.y))*uStr,0.,1.);
   vec3 cw=mix(mix(uTint,vec3(.52,.64,.84),.65),vec3(1.),.1);
   float al=clamp(af*.95,0.,1.);
   oL=vec4(vec3(1.)*al+cw*aw*(1.-al),al+aw*(1.-al));
  }
  o=mix(oL,oD,uDark);
 } else if(uMode<4.5){
  // Starry sky. Round 46 — a starlight ceiling, like the ones set by hand with fibre optics in
  // the roof of a car: black, deep and even, and nothing on it but points of light. The points
  // are drawn in front (starsFront): this field is small and shows through the glass's blur,
  // which made flakes of them. Here is the dark they hang in; stars of its own only
  // when the ones in front are off (uOpt.w); by choice the Milky Way, a
  // faint silver band and nothing coloured (uOpt.x), and an aurora low in the sky (uOpt.y).
  // Nothing turns. Night by day too.
  float t=uTime;
  vec2 sp=p;
  vec2 bn=normalize(vec2(-.55,1.));
  float ac=dot(sp-vec2(.55*asp.x,.5),bn);
  float band=exp(-ac*ac*9.)*uOpt.x;
  vec3 night=mix(vec3(.03,.04,.12),vec3(.005,.006,.010),uDark);
  float vg=smoothstep(1.3,.2,length((v-.5)*vec2(1.2,1.)));
  vec3 col=night*(.55+.45*vg)+vec3(.004,.006,.013)*vg;
  if(uOpt.x>0.){
   float lane=smoothstep(-.05,.3,fbm(sp*2.4/uSize+vec2(3.1,1.7)));
   float mw=band*clamp(.35+.9*fbm(sp*1.6/uSize+vec2(9.,4.)),0.,1.3)*(1.-.8*lane*exp(-ac*ac*30.));
   col+=mix(uTint,vec3(.84,.87,1.),.8)*mw*.2;
  }
  if(uOpt.y>0.){
   float x=p.x*1.6/uSize;
   float y0=.22+fbm3(vec2(x*.7+t*.015,t*.02))*.45;
   float h=v.y-y0;
   float cur=smoothstep(-.03,.04,h)*exp(-max(h,0.)*4.2);
   float rays=.5+.5*sin(x*34.+fbm3(vec2(x*2.6,t*.12))*7.);
   float au=cur*(.45+.55*rays)*uOpt.y*(.7+.3*sin(t*.17+x*1.3));
   vec3 lo=mix(uTint,vec3(.22,1.,.66),.68),hi=mix(uTint,vec3(.72,.42,1.),.5);
   col+=mix(lo,hi,clamp(h*2.6,0.,1.))*au*.7;
  }
  float tw=uOpt.z;
  float far=uOpt.w;
  if(far>0.)for(int i=0;i<3;i++){
   float fi=float(i);
   float n=(18.+fi*16.)/uSize;
   vec2 g=sp*n+fi*17.3;
   vec2 id=floor(g),f=fract(g);
   vec2 h=hsh(mod(id,256.)+fi*3.1);
   if(h.x*.5+.5<uDens*(.28+.1*fi)*(1.+2.*band)){
    vec2 h2=hsh(id.yx*1.37+fi*5.3);
    // (Centred far enough from its cell's sides that it fades out inside the cell.)
    vec2 c=.5+.24*h2;
    float b=pow(fract(h.y*13.7+.31),7.);
    float r=(.022+.04*b)*(1.-.2*fi);
    float dd=dot(f-c,f-c);
    float ts=1.-tw*.25*(.5+.5*sin(t*(.6+1.2*fract(h2.x*9.1))+h2.y*30.));
    float st=exp(-dd/(r*r))*(.7+2.*b)*ts*(1.-fi*.22)*far;
    col+=mix(vec3(.86,.9,1.),vec3(1.,.95,.88),fract(h2.x*5.3))*st*mix(.42,1.,uDark);
   }
  }
  float a=clamp(uStr*1.15,0.,.97);
  o=vec4(clamp(col,0.,1.)*a,a);
 } else {
  // Noir (Round 45): the dark, and light falling through blinds onto it: bars of light in a
  // skewed, window-shaped patch (tilted by uOpt.x, slats as wide as uSize), soft at their
  // edges, smoke drifting through it that shows only where it is lit (uOpt.w); now and then a
  // car's headlights sweep a second patch across (uOpt.y: how far, below 0 none); an old film's
  // flicker (uOpt.z). By day the same in pale greys.
  float t=uTime;
  float sk=.35+.35*uOpt.x;
  vec2 q=p-vec2(.62*asp.x,.56);
  q.x+=q.y*sk;
  float pat=smoothstep(.36*asp.x,.28*asp.x,abs(q.x))*smoothstep(.44,.34,abs(q.y));
  // Round 46 — the blinds stir in a draught (the bars sway a little), and each bar's edge
  // softens with distance from the window, as a shadow does: sharp at the patch's top right,
  // wide and dimmer at its lower left (fd). noirLit (below) follows.
  float sw=.018*sin(t*.21)+.008*sin(t*.57+1.3);
  float sl=fract((q.y+(p.x-.62*asp.x)*(.16+.22*uOpt.x))*9./uSize+.25+sw);
  float fd=clamp(.5-q.y*1.05-q.x*.5/asp.x,0.,1.);
  float e=.035+.1*fd;
  float bars=smoothstep(.15-e,.15+e,sl)*smoothstep(.61+e,.61-e,sl)*(1.-.4*fd);
  float car=0.;
  if(uOpt.y>=0.){
   vec2 cq=p-vec2(mix(-.35,1.35,uOpt.y)*asp.x,.5);
   cq.x-=cq.y*(.6+.3*sin(uOpt.y*3.));
   float cp=smoothstep(.22*asp.x,.12*asp.x,abs(cq.x))*smoothstep(.5,.3,abs(cq.y));
   float cs2=fract((cq.y+cq.x*.3)*9./uSize+.6);
   car=cp*smoothstep(.1,.2,cs2)*smoothstep(.66,.56,cs2)*sin(3.1416*clamp(uOpt.y,0.,1.));
  }
  vec2 w=p*1.5/uSize+vec2(t*.016,-t*.009);
  float sm=smoothstep(-.25,.55,fbm(w+.7*vec2(fbm3(w*.8+t*.01),fbm3(w*.8-vec2(3.,t*.01)))));
  float sd=uOpt.w;
  float lit=(pat*bars+car*.8)*(.5+.7*sm*sd);
  float halo=(pat+car*.6)*.1*(.4+sm*sd)+sm*sd*.035;
  float tot=(lit+halo)*(1.+uOpt.z)*uFlash.x;
  float vg=smoothstep(1.25,.3,length((v-.5)*vec2(1.25,1.)));
  vec4 oD=vec4(0.),oL=vec4(0.);
  if(uDark>0.){
   vec3 c=vec3(.012,.012,.014)*vg+mix(uTint,vec3(1.),.25)*tot*.95*(.55+.45*vg);
   float a=clamp(uStr*1.12,0.,.96);
   oD=vec4(clamp(c,0.,1.)*a,a);
  }
  if(uDark<1.){
   vec3 c=mix(vec3(.36,.36,.39),vec3(.56,.56,.59),vg)+mix(uTint,vec3(1.),.4)*tot*.75;
   float a=clamp(uStr*.95,0.,.9);
   oL=vec4(clamp(c,0.,1.)*a,a);
  }
  o=mix(oL,oD,uDark);
 }
 gl_FragColor=o;
}`;

  function initGL() {
    glTried = true;
    try {
      // (Round 26: its picture kept between frames: a theme switch copies what shows, THEME_JS's
      // veil and the ghost below. A copy of ~150k pixels when drawn.)
      gl = field.getContext('webgl', { alpha: true, premultipliedAlpha: true, antialias: false, depth: false, stencil: false, preserveDrawingBuffer: true, powerPreference: 'low-power' })
        || field.getContext('experimental-webgl', { alpha: true, premultipliedAlpha: true, antialias: false, preserveDrawingBuffer: true });
    } catch (e) { gl = null; }
    if (!gl) { try { f2d = field.getContext('2d'); } catch (e) { f2d = null; } return; }
    const sh = (type, src) => {
      const s = gl.createShader(type);
      gl.shaderSource(s, src);
      gl.compileShader(s);
      return gl.getShaderParameter(s, gl.COMPILE_STATUS) ? s : null;
    };
    const vs = sh(gl.VERTEX_SHADER, VS), fs = sh(gl.FRAGMENT_SHADER, FS);
    if (!vs || !fs) { gl = null; return; }
    prog = gl.createProgram();
    gl.attachShader(prog, vs);
    gl.attachShader(prog, fs);
    gl.bindAttribLocation(prog, 0, 'p');
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) { gl = null; return; }
    gl.useProgram(prog);
    const buf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    for (const n of ['uRes', 'uTime', 'uMode', 'uStr', 'uSize', 'uDark', 'uCell', 'uDens', 'uWind', 'uTint', 'uFlash', 'uFlash2', 'uOpt']) U[n] = gl.getUniformLocation(prog, n);
    U.uRip = gl.getUniformLocation(prog, 'uRip[0]');
    gl.viewport(0, 0, field.width, field.height);
    gl.clearColor(0, 0, 0, 0);
  }
  // Round 39 — the field's context lost (the GPU reset, too many contexts in the browser, a phone
  // putting the page away) clears it at once: a dark (or light) flash, then the field starting
  // over. Its last picture is kept now and then (a small 2D copy, every few seconds: `keepField`)
  // and shows in its place, still, until the context is back and has drawn again; then it fades
  // out over the live one.
  let kept = null, keptAt = 0, heldCv = null;
  function keepField(now) {
    if (!gl || now - keptAt < 4000 || !field.width) return;
    keptAt = now;
    try {
      if (!kept) kept = document.createElement('canvas');
      if (kept.width !== field.width || kept.height !== field.height) { kept.width = field.width; kept.height = field.height; }
      const g = kept.getContext('2d');
      g.clearRect(0, 0, kept.width, kept.height);
      g.drawImage(field, 0, 0);
    } catch (e) { kept = null; }
  }
  function holdField() {
    if (!kept || !field.isConnected || !field.classList.contains('on')) return;
    if (!heldCv) { heldCv = document.createElement('canvas'); heldCv.setAttribute('aria-hidden', 'true'); }
    heldCv.className = 'fx-field on fx-held';
    heldCv.width = kept.width; heldCv.height = kept.height;
    heldCv.getContext('2d').drawImage(kept, 0, 0);
    heldCv.style.transition = 'none'; heldCv.style.opacity = '1';
    if (heldCv.previousSibling !== field) field.after(heldCv);
  }
  function unholdField() {
    const h = heldCv;
    if (!h || !h.isConnected) return;
    h.style.transition = 'opacity .45s ease';
    requestAnimationFrame(() => { h.style.opacity = '0'; setTimeout(() => { if (h.style.opacity === '0') h.remove(); }, 600); });
  }
  field.addEventListener('webglcontextlost', (e) => { e.preventDefault(); gl = null; holdField(); });
  field.addEventListener('webglcontextrestored', () => { initGL(); fieldAt = 0; fieldOk = false; force = true; refreshAt = 0; if (gl && heldCv) requestAnimationFrame(() => requestAnimationFrame(unholdField)); kick(); });

  // Round 45 — the storm's lightning, never drawn as a bolt: a strike now and then somewhere in
  // the clouds, a faint leader and then two to four quick strokes, each a little off the last
  // (another branch lighting another part of the cloud), the cloud's glow dying away after; now
  // and then a second strike close by soon after. Between strikes, with "Far-off flashes", a
  // dim flicker elsewhere in the sky (the storm is all around). A press lights the clouds where
  // it was, in that second slot. `FL` holds what shows now: the field lights its clouds with it
  // (L, L2), the rain and the glass catch it (`glass`). Read once a frame (`flashTick`).
  let nextFlash = 0, nextFar = 0, strike = null, farF = null;
  const FL = { x: 0.5, y: 0.3, L: 0, x2: 0.5, y2: 0.6, L2: 0, glass: 0 };
  // One stroke: up in 15 ms, then dying away quickly.
  const pulse = (x, k) => (x < 0 ? 0 : x < 0.015 ? x / 0.015 : Math.exp(-(x - 0.015) * k));
  function newStrike(x, y) {
    const st = [{ t: 0, a: 0.22, k: 30 }];
    let at = rnd(0.05, 0.09);
    st.push({ t: at, a: 1, k: 16 });
    for (let i = 0, n = (Math.random() * 3) | 0; i < n; i++) { at += rnd(0.07, 0.16); st.push({ t: at, a: rnd(0.4, 0.8), k: rnd(14, 22) }); }
    return { t0: rt, x, y, st, end: at + 1.6, dx: 0, dy: 0, heard: false };
  }
  function flashTick() {
    FL.L = 0; FL.L2 = 0; FL.glass = 0;
    if (kind !== 'storm') return;
    const on = !!cfg.flash, pw = K.fp;
    // (Round 37: none starts while the storm comes to rest; see `napAt`.)
    if (on && rt > nextFlash && napGoal) {
      const near = strike && rt - strike.t0 < 3 && Math.random() < 0.3;
      strike = near ? newStrike(clamp(strike.x + rnd(-0.12, 0.12), 0.08, 0.92), clamp(strike.y + rnd(-0.08, 0.1), 0.06, 0.7)) : newStrike(rnd(0.1, 0.9), rnd(0.06, 0.62));
      nextFlash = rt + (Math.random() < 0.25 ? rnd(0.7, 2.2) : rnd(4.5, 12)) / Math.sqrt(K.spd) / K.fl;
      if (cfg.sound) thunder(1);
    }
    if (strike) {
      const x = rt - strike.t0;
      if (x > strike.end) strike = null;
      else {
        let L = 0, last = 0;
        for (const q of strike.st) { const v = q.a * pulse(x - q.t, q.k); if (v > L) L = v; if (x >= q.t) last = q.t; }
        // Each stroke lights the cloud a little elsewhere.
        if (last !== strike.lt) { strike.lt = last; strike.dx = last ? rnd(-0.035, 0.035) : 0; strike.dy = last ? rnd(-0.03, 0.03) : 0; }
        // The glow dies away after the first real stroke.
        const main = strike.st[1].t;
        if (x > main) L = Math.max(L, 0.16 * Math.exp(-(x - main) * 2.4));
        FL.x = strike.x + strike.dx; FL.y = strike.y + strike.dy; FL.L = L * pw;
      }
    }
    if (on && cfg.far_flash !== false && rt > nextFar && napGoal) {
      if (!farF || farF.press === false) farF = { t0: rt, x: rnd(0.05, 0.95), y: rnd(0.15, 0.85), a: rnd(0.22, 0.45), two: Math.random() < 0.4, press: false };
      nextFar = rt + rnd(1.6, 5.5) / Math.sqrt(K.spd) / K.fl;
      if (cfg.sound && Math.random() < 0.3) thunder(0.35);
    }
    if (farF) {
      const x = rt - farF.t0;
      if (x > 1.4) farF = null;
      else {
        let L = farF.a * (pulse(x, farF.press ? 9 : 13) + (farF.two ? 0.7 * pulse(x - 0.11, 16) : 0));
        FL.x2 = farF.x; FL.y2 = farF.y; FL.L2 = L * (farF.press ? 1 : pw);
      }
    }
    FL.glass = Math.min(1.4, FL.L + 0.35 * FL.L2);
  }
  // A press in the storm: the clouds light up where it was.
  function pressFlash(x, y) {
    farF = { t0: rt, x: clamp(x / Math.max(1, W), 0, 1), y: clamp(y / Math.max(1, H), 0, 1), a: 0.75 * Math.min(1.4, K.click / 0.7), two: false, press: true };
  }

  // Water: rings from the latest presses, which the field bends its light with.
  const ripples = [];
  const ripU = new Float32Array(16);

  // The 2D fallback without WebGL: a few large soft puffs drifting (water shows none).
  const fallbackPuffs = [];
  let fieldAt = 0, fieldOk = false;
  function drawField() {
    if (!glTried) initGL();
    if (gl) {
      gl.clear(gl.COLOR_BUFFER_BIT);
      gl.uniform2f(U.uRes, field.width, field.height);
      gl.uniform1f(U.uTime, T % 3600);
      gl.uniform1f(U.uMode, kind === 'water' ? 0 : kind === 'magic' ? 1 : kind === 'storm' ? 2 : kind === 'snow' ? 3 : kind === 'stars' ? 4 : 5);
      gl.uniform1f(U.uStr, K.str * K.back);
      gl.uniform1f(U.uSize, K.size);
      // (Round 26: between 0 and 1 while a theme switch glides; see `glide`.)
      gl.uniform1f(U.uDark, xf && xf.fu ? xf.fu[0] + (xf.fu[1] - xf.fu[0]) * xf.k : dark ? 1 : 0);
      // (Round 44: snow's far flakes follow the Particles slider.)
      // (Round 45: the storm's clouds are as thick as its Clouds slider, and drift with its wind.)
      gl.uniform1f(U.uDens, kind === 'magic' || kind === 'storm' ? K.smoke : kind === 'snow' || kind === 'stars' ? Math.max(0.15, K.dens0) : 1);
      // (Round 45: the starry sky's Milky Way, aurora and twinkle; noir's tilt, passing car,
      // flicker and smoke.)
      if (U.uOpt) {
        if (kind === 'stars') gl.uniform4f(U.uOpt, cfg.milky === false ? 0 : 1, cfg.aurora ? 1 : 0, K.tw, cfg.front === false ? 1 : 0);
        else if (kind === 'noir') gl.uniform4f(U.uOpt, K.wind, noir.car ? noir.car.k : -1, noir.flick, K.smoke);
        else gl.uniform4f(U.uOpt, 0, 0, 0, 0);
      }
      gl.uniform1f(U.uWind, kind === 'snow' || kind === 'storm' ? K.wind : 0);
      // The water's light web: cells of about 140 pixels, whatever the window's size.
      gl.uniform1f(U.uCell, Math.max(2.2, H / 140));
      gl.uniform3f(U.uTint, tint[0] / 255, tint[1] / 255, tint[2] / 255);
      // (Round 45: the storm's lightning, as `flashTick` left it this frame.)
      const fk = kind === 'storm' ? K.str * K.back : 0;
      // (Noir: how bright the light through the blinds is, in its first.)
      if (kind === 'noir') gl.uniform3f(U.uFlash, K.fp, 0, 0);
      else gl.uniform3f(U.uFlash, FL.x, 1 - FL.y, FL.L * fk);
      if (U.uFlash2) gl.uniform3f(U.uFlash2, FL.x2, 1 - FL.y2, FL.L2 * fk);
      ripU.fill(0);
      if (kind === 'water') {
        let j = 0;
        for (let i = ripples.length - 1; i >= 0 && j < 4; i--) {
          const r = ripples[i], age = (rt - r.t0) * K.spd;
          if (age > 2.6) continue;
          // A smaller press: its waves travel less far (and fade out by the end all the same).
          ripU[j * 4] = r.x; ripU[j * 4 + 1] = r.y; ripU[j * 4 + 2] = age * r.c;
          ripU[j * 4 + 3] = r.a * Math.sqrt(r.c) * Math.min(1, (2.6 - age) / 0.8);
          j++;
        }
      }
      if (U.uRip) gl.uniform4fv(U.uRip, ripU);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      return true;
    }
    if (!f2d) return false;
    const fw = field.width, fh = field.height;
    f2d.clearRect(0, 0, fw, fh);
    if (kind === 'water') return true;
    // (Round 44: snow without WebGL: a few soft flakes drifting down.)
    if (kind === 'snow') {
      if (!fallbackPuffs.length) for (let i = 0; i < 40; i++) fallbackPuffs.push({ x: Math.random(), y: Math.random(), r: rnd(0.006, 0.016), v: rnd(0.5, 1), s: Math.random() * TAU });
      f2d.globalAlpha = clamp(0.6 * K.str * K.back, 0, 1);
      for (const p of fallbackPuffs) {
        const y = ((p.y + T * 0.03 * p.v) % 1.1 + 1.1) % 1.1 - 0.05, x = ((p.x + T * 0.012 * K.wind * p.v + 0.02 * Math.sin(T * 0.5 + p.s)) % 1.1 + 1.1) % 1.1 - 0.05;
        const r = p.r * fh * K.size * 2.4;
        f2d.drawImage(sprites.flake, x * fw - r, y * fh - r, r * 2, r * 2);
      }
      f2d.globalAlpha = 1;
      return true;
    }
    // (Round 45: the starry sky without WebGL: night and still stars; noir: the dark and a few
    // bars of light.)
    if (kind === 'stars' || kind === 'noir') {
      const a = clamp(K.str * K.back, 0, 0.97);
      f2d.globalAlpha = a;
      f2d.fillStyle = kind === 'stars' ? (dark ? '#030409' : '#0b1030') : dark ? '#0b0b0d' : '#77777d';
      f2d.fillRect(0, 0, fw, fh);
      f2d.globalCompositeOperation = dark || kind === 'stars' ? 'lighter' : 'source-over';
      if (kind === 'stars' && sprites.star) {
        if (!fallbackPuffs.length) for (let i = 0; i < 160; i++) fallbackPuffs.push({ x: Math.random(), y: Math.random(), r: rnd(0.6, 1.8), a: rnd(0.3, 1) });
        for (const p of fallbackPuffs) { f2d.globalAlpha = p.a * a; const r = p.r * 2; f2d.drawImage(sprites.star, p.x * fw - r, p.y * fh - r, r * 2, r * 2); }
      } else if (kind === 'noir') {
        f2d.save();
        f2d.translate(fw * 0.62, fh * 0.44);
        f2d.rotate(0.3 + 0.12 * K.wind);
        f2d.fillStyle = rgba(C.core, dark ? 0.22 : 0.5);
        const bh = (fh / 18) * K.size;
        for (let i = -4; i <= 4; i++) f2d.fillRect(-fw * 0.3, i * bh * 2, fw * 0.6, bh);
        f2d.restore();
      }
      f2d.globalCompositeOperation = 'source-over';
      f2d.globalAlpha = 1;
      return true;
    }
    if (!fallbackPuffs.length) for (let i = 0; i < 9; i++) fallbackPuffs.push({ x: Math.random(), y: Math.random(), r: rnd(0.25, 0.5), v: rnd(-1, 1), s: (Math.random() * 3) | 0 });
    f2d.globalAlpha = clamp(0.5 * K.str * K.back * (kind === 'magic' ? K.smoke : 1), 0, 1);
    for (const p of fallbackPuffs) {
      const x = ((p.x + T * 0.004 * p.v) % 1.4 + 1.4) % 1.4 - 0.2;
      const r = p.r * Math.max(fw, fh) * K.size;
      f2d.drawImage(sprites.smoke[p.s], x * fw - r, p.y * fh - r, r * 2, r * 2);
    }
    f2d.globalAlpha = 1;
    if (kind === 'magic' && sprites.vig) { f2d.globalAlpha = 0.8; f2d.drawImage(sprites.vig, 0, 0, fw, fh); f2d.globalAlpha = 1; }
    // (Round 45: the storm's lightning, a soft light in the puffs.)
    if (kind === 'storm' && sprites.glow) {
      for (const [x, y, L, r] of [[FL.x, FL.y, FL.L, 0.45], [FL.x2, FL.y2, FL.L2, 0.25]]) {
        if (!(L > 0.01)) continue;
        const R = r * Math.max(fw, fh) * K.size;
        f2d.globalCompositeOperation = dark ? 'lighter' : 'source-over';
        f2d.globalAlpha = clamp(L * 0.6 * K.str * K.back, 0, 1);
        f2d.drawImage(sprites.glow, x * fw - R, y * fh - R, R * 2, R * 2);
      }
      f2d.globalCompositeOperation = 'source-over';
      f2d.globalAlpha = 1;
    }
    return true;
  }

  // ---- sprites (drawn once per colour / theme) ----
  let sprites = {};
  let C = {};
  const mk = (n, m) => { const c = document.createElement('canvas'); c.width = n; c.height = m || n; return c; };
  // A soft round light: bright core, a glow fading out.
  function dot(col, core, n) {
    const c = mk(n), g = c.getContext('2d'), m = n / 2;
    const gr = g.createRadialGradient(m, m, 0, m, m, m);
    gr.addColorStop(0, rgba(core, 1));
    gr.addColorStop(0.18, rgba(col, 0.75));
    gr.addColorStop(0.5, rgba(col, 0.18));
    gr.addColorStop(1, rgba(col, 0));
    g.fillStyle = gr; g.fillRect(0, 0, n, n);
    return c;
  }
  // A drop of water on glass, lit from the top left: nearly clear, a darker refracting rim
  // (heavier on the side of the light), light focused into a crescent inside its lower edge,
  // a small sharp highlight, and its shadow on the glass. The drop fills DROP of the sprite.
  const DROP = 0.72;
  function dropSprite() {
    const N = 96, c = mk(N), g = c.getContext('2d'), m = N / 2, R = (N * DROP) / 2;
    let gr = g.createRadialGradient(m + R * 0.12, m + R * 0.28, R * 0.45, m + R * 0.12, m + R * 0.28, R * 1.3);
    gr.addColorStop(0, rgba(C.shadow, C.shA));
    gr.addColorStop(1, rgba(C.shadow, 0));
    g.fillStyle = gr; g.fillRect(0, 0, N, N);
    g.globalCompositeOperation = 'destination-out';
    g.beginPath(); g.arc(m, m, R, 0, TAU); g.fill();
    g.globalCompositeOperation = 'source-over';
    g.save();
    g.beginPath(); g.arc(m, m, R, 0, TAU); g.clip();
    gr = g.createRadialGradient(m - R * 0.12, m - R * 0.18, 0, m, m, R);
    gr.addColorStop(0, rgba(C.dropIn, C.inA));
    gr.addColorStop(0.6, rgba(C.dropIn, C.inA * 1.4));
    gr.addColorStop(0.84, rgba(C.edge, C.rimA * 0.5));
    gr.addColorStop(1, rgba(C.edge, C.rimA));
    g.fillStyle = gr; g.fillRect(0, 0, N, N);
    gr = g.createRadialGradient(m + R * 0.1, m + R * 0.52, 0, m + R * 0.1, m + R * 0.52, R * 0.6);
    gr.addColorStop(0, rgba(C.hi, C.focA));
    gr.addColorStop(1, rgba(C.hi, 0));
    g.fillStyle = gr; g.fillRect(0, 0, N, N);
    g.restore();
    const ln = g.createLinearGradient(m + LX * R, m + LY * R, m - LX * R, m - LY * R);
    ln.addColorStop(0, rgba(C.edge, C.lineA));
    ln.addColorStop(1, rgba(C.edge, C.lineA * 0.25));
    g.strokeStyle = ln; g.lineWidth = R * 0.08;
    g.beginPath(); g.arc(m, m, R * 0.96, 0, TAU); g.stroke();
    gr = g.createRadialGradient(m - R * 0.34, m - R * 0.42, 0, m - R * 0.34, m - R * 0.42, R * 0.5);
    gr.addColorStop(0, 'rgba(255,255,255,.26)');
    gr.addColorStop(1, 'rgba(255,255,255,0)');
    g.fillStyle = gr; g.fillRect(0, 0, N, N);
    g.fillStyle = 'rgba(255,255,255,.95)';
    g.beginPath(); g.ellipse(m - R * 0.33, m - R * 0.41, R * 0.17, R * 0.1, -0.62, 0, TAU); g.fill();
    g.fillStyle = 'rgba(255,255,255,.5)';
    g.beginPath(); g.arc(m + R * 0.36, m + R * 0.46, R * 0.06, 0, TAU); g.fill();
    return c;
  }
  // Ink: a dense soft lump, a few lumps inside it.
  function inkSprite(col, a) {
    const N = 96, c = mk(N), g = c.getContext('2d');
    let gr = g.createRadialGradient(48, 48, 0, 48, 48, 46);
    gr.addColorStop(0, rgba(col, a));
    gr.addColorStop(0.4, rgba(col, a * 0.62));
    gr.addColorStop(0.75, rgba(col, a * 0.2));
    gr.addColorStop(1, rgba(col, 0));
    g.fillStyle = gr; g.fillRect(0, 0, N, N);
    for (let i = 0; i < 6; i++) {
      const an = Math.random() * TAU, d = rnd(6, 20), r = rnd(12, 24);
      const x = 48 + Math.cos(an) * d, y = 48 + Math.sin(an) * d;
      gr = g.createRadialGradient(x, y, 0, x, y, r);
      gr.addColorStop(0, rgba(col, a * rnd(0.1, 0.22)));
      gr.addColorStop(1, rgba(col, 0));
      g.fillStyle = gr; g.fillRect(0, 0, N, N);
    }
    return c;
  }
  // Round 44 — snow's sprites. A flake for light glass: a white core in a faint slate halo (a
  // white dot alone vanishes on white).
  function flakeLight() {
    const n = 32, c = mk(n), g = c.getContext('2d'), m = n / 2;
    // A soft cool shadow a little under it, then the white flake: it shows on white glass
    // without reading as a ring.
    const sh = g.createRadialGradient(m, m + 2.4, 0, m, m + 2.4, m * 0.86);
    sh.addColorStop(0, 'rgba(52,72,106,.62)');
    sh.addColorStop(0.5, 'rgba(52,72,106,.26)');
    sh.addColorStop(1, 'rgba(52,72,106,0)');
    g.fillStyle = sh; g.fillRect(0, 0, n, n);
    const gr = g.createRadialGradient(m - 0.6, m - 0.8, 0, m, m, m * 0.6);
    gr.addColorStop(0, 'rgba(255,255,255,1)');
    gr.addColorStop(0.38, 'rgba(236,242,250,1)');
    gr.addColorStop(0.72, 'rgba(168,186,216,.85)');
    gr.addColorStop(1, 'rgba(168,186,216,0)');
    g.fillStyle = gr; g.fillRect(0, 0, n, n);
    return c;
  }
  // A six-armed crystal, each arm with two pairs of short branches; outlined in the light.
  function crystalSprite() {
    const N = 64, c = mk(N), g = c.getContext('2d'), m = N / 2, L = 25;
    const arms = (lw, col) => {
      g.strokeStyle = col; g.lineWidth = lw; g.lineCap = 'round';
      g.beginPath();
      for (let k = 0; k < 6; k++) {
        const a = (k * TAU) / 6 - Math.PI / 2, ca = Math.cos(a), sa = Math.sin(a);
        g.moveTo(m, m); g.lineTo(m + ca * L, m + sa * L);
        for (const [u, b] of [[0.42, 8], [0.68, 5.5]]) {
          const x = m + ca * L * u, y = m + sa * L * u;
          for (const sg of [-1, 1]) {
            const bb = a + sg * 0.95;
            g.moveTo(x, y); g.lineTo(x + Math.cos(bb) * b, y + Math.sin(bb) * b);
          }
        }
      }
      g.stroke();
    };
    if (!dark) arms(3.6, 'rgba(64,84,116,.3)');
    else {
      const gr = g.createRadialGradient(m, m, 0, m, m, m);
      gr.addColorStop(0, rgba(C.snow, 0.35)); gr.addColorStop(1, rgba(C.snow, 0));
      g.fillStyle = gr; g.fillRect(0, 0, N, N);
    }
    arms(1.7, rgba(dark ? mix(C.snow, WHITE, 0.5) : WHITE, 1));
    return c;
  }
  // Frost growing in from a corner (the sprite's top left): a faint haze, and feathery branches
  // from the two edges and the corner with needles off them, fading away from the corner.
  const FN = 192;
  function frostSprite() {
    const c = mk(FN), g = c.getContext('2d');
    let gr = g.createRadialGradient(0, 0, 0, 0, 0, FN * 0.9);
    gr.addColorStop(0, rgba(C.frost, dark ? 0.16 : 0.3));
    gr.addColorStop(1, rgba(C.frost, 0));
    g.fillStyle = gr; g.fillRect(0, 0, FN, FN);
    const segs = [];
    const grow = (x, y, a, len, d) => {
      let walked = 0;
      while (walked < len) {
        const st = 3.2;
        a += rnd(-0.16, 0.16);
        const nx = x + Math.cos(a) * st, ny = y + Math.sin(a) * st;
        segs.push([x, y, nx, ny, d, Math.hypot(nx, ny)]);
        x = nx; y = ny; walked += st;
        if (d < 2 && Math.random() < (d ? 0.28 : 0.36)) {
          const rest = (len - walked) * (d ? 0.32 : 0.42);
          if (rest > 3) for (const sg of [-1, 1]) if (Math.random() < 0.8) grow(x, y, a + sg * rnd(0.85, 1.15), rest * rnd(0.6, 1), d + 1);
        }
        if (x < -2 || y < -2 || x > FN || y > FN) break;
      }
    };
    for (let k = 0; k < 9; k++) {
      const top = k % 2 === 0, u = rnd(0.02, 0.62) * FN;
      grow(top ? u : 0, top ? 0 : u, (top ? Math.PI / 2 : 0) + rnd(-0.6, 0.6), rnd(0.3, 0.62) * FN * (1 - (u / FN) * 0.7), 0);
    }
    for (const a of [0.35, 0.8, 1.2]) grow(0, 0, a + rnd(-0.12, 0.12), rnd(0.55, 0.8) * FN, 0);
    const draw = (extra, col, aK) => {
      for (let d = 0; d < 3; d++) {
        g.lineWidth = [1.25, 0.85, 0.6][d] + extra;
        g.lineCap = 'round';
        for (const sg of segs) {
          if (sg[4] !== d) continue;
          const f = clamp(1 - sg[5] / (FN * 0.95), 0, 1);
          if (f <= 0) continue;
          g.strokeStyle = rgba(col, aK * [0.75, 0.6, 0.5][d] * (0.25 + 0.75 * f));
          g.beginPath(); g.moveTo(sg[0], sg[1]); g.lineTo(sg[2], sg[3]); g.stroke();
        }
      }
    };
    if (!dark) draw(1.3, [64, 84, 116], 0.32);
    draw(0, C.frost, 1);
    return c;
  }
  // An icicle, drawn once and stretched to each one's width and length: clear ice, whiter at
  // its root, a highlight down its lit side; outlined in the light.
  function icicleSprite() {
    const w = 24, h = 96, c = mk(w, h), g = c.getContext('2d'), m = w / 2, e = dark ? 1 : 2;
    g.beginPath();
    g.moveTo(e, 0);
    g.quadraticCurveTo(m - (m - e) * 0.3, h * 0.55, m, h - e);
    g.quadraticCurveTo(m + (m - e) * 0.3, h * 0.55, w - e, 0);
    g.closePath();
    const gr = g.createLinearGradient(0, 0, 0, h);
    if (dark) { gr.addColorStop(0, 'rgba(236,244,255,.92)'); gr.addColorStop(1, 'rgba(190,215,250,.3)'); }
    else { gr.addColorStop(0, 'rgba(252,253,255,1)'); gr.addColorStop(1, 'rgba(206,222,244,.8)'); }
    g.fillStyle = gr;
    g.fill();
    if (!dark) { g.strokeStyle = 'rgba(64,84,116,.45)'; g.lineWidth = 2; g.stroke(); }
    g.strokeStyle = 'rgba(255,255,255,.75)';
    g.lineWidth = 2.4; g.lineCap = 'round';
    g.beginPath(); g.moveTo(m - (m - e) * 0.45, 3); g.lineTo(m - (m - e) * 0.12, h * 0.62); g.stroke();
    return c;
  }
  // Round 45 — a star's glint: a bright core, a soft halo and four thin rays (two of them
  // longer), for the stardust on the rims and a press's flare.
  function glintSprite(col, dk) {
    const n = 64, c = mk(n), g = c.getContext('2d'), m = n / 2;
    const core = dk ? mix(col, WHITE, 0.7) : col;
    let gr = g.createRadialGradient(m, m, 0, m, m, m * 0.42);
    gr.addColorStop(0, rgba(core, 1)); gr.addColorStop(0.18, rgba(col, dk ? 0.6 : 0.75)); gr.addColorStop(1, rgba(col, 0));
    g.fillStyle = gr; g.fillRect(0, 0, n, n);
    for (const [a, L, w] of [[0, 1, 2.6], [Math.PI / 2, 0.8, 2.3]]) {
      g.save(); g.translate(m, m); g.rotate(a);
      gr = g.createLinearGradient(-m * L, 0, m * L, 0);
      gr.addColorStop(0, rgba(col, 0)); gr.addColorStop(0.5, rgba(core, 0.95)); gr.addColorStop(1, rgba(col, 0));
      g.fillStyle = gr;
      g.beginPath(); g.moveTo(-m * L, 0); g.lineTo(0, -w); g.lineTo(m * L, 0); g.lineTo(0, w); g.closePath(); g.fill();
      g.restore();
    }
    return c;
  }
  // Round 46 — a star as the eye sees one: a point (the middle eighth), a short glow round it;
  // drawn small. (Round 45 drew a soft dot three times the star's size: through the glass,
  // the larger ones read as flakes of snow.)
  function starPoint(col) {
    const n = 32, c = mk(n), g = c.getContext('2d'), m = n / 2;
    const gr = g.createRadialGradient(m, m, 0, m, m, m);
    gr.addColorStop(0, rgba(mix(col, WHITE, 0.75), 1)); gr.addColorStop(0.12, rgba(mix(col, WHITE, 0.4), 0.95));
    gr.addColorStop(0.24, rgba(col, 0.35)); gr.addColorStop(0.5, rgba(col, 0.08)); gr.addColorStop(1, rgba(col, 0));
    g.fillStyle = gr; g.fillRect(0, 0, n, n);
    return c;
  }
  // Round 45 — noir's vignette: clear in the middle, `col` towards the edges and corners.
  function vigSprite(col, a) {
    const v = mk(160, 100), g = v.getContext('2d');
    g.setTransform(1.6, 0, 0, 1, 0, 0);
    const gr = g.createRadialGradient(50, 50, 26, 50, 50, 80);
    gr.addColorStop(0, rgba(col, 0));
    gr.addColorStop(0.5, rgba(col, a * 0.3));
    gr.addColorStop(1, rgba(col, a));
    g.fillStyle = gr; g.fillRect(0, 0, 100, 100);
    return v;
  }
  // Round 45 — film grain: four tiles of noise, light and dark specks, one shown a frame at a
  // random offset (the grain dances as on film). Made once a palette.
  function grainTiles(dk) {
    const out = [], n = 128;
    for (let k = 0; k < 4; k++) {
      const c = mk(n), g = c.getContext('2d'), im = g.createImageData(n, n), d = im.data;
      for (let i = 0; i < n * n; i++) {
        const v = Math.random(), lt = v > 0.5, a = Math.abs(v - 0.5) * 2;
        const e = lt ? (dk ? 255 : 250) : (dk ? 0 : 20);
        d[i * 4] = d[i * 4 + 1] = d[i * 4 + 2] = e;
        d[i * 4 + 3] = Math.round(Math.pow(a, 2.2) * (lt ? (dk ? 70 : 90) : (dk ? 120 : 70)));
      }
      g.putImageData(im, 0, 0);
      out.push(c);
    }
    return out;
  }
  // The garland's lights: in many colours (red, amber, blue, green, yellow) or warm white.
  const BULBS = [[255, 98, 84], [255, 190, 84], [104, 160, 255], [112, 214, 132], [255, 226, 118]];
  const WARM = [[255, 214, 150], [255, 226, 178], [255, 204, 134], [255, 232, 196], [255, 218, 160]];
  function buildPalette() {
    const t = tint;
    // (A new set: a theme switch's crossfade keeps drawing with the old one meanwhile.)
    sprites = { glow: null, smoke: [], drop: null, spec: null, ink: [], fringe: null, violet: null, ember: null, vig: null, flake: null, crystal: null, frost: [], bulbs: [], warm: [], bokeh: null, icicle: null, twinkle: null, star: null, glint: null, dust: null, grain: [], pts: [], halo: null };
    grainPat = [];
    if (kind === 'water') {
      C = dark ? {
        body: mix(t, WHITE, 0.35), bodyA: 0.13, edge: [3, 8, 14], edgeA: 0.42, hi: mix(t, WHITE, 0.82),
        hiA: 0.9, shadow: BLACK, shA: 0.3, dropIn: mix(t, WHITE, 0.3), inA: 0.05,
        rimA: 0.42, lineA: 0.55, focA: 0.42, wet: mix(t, WHITE, 0.55), wetA: 0.07,
      } : {
        body: mix(t, BLACK, 0.1), bodyA: 0.13, edge: mix(t, BLACK, 0.74), edgeA: 0.5, hi: WHITE,
        hiA: 1, shadow: mix(t, BLACK, 0.75), shA: 0.17, dropIn: mix(t, WHITE, 0.35), inA: 0.04,
        rimA: 0.36, lineA: 0.52, focA: 0.95, wet: mix(t, BLACK, 0.5), wetA: 0.055,
      };
      C.glow = t; C.core = C.hi;
    } else if (kind === 'magic') {
      C = dark ? {
        ink: mix(BLACK, t, 0.08), inkA: 1, poolK: 1.3, lit: mix(t, WHITE, 0.4), litA: 1,
        violet: mix([138, 92, 255], t, 0.25), ember: [255, 128, 64],
      } : {
        ink: mix([16, 11, 24], t, 0.16), inkA: 0.34, poolK: 0.85, lit: mix(t, WHITE, 0.45), litA: 0,
        violet: mix([92, 50, 180], t, 0.2), ember: [208, 90, 38],
      };
      C.glow = t; C.core = C.lit;
    } else if (kind === 'snow') {
      // Round 44 — snow: white tinted by the colour, a cool shade on its lower side; in the
      // light a fine slate line and shadow so it shows on white glass.
      C = dark ? {
        snow: mix(t, WHITE, 0.72), shade: mix(mix(t, [118, 146, 196], 0.55), BLACK, 0.1), crest: WHITE, line: null,
        frost: mix(t, WHITE, 0.62), wire: [34, 46, 40], wireA: 0.85,
      } : {
        snow: mix(t, WHITE, 0.92), shade: mix(t, [156, 176, 210], 0.7), crest: WHITE, line: [64, 84, 116],
        frost: WHITE, wire: [40, 56, 46], wireA: 0.8,
      };
      C.glow = mix(t, WHITE, 0.5); C.core = WHITE;
    } else if (kind === 'stars') {
      // Round 45 — the starry sky: star, the stars in front and the stardust; meteor, a shooting
      // star's head and tail; rim, the glass's faint starlit rim. By day the same in deep
      // indigo, so they show on white glass.
      C = dark ? { star: mix(t, WHITE, 0.82), glow: mix(t, WHITE, 0.3), rim: mix(t, WHITE, 0.45), meteor: mix(t, WHITE, 0.88) }
        : { star: mix(t, [26, 30, 78], 0.62), glow: mix(t, [44, 48, 120], 0.45), rim: mix(t, [30, 34, 80], 0.5), meteor: WHITE };
      C.core = C.star;
    } else if (kind === 'noir') {
      // Round 45 — noir: core, the light on the glass; dust, the motes in the light; scratch, the
      // film's; rain and drop, for rain on the window. By day in greys.
      C = dark ? { core: mix(t, WHITE, 0.55), glow: mix(t, WHITE, 0.4), dust: mix(t, WHITE, 0.65), scratch: [236, 236, 236], rain: mix(t, [200, 204, 214], 0.78), drop: mix(t, [220, 224, 232], 0.8), shade: BLACK, smoke: mix(t, [170, 170, 176], 0.8) }
        : { core: WHITE, glow: mix(t, WHITE, 0.3), dust: [92, 94, 102], scratch: [40, 40, 44], rain: [74, 78, 90], drop: [70, 74, 86], shade: [52, 54, 62], smoke: [84, 84, 92] };
    } else {
      // Round 45 — the storm: core, the glass catching the lightning; rim, the wet rim; rain and
      // drop, the streaks and the splashes (grey-blue in the dark, slate by day).
      C = dark ? { core: mix(t, WHITE, 0.6), glow: t, rim: mix(t, WHITE, 0.3), rain: mix(t, [206, 214, 236], 0.72), drop: mix(t, [222, 230, 246], 0.78) }
        : { core: mix(t, WHITE, 0.35), glow: mix(t, WHITE, 0.2), rim: mix(t, BLACK, 0.15), rain: [74, 84, 106], drop: [70, 82, 104] };
    }
    C.comp = dark ? 'lighter' : 'source-over';
    // The pools' caches hold sprites of the old colours (Round 15 — perf).
    pver++;
    // Soft glow dot.
    sprites.glow = dot(C.glow, mix(C.glow, WHITE, dark ? 0.6 : 0), 64);
    if (kind === 'water') {
      sprites.drop = dropSprite();
      sprites.spec = dot(WHITE, WHITE, 32);
    }
    if (kind === 'snow') {
      sprites.flake = dark ? dot(C.snow, WHITE, 32) : flakeLight();
      sprites.crystal = crystalSprite();
      sprites.frost = [frostSprite(), frostSprite()];
      sprites.bulbs = BULBS.map((c) => dot(c, mix(c, WHITE, 0.7), 48));
      sprites.warm = WARM.map((c) => dot(c, mix(c, WHITE, 0.7), 48));
      sprites.icicle = icicleSprite();
      sprites.bokeh = dark ? dot(C.snow, C.snow, 32) : flakeLight();
      sprites.twinkle = dot(WHITE, WHITE, 16);
    }
    if (kind === 'stars') {
      sprites.star = dot(C.star, dark ? WHITE : C.star, 16);
      sprites.glint = glintSprite(C.star, dark);
      // Round 46 — a point of light (a crisp core, a short glow).
      // (warm white, white, cool white: a ceiling's lights are near white, never coloured.)
      sprites.halo = dot(mix([236, 241, 255], C.star, 0.25), WHITE, 64);
      sprites.pts = dark ? [[255, 236, 210], [255, 255, 255], [208, 224, 255]].map((k) => starPoint(mix(k, C.star, 0.22))) : [starPoint(WHITE)];
    }
    if (kind === 'noir') {
      sprites.dust = dot(C.dust, dark ? mix(C.dust, WHITE, 0.6) : C.dust, 16);
      sprites.vig = vigSprite(dark ? [0, 0, 0] : [22, 22, 26], dark ? 0.92 : 0.5);
      sprites.grain = grainTiles(dark);
    }
    if (kind === 'magic') {
      sprites.ink = [inkSprite(C.ink, 0.62), inkSprite(C.ink, 0.62), inkSprite(C.ink, 0.62)];
      // In the dark the smoke shows by its rims, faintly lit.
      sprites.fringe = inkSprite(C.lit, 0.5);
      sprites.violet = dark ? dot(C.violet, mix(C.violet, WHITE, 0.55), 32) : dot(C.violet, C.violet, 32);
      sprites.ember = dark ? dot(C.ember, mix(C.ember, WHITE, 0.5), 32) : dot(C.ember, C.ember, 32);
      // The vignette: clear in the middle, ink in the corners.
      const v = mk(160, 100), g = v.getContext('2d');
      g.setTransform(1.6, 0, 0, 1, 0, 0);
      const gr = g.createRadialGradient(50, 50, 18, 50, 50, 78);
      gr.addColorStop(0, rgba(C.ink, 0));
      gr.addColorStop(0.55, rgba(C.ink, 0.35));
      gr.addColorStop(1, rgba(C.ink, 0.9));
      g.fillStyle = gr; g.fillRect(0, 0, 100, 100);
      sprites.vig = v;
    }
    // Smoke puffs (the field's fallback without WebGL): soft lumps, a faint lighter fringe.
    sprites.smoke = [];
    const sm = C.ink || C.smoke || mix(BLACK, t, 0.3), fr = C.fringe || mix(t, WHITE, 0.2);
    for (let v = 0; v < 3; v++) {
      const c = mk(96), g = c.getContext('2d');
      let gr = g.createRadialGradient(48, 48, 0, 48, 48, 46);
      gr.addColorStop(0, rgba(sm, 0.34));
      gr.addColorStop(0.45, rgba(sm, 0.2));
      gr.addColorStop(1, rgba(sm, 0));
      g.fillStyle = gr; g.fillRect(0, 0, 96, 96);
      for (let i = 0; i < 7; i++) {
        const a = Math.random() * TAU, d = Math.random() * 16, r = rnd(16, 28);
        const x = 48 + Math.cos(a) * d, y = 48 + Math.sin(a) * d;
        gr = g.createRadialGradient(x, y, 0, x, y, r);
        gr.addColorStop(0, rgba(sm, rnd(0.05, 0.11)));
        gr.addColorStop(1, rgba(sm, 0));
        g.fillStyle = gr; g.fillRect(0, 0, 96, 96);
      }
      for (let i = 0; i < 4; i++) {
        const a = Math.random() * TAU, d = rnd(12, 22), r = rnd(10, 18);
        const x = 48 + Math.cos(a) * d, y = 48 + Math.sin(a) * d;
        gr = g.createRadialGradient(x, y, 0, x, y, r);
        gr.addColorStop(0, rgba(fr, dark ? 0.07 : 0.05));
        gr.addColorStop(1, rgba(fr, 0));
        g.fillStyle = gr; g.fillRect(0, 0, 96, 96);
      }
      sprites.smoke.push(c);
    }
  }

  // ---- panels ----
  // (The calendar ⋯ menu and the "+" menu are panels too: over the sidebar, the sidebar's effect
  // was drawn over them and hid the menu's left side.)
  const SEL = '.glass, .stage, .cal-menu, [data-fx-panel]';
  const TOUCH = !!(window.matchMedia && matchMedia('(hover: none) and (pointer: coarse)').matches);
  let panels = [];
  let refreshAt = 0, modalZ = -1, modalSet = false;
  const pstate = new WeakMap();
  // Round 39 — a sheet, a card or the editor opening or closing never changes the effects in one
  // frame (it read as the effect blinking, or starting over, each time Settings or an event
  // opened or closed). Panels are read every frame while one comes or goes (`fastUntil`; else
  // every 300 ms, as before), from their first faint frame on: a panel over others cuts what is
  // under it as far as it shows (its opacity), and one that went (Settings closes at once, a card)
  // leaves its cut to fade (`gone`). Under an open sheet the panels' effects ease down with its
  // scrim (`ms`, about a third of a second, both ways): to nothing under Settings, whose stronger
  // blur (style.css, Round 39) would show them sharp over a blurred calendar, to a third under
  // the others, as before.
  let fastUntil = 0, sigM = null, sigC = null, sigI = null, sigP = null, sigS = null, sigCm = null, ms = 0, mz = -1, mSet = false;
  const gone = [], GONE = 320, MS = 0.32;
  // How far below a panel's top its first line of text starts (the garland keeps clear of it):
  // the nearest of the first few dozen text nodes that start in its top 40 px (about where their
  // letters start: a fifth of the way down their box).
  const depthOf = new WeakMap();
  function textDepth(el, top) {
    // (Looked up again only when the panel moved or resized, or every 2 s.)
    const r0 = el.getBoundingClientRect(), sig = Math.round(r0.top) + ',' + Math.round(r0.width) + ',' + Math.round(r0.height), now = performance.now();
    const c = depthOf.get(el);
    if (c && c.sig === sig && now - c.t < 2000) return c.v;
    const v = depthNow(el, top);
    depthOf.set(el, { sig, t: now, v });
    return v;
  }
  function depthNow(el, top) {
    const w = document.createTreeWalker(el, NodeFilter.SHOW_TEXT), rg = document.createRange();
    let best = 1e4;
    for (let n = w.nextNode(), k = 0; n && k < 40; n = w.nextNode()) {
      if (!n.data.trim()) continue;
      k++;
      rg.selectNodeContents(n);
      const r = rg.getBoundingClientRect();
      if (r.width > 0 && r.height > 0 && r.top >= top - 2 && r.top < top + 40) best = Math.min(best, r.top + r.height * 0.22 - top);
    }
    return best;
  }
  function refreshPanels() {
    const list = [];
    modalZ = -1;
    const mw = document.querySelector('.modal-wrap.open');
    if (mw) { modalZ = parseInt(getComputedStyle(mw).zIndex) || 60; modalSet = mw.classList.contains('set-wrap'); }
    // Round 32 — the first run on a touch screen: the setup card's backdrop (.onboard) dims and
    // blurs the app under it, and this layer is above everything: the panels under it had their
    // water, ink or sparks drawn over the backdrop, sharp. They have none until the card is gone;
    // the card keeps its own.
    // (Round 43 — on every screen now: the first run can pick an effect (its last step), and
    // the card's backdrop blurs the app on a desktop too.)
    const ob = document.querySelector('.onboard');
    // Round 45 — the first run on a computer (html.ob-wide, ui/onboarding.rs) is a dark stage
    // with no panels of its own; on its look and effect steps it opens a window onto the app
    // (html.ob-peek): then the app's own panels have their effect, seen through it (this layer
    // is clipped to the window, style.css).
    const obWide = !!ob && root.classList.contains('ob-wide'), obPeek = obWide && root.classList.contains('ob-peek');
    for (const el of document.querySelectorAll(SEL)) {
      // Round 24 — the sidebar slide's copies of a panel's look (ui/mod.rs, sbGhost) are not panels.
      if (el.closest('.sb-ghost-layer')) continue;
      if (obWide ? (obPeek ? ob.contains(el) : true) : (ob && !ob.contains(el))) continue;
      let op = 1, z = 0, depth = 0, hidden = false;
      for (let n = el; n && n !== document.body; n = n.parentElement) {
        const cs = getComputedStyle(n);
        if (cs.display === 'none' || cs.visibility === 'hidden') { hidden = true; break; }
        op *= parseFloat(cs.opacity);
        const zi = parseInt(cs.zIndex);
        if (!isNaN(zi) && cs.position !== 'static' && zi > z) z = zi;
        depth++;
      }
      if (hidden || !(op > 0.02)) continue;
      const r = parseFloat(getComputedStyle(el).borderTopLeftRadius) || 0;
      // The little panels of the preview keep their effects inside it.
      const box = el.closest('.fx-preview');
      // …and inside the pane the preview scrolls in (Settings).
      let sc = null;
      for (let n = box && box.parentElement; n && n !== document.body; n = n.parentElement) {
        const o = getComputedStyle(n).overflowY;
        if (o === 'auto' || o === 'scroll') { sc = n; break; }
      }
      list.push({ el, op, z, depth, r, box, sc, br: box ? parseFloat(getComputedStyle(box).borderTopLeftRadius) || 0 : 0 });
    }
    list.sort((a, b) => a.z - b.z || a.depth - b.depth);
    // Round 44 — the garland's panel: in the app the calendar (it hangs over the row of day names,
    // where it covers nothing; along the toolbar it hid the tops of its buttons), or without one
    // the highest panel on the lowest layer (never a sheet, card or menu over it); on each little
    // stage its wider panel.
    if (kind === 'snow' && cfg.garland) {
      const best = new Map();
      for (const q of list) {
        if (!q.box && q.el.closest('.modal-wrap, .event-card, .inspector, .palette-wrap, .cal-menu')) continue;
        const r = q.el.getBoundingClientRect();
        if (r.width < 120) continue;
        const k = q.box || null, b = best.get(k), st = !q.box && q.el.classList.contains('stage');
        if (!b || (st && !b.st) || (!b.st && (q.z < b.z || (q.z === b.z && (r.top < b.top - 4 || (Math.abs(r.top - b.top) <= 4 && r.width > b.w)))))) best.set(k, { q, z: q.z, top: r.top, w: r.width, st });
      }
      for (const b of best.values()) { b.q.gar = true; b.q.gclear = textDepth(b.q.el, b.top); }
    }
    // (The icicles keep clear of each panel's first line of text too.)
    if (kind === 'snow' && cfg.icicles && cfg.edges) {
      for (const q of list) {
        if (q.box) continue;
        const r = q.el.getBoundingClientRect();
        q.tclear = q.gclear !== undefined ? q.gclear : textDepth(q.el, r.top);
      }
    }
    // (A panel that cut what was under it and is gone now: its cut fades. Round 39.)
    const now = performance.now();
    for (const p of panels) if (p.cut && p.w > 0 && !list.some((q) => q.el === p.el)) gone.push({ x: p.x, y: p.y, w: p.w, h: p.h, rr: p.rr, a: p.cut, t: now });
    panels = list;
  }
  // Round 39 — what comes or goes over the app, looked at every frame (five look-ups). (Verifier:
  // also Settings' page, new with each tab and fading in — .set-content, in-fade — so the little
  // stage's panels in Effects follow its fade frame by frame; read every 300 ms, their ink came in
  // at a step a third of a second after the tab opened.)
  function overlaysMoved(now) {
    const m = document.querySelector('.modal-wrap.open'), c = document.querySelector('.event-card'), i = document.querySelector('.inspector.open'), p = document.querySelector('.palette-wrap.open');
    const sc = m && m.querySelector('.set-content'), cm = document.querySelector('.cal-menu');
    if (m === sigM && c === sigC && i === sigI && p === sigP && sc === sigS && cm === sigCm) return false;
    sigM = m; sigC = c; sigI = i; sigP = p; sigS = sc; sigCm = cm;
    fastUntil = now + 750;
    return true;
  }
  // Rounded rectangle, walked by length along its border (clockwise from the top-left).
  function shape(p, rc) {
    p.x = rc.left; p.y = rc.top; p.w = rc.width; p.h = rc.height;
    p.rr = Math.max(0, Math.min(p.r, p.w / 2, p.h / 2));
    p.a = p.w - 2 * p.rr; p.b = p.h - 2 * p.rr; p.q = Math.PI * p.rr / 2;
    p.P = 2 * p.a + 2 * p.b + 4 * p.q;
  }
  const PT = { x: 0, y: 0, nx: 0, ny: 0 };
  // Round 24 — lengths along the border start where the top edge ends, at the top right corner
  // (they once started at the top left): what lies along the top, the right side and the bottom
  // keeps its place when the panel's left edge moves (the sidebar sliding in or out), and a
  // length past half the way round (s > P / 2) is the way back from there (see `follow`).
  function at(p, s, o) {
    const P = p.P, r = p.rr, a = p.a, b = p.b, q = p.q;
    s = (((s + a) % P) + P) % P;
    let t;
    if (s < a) { o.x = p.x + r + s; o.y = p.y; o.nx = 0; o.ny = -1; return o; } s -= a;
    if (s < q) { t = s / r - Math.PI / 2; o.nx = Math.cos(t); o.ny = Math.sin(t); o.x = p.x + p.w - r + r * o.nx; o.y = p.y + r + r * o.ny; return o; } s -= q;
    if (s < b) { o.x = p.x + p.w; o.y = p.y + r + s; o.nx = 1; o.ny = 0; return o; } s -= b;
    if (s < q) { t = s / r; o.nx = Math.cos(t); o.ny = Math.sin(t); o.x = p.x + p.w - r + r * o.nx; o.y = p.y + p.h - r + r * o.ny; return o; } s -= q;
    if (s < a) { o.x = p.x + p.w - r - s; o.y = p.y + p.h; o.nx = 0; o.ny = 1; return o; } s -= a;
    if (s < q) { t = s / r + Math.PI / 2; o.nx = Math.cos(t); o.ny = Math.sin(t); o.x = p.x + r + r * o.nx; o.y = p.y + p.h - r + r * o.ny; return o; } s -= q;
    if (s < b) { o.x = p.x; o.y = p.y + p.h - r - s; o.nx = -1; o.ny = 0; return o; } s -= b;
    t = Math.min(s, q) / (r || 1) + Math.PI; o.nx = Math.cos(t); o.ny = Math.sin(t); o.x = p.x + r + r * o.nx; o.y = p.y + r + r * o.ny; return o;
  }
  const rrect = (x, y, w, h, r) => {
    ctx.beginPath();
    ctx.moveTo(x + r, y);
    ctx.arcTo(x + w, y, x + w, y + h, r);
    ctx.arcTo(x + w, y + h, x, y + h, r);
    ctx.arcTo(x, y + h, x, y, r);
    ctx.arcTo(x, y, x + w, y, r);
    ctx.closePath();
  };
  const rrPath = (p, inset) => {
    const i = inset || 0;
    rrect(p.x + i, p.y + i, p.w - 2 * i, p.h - 2 * i, Math.max(0, p.rr - i));
  };
  // Points of a stretch of border [s0, s1] (offset outwards by `off(i, n)` pixels).
  const pts = new Float32Array(2 * 400);
  function trace(p, s0, s1, step, off) {
    const len = s1 - s0;
    const n = clamp(Math.ceil(len / step), 2, 399);
    for (let i = 0; i <= n; i++) {
      at(p, s0 + (len * i) / n, PT);
      const o = off ? off(i, n) : 0;
      pts[2 * i] = PT.x + PT.nx * o;
      pts[2 * i + 1] = PT.y + PT.ny * o;
    }
    return n;
  }
  function strokeRange(n, from, to) {
    ctx.beginPath();
    ctx.moveTo(pts[2 * from], pts[2 * from + 1]);
    for (let i = from + 1; i <= to; i++) ctx.lineTo(pts[2 * i], pts[2 * i + 1]);
    ctx.stroke();
  }
  // A light that runs around the rim: a gradient whose bright spots move.
  function rimShimmer(p, col, base, peak, speed, lw) {
    const ph = (T * speed + p.seed) % 1;
    // Round 24 — from the right end, over a width that eases to the panel's (p.gw): its lights
    // drift on when the panel's width changes, never jump.
    const gw = p.gw || p.w;
    const g = ctx.createLinearGradient(p.x + p.w - gw, p.y, p.x + p.w, p.y + p.h);
    const spots = [[ph, peak], [(ph + 0.47) % 1, peak * 0.6]];
    const stops = [];
    for (const [c, a] of spots) {
      for (const d of [-0.14, 0, 0.14]) {
        const x = c + d;
        if (x >= 0 && x <= 1) stops.push([x, d === 0 ? a : base]);
      }
    }
    stops.push([0, base], [1, base]);
    stops.sort((a, b) => a[0] - b[0]);
    for (const [x, a] of stops) g.addColorStop(x, rgba(col, a));
    ctx.strokeStyle = g;
    ctx.lineWidth = lw;
    rrPath(p, 0.5);
    ctx.stroke();
  }

  // A sprite centred on (x, y), turned by `rot` (no save / restore: cheaper).
  function blit(img, x, y, rx, ry, rot) {
    const c = Math.cos(rot) * dpr, n = Math.sin(rot) * dpr;
    ctx.setTransform(c, n, -n, c, x * dpr, y * dpr);
    ctx.drawImage(img, -rx, -ry, rx * 2, ry * 2);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }

  // A soft strand through points P (x0, y0, x1, y1 …), as a filled outline whose width runs
  // from w0 at the first point to w1 at the last. SL keeps its left side (for a lit edge).
  const SL = new Float32Array(2 * 64), SR = new Float32Array(2 * 64);
  function strandPath(P, w0, w1) {
    const n = Math.min(64, P.length >> 1);
    for (let i = 0; i < n; i++) {
      const i0 = i > 0 ? i - 1 : 0, i1 = i < n - 1 ? i + 1 : n - 1;
      let tx = P[2 * i1] - P[2 * i0], ty = P[2 * i1 + 1] - P[2 * i0 + 1];
      const l = Math.hypot(tx, ty) || 1;
      tx /= l; ty /= l;
      const hw = 0.5 * (w0 + ((w1 - w0) * i) / (n - 1 || 1));
      SL[2 * i] = P[2 * i] - ty * hw; SL[2 * i + 1] = P[2 * i + 1] + tx * hw;
      SR[2 * i] = P[2 * i] + ty * hw; SR[2 * i + 1] = P[2 * i + 1] - tx * hw;
    }
    ctx.beginPath();
    ctx.moveTo(SL[0], SL[1]);
    for (let i = 1; i < n; i++) ctx.lineTo(SL[2 * i], SL[2 * i + 1]);
    for (let i = n - 1; i >= 0; i--) ctx.lineTo(SR[2 * i], SR[2 * i + 1]);
    ctx.closePath();
    return n;
  }
  // Ink strand: a faint wide body, a denser middle, a dark core; in the dark a lit edge.
  function inkStrand(P, w0, w1, a) {
    if (P.length < 6 || a <= 0.003) return;
    ctx.globalCompositeOperation = 'source-over';
    ctx.fillStyle = rgba(C.ink, 0.07 * a);
    strandPath(P, w0 * 2.6, w1 * 2.2 + 1);
    ctx.fill();
    ctx.fillStyle = rgba(C.ink, 0.13 * a);
    strandPath(P, w0 * 1.4, w1 * 1.1 + 0.5);
    ctx.fill();
    ctx.fillStyle = rgba(C.ink, 0.22 * a);
    const n = strandPath(P, w0 * 0.6, w1 * 0.45 + 0.2);
    ctx.fill();
    if (C.litA > 0) {
      ctx.globalCompositeOperation = 'lighter';
      ctx.strokeStyle = rgba(C.lit, 0.3 * a * C.litA);
      ctx.lineWidth = 0.8;
      ctx.beginPath();
      ctx.moveTo(SL[0], SL[1]);
      for (let i = 1; i < n; i++) ctx.lineTo(SL[2 * i], SL[2 * i + 1]);
      ctx.stroke();
      ctx.globalCompositeOperation = 'source-over';
    }
  }

  // ---- ambient, per panel ----
  function stateOf(p) {
    let s = pstate.get(p.el);
    if (!s || s.kind !== kind) {
      s = { kind, flows: [], parts: [], arcs: [], drops: [], res: [], falls: [], ghosts: [], spill: [], acc: 0, acc2: 0, seed: Math.random() };
      pstate.set(p.el, s);
    }
    p.seed = s.seed;
    return s;
  }
  // Round 19 — what lives along a panel stays with it. The loose bits drawn at page positions
  // (Black magic's tendrils and motes, the storm's sparks, falling drops) move with the nearest
  // side of their panel when it moves or changes size: the sidebar sliding away, the calendar
  // widening after it, a window resize. Before, they stayed where they were born, and the
  // calendar's old left edge left its tendrils over the schedule for seconds. (Drops on the
  // glass, the film and the arcs are placed along the panel already.)
  // Round 24 — `near`: while the sidebar slides, only what is near a side that moves goes with
  // it (what lies along the top or the bottom stays where it is: those edges stand still); and
  // what is placed by its length along the border keeps its place when that length changes
  // (lengths from the top right corner, `at`; the way back past half of it).
  function follow(p, s, near) {
    const o = s.rc, P0 = s.P;
    if (o && o[0] === p.x && o[1] === p.y && o[2] === p.w && o[3] === p.h) return;
    s.rc = [p.x, p.y, p.w, p.h]; s.P = p.P;
    if (!o) return;
    if (P0 && Math.abs(P0 - p.P) > 0.01) for (const list of [s.flows, s.arcs]) for (const q of list) {
      if (q.s === undefined) continue;
      let v = ((q.s % P0) + P0) % P0;
      if (v > P0 / 2) v += p.P - P0;
      q.s = ((v % p.P) + p.P) % p.P;
    }
    const dl = p.x - o[0], dr = p.x + p.w - o[0] - o[2], dt = p.y - o[1], db = p.y + p.h - o[1] - o[3];
    // (Round 44: the snow on its top falls off when the top moves or changes width; the bottom
    // moving leaves it be — a phone's toolbars come and go.)
    if (kind === 'snow' && cfg.spill && Math.abs(dl) + Math.abs(dr) + Math.abs(dt) > 2) spill(p, s, o);
    const mx = o[0] + o[2] / 2, my = o[1] + o[3] / 2, D = 90;
    for (const list of [s.parts, s.arcs, s.falls]) {
      for (const q of list) {
        if (q.x === undefined) continue;
        const dx = !near ? (q.x < mx ? dl : dr) : Math.abs(q.x - o[0]) < D ? dl : Math.abs(q.x - o[0] - o[2]) < D ? dr : 0;
        const dy = !near ? (q.y < my ? dt : db) : Math.abs(q.y - o[1]) < D ? dt : Math.abs(q.y - o[1] - o[3]) < D ? db : 0;
        q.x += dx; q.y += dy;
        // A tendril moves whole, with its head.
        if (q.P) for (let i = 0; i < q.P.length; i += 2) { q.P[i] += dx; q.P[i + 1] += dy; }
      }
    }
  }

  // Water. Along the border lies a thin film of water with a little thickness: thicker low
  // down where it gathers, lumps of it trickling down the sides. Its slopes catch the light
  // (a fine highlight), its inner edge refracts (a fine dark line). On the glass near the
  // sides, drops condense, grow, slide down in little runs, leave a wet trail and smaller
  // drops behind, merge when they touch, and join the film (or drip off) at the bottom.
  const EN = 1400;
  const ex = new Float32Array(EN + 2), ey = new Float32Array(EN + 2), enx = new Float32Array(EN + 2), eny = new Float32Array(EN + 2);
  const SP = new Float32Array(EN + 2);
  const eth = new Float32Array(EN + 2), hOut = new Float32Array(EN + 2), hIn = new Float32Array(EN + 2), tq = new Float32Array(EN + 2), ox = new Float32Array(EN + 2), oy = new Float32Array(EN + 2);
  // Strokes the stretches of the polyline (xs, ys) whose value (0–1) rounds to each level.
  function levels(n, xs, ys, val, col, alphas, lw) {
    const L = alphas.length;
    ctx.lineWidth = lw;
    for (let b = 1; b <= L; b++) {
      ctx.beginPath();
      let pen = false, any = false;
      for (let i = 1; i <= n; i++) {
        const q = Math.min(L, Math.round(((val[i - 1] + val[i]) / 2) * L));
        if (q === b) {
          if (!pen) ctx.moveTo(xs[i - 1], ys[i - 1]);
          ctx.lineTo(xs[i], ys[i]);
          pen = true; any = true;
        } else pen = false;
      }
      if (any) { ctx.strokeStyle = rgba(col, alphas[b - 1]); ctx.stroke(); }
    }
  }
  function newFlow(p) {
    let s0 = Math.random() * p.P;
    at(p, s0, PT);
    if (PT.ny > 0.6) { s0 = Math.random() * p.P; at(p, s0, PT); }
    return { s: s0, dir: Math.random() < 0.5 ? -1 : 1, v: 0, amp: rnd(2, 3.8) * K.size, len: rnd(18, 40) * K.size, t: -rnd(0, 1.5), life: rnd(6, 12), e: 0, dn: 1, ny: 0, x: false };
  }
  function waterEdge(p, s, dt, A) {
    const want = Math.max(1, Math.round((p.P / 650) * (0.35 + 0.65 * K.dens)));
    let base = 0;
    for (const f of s.flows) if (!f.x) base++;
    for (; base < want; base++) s.flows.push(newFlow(p));
    for (let i = s.flows.length - 1; i >= 0; i--) {
      const f = s.flows[i];
      f.t += dt * K.spd;
      if (f.t > f.life) {
        // A drop's water spreads out and is gone; a trickle starts again somewhere else.
        if (f.x || base > want) { s.flows.splice(i, 1); if (!f.x) base--; } else Object.assign(f, newFlow(p));
        continue;
      }
      at(p, f.s, PT);
      // Gravity pulls it down the sides (the border's tangent points down by nx); along the
      // top and bottom it only drifts, so it gathers low down and in the bottom corners.
      const vt = f.dir * 10 + 78 * PT.nx;
      f.v += (vt - f.v) * Math.min(1, dt * 2.5);
      f.s = (((f.s + f.v * dt * K.spd) % p.P) + p.P) % p.P;
      f.e = Math.min(1, Math.max(0, f.t) / 1.2, (f.life - f.t) / 1.6);
      f.dn = f.v >= 0 ? 1 : -1;
      f.ny = PT.ny;
    }
    // Round 24 — sampled every few pixels from the top right corner both ways round (`at`), so
    // its ripples keep their places along the top, the right side and the bottom.
    const half = p.P / 2, step = Math.max(Math.min(5, p.P / 16), p.P / (EN - 4)), sz = K.size, ph = s.seed * 7;
    let n = 0;
    SP[0] = -half;
    for (let k = Math.floor(-half / step) + 1; k * step < half - 0.5; k++) SP[++n] = k * step;
    SP[++n] = half;
    for (let i = 0; i <= n; i++) {
      const sp = SP[i];
      at(p, sp, PT);
      const down = Math.max(0, PT.ny);
      let th = (0.9 + 1.9 * down) * sz + (0.28 * Math.sin(sp * 0.05 - T * 1.9 + ph) + 0.2 * Math.sin(sp * 0.13 + T * 2.6)) * sz * (0.5 + 0.5 * down);
      for (const f of s.flows) {
        if (f.e <= 0) continue;
        let d = sp - f.s;
        d -= p.P * Math.round(d / p.P);
        const u = d * f.dn, wid = f.len * (1 + Math.max(0, f.ny) * 0.8) * (u > 0 ? 0.45 : 1);
        if (Math.abs(u) < wid * 3) th += f.amp * f.e * Math.exp(-(u * u) / (wid * wid));
      }
      ex[i] = PT.x; ey[i] = PT.y; enx[i] = PT.nx; eny[i] = PT.ny; eth[i] = Math.max(0.35, th * K.edge);
    }
    // The film itself.
    ctx.beginPath();
    ctx.moveTo(ex[0] + enx[0] * 0.5, ey[0] + eny[0] * 0.5);
    for (let i = 1; i <= n; i++) ctx.lineTo(ex[i] + enx[i] * 0.5, ey[i] + eny[i] * 0.5);
    for (let i = n; i >= 0; i--) ctx.lineTo(ex[i] - enx[i] * eth[i], ey[i] - eny[i] * eth[i]);
    ctx.closePath();
    ctx.fillStyle = rgba(C.body, C.bodyA * A);
    ctx.fill();
    // Where it catches the light: the outer slope facing up, the inner slope facing down,
    // and the slopes of the trickles; thicker water shines more.
    for (let i = 0; i <= n; i++) {
      const a = i > 0 ? i - 1 : n - 1, b = i < n ? i + 1 : 1;
      const slope = (eth[b] - eth[a]) / (2 * step);
      const face = enx[i] * LX + eny[i] * LY;
      const along = -eny[i] * LX + enx[i] * LY;
      const tf = clamp((eth[i] - 0.5 * sz) / (2.6 * sz), 0, 1);
      const gl = Math.max(0, -slope * along) * 2.4;
      hOut[i] = clamp((face > 0 ? face * face : 0) * (0.3 + 0.7 * tf) + gl, 0, 1);
      hIn[i] = clamp((face < 0 ? face * face : 0) * tf * 0.95 + Math.max(0, slope * along) * 1.6 * tf, 0, 1);
    }
    ctx.lineCap = 'round'; ctx.lineJoin = 'round';
    // The fine dark line where its inner edge bends the light.
    for (let i = 0; i <= n; i++) { ox[i] = ex[i] - enx[i] * eth[i]; oy[i] = ey[i] - eny[i] * eth[i]; tq[i] = clamp((eth[i] - 0.4 * sz) / (3 * sz), 0, 1); }
    levels(n, ox, oy, tq, C.edge, [0.1 * A * C.edgeA / 0.42, 0.2 * A * C.edgeA / 0.42, 0.32 * A * C.edgeA / 0.42], 0.9);
    // The highlights.
    const hA = C.hiA * Math.min(1, A);
    for (let i = 0; i <= n; i++) { ox[i] = ex[i] - enx[i] * eth[i] * 0.28; oy[i] = ey[i] - eny[i] * eth[i] * 0.28; }
    levels(n, ox, oy, hOut, C.hi, [0.14 * hA, 0.3 * hA, 0.5 * hA, 0.78 * hA], 1);
    for (let i = 0; i <= n; i++) { ox[i] = ex[i] - enx[i] * eth[i] * 0.72; oy[i] = ey[i] - eny[i] * eth[i] * 0.72; }
    levels(n, ox, oy, hIn, C.hi, [0.12 * hA, 0.26 * hA, 0.44 * hA, 0.66 * hA], 1);
    // A sharp glint on a trickle that faces the light.
    for (const f of s.flows) {
      if (f.e < 0.3) continue;
      at(p, f.s, PT);
      const face = PT.nx * LX + PT.ny * LY;
      const tw = 0.65 + 0.35 * Math.sin(rt * 3.1 + f.len);
      const g = (0.35 + 0.65 * Math.abs(face)) * f.e * tw * Math.min(1, A);
      const o = (f.amp + 0.7) * (face > 0 ? 0.3 : 0.7);
      const r = (1.6 + f.amp * 0.6);
      ctx.globalAlpha = clamp(g * 0.85, 0, 1);
      ctx.drawImage(sprites.spec, PT.x - PT.nx * o - r, PT.y - PT.ny * o - r, r * 2, r * 2);
    }
    ctx.globalAlpha = 1;
  }
  // Where the bottom edge is at x (panel-relative), as a length along the border.
  const sBottom = (p, xr) => p.q + p.b + p.q + clamp(p.w - p.rr - xr, 0, p.a);
  function waterDrops(p, s, dt, A) {
    // Edge width: how far in from the sides drops form; rain: how many.
    const band = Math.min(30, p.w * 0.12) * Math.sqrt(K.size) * K.edge;
    const room = clamp(p.h / 420, 0.25, 1.4);
    const cap = Math.round(13 * K.dens * room * K.rain);
    const sz = K.size;
    // The glass is already wet when the effect starts: drops of every size.
    if (!s.seeded) { s.seeded = true; s.acc = cap * 0.7; }
    const first = s.acc > 2;
    s.acc += dt * K.spd * K.dens * room * 1.1 * K.rain;
    while (s.acc > 1) {
      s.acc -= 1;
      if (s.drops.length >= cap || p.h < 44 || p.w < 60) continue;
      const max = rnd(2.8, 7) * sz;
      s.drops.push({
        side: Math.random() < 0.5 ? 0 : 1, u: rnd(3, band), y: rnd(Math.max(p.rr * 0.7, 6), p.h * (first ? 0.9 : 0.72)),
        r: first ? rnd(0.5, 1) * max : rnd(0.9, 1.8) * sz, max, grow: rnd(0.15, 0.4), t: first ? rnd(0, 0.6) : 0,
        slide: false, v: 0, hold: 0, ph: Math.random() * TAU, tr: [], lay: 0, tc: 0,
      });
    }
    const rs = 4.4 * sz, bottom = p.h - Math.max(5, p.rr * 0.45);
    const X = (side, u) => (side ? p.x + p.w - u : p.x + u);
    const ds = s.drops, res = s.res;
    for (let i = ds.length - 1; i >= 0; i--) {
      const d = ds[i], st = dt * K.spd;
      d.t += st;
      if (!d.slide) {
        if (d.r < d.max) d.r = Math.min(d.max, d.r + d.grow * st);
        if (d.r >= rs) d.slide = true;
      } else {
        // Stick and slip: a drop runs, catches on the glass for a moment, runs on.
        if (d.hold > 0) { d.hold -= st; d.v *= Math.max(0, 1 - st * 10); }
        else {
          d.v += (14 + (d.r - rs * 0.8) * 20 - d.v) * Math.min(1, st * 4);
          if (Math.random() < st * 0.7) d.hold = rnd(0.08, 0.45);
        }
        const dy = d.v * st;
        d.y += dy;
        d.u = clamp(d.u + Math.sin(d.t * 1.7 + d.ph) * 3 * st, 2, band + 6);
        d.r = Math.max(rs * 0.72, d.r - dy * 0.006);
        d.lay += dy;
        if (d.lay > 11) {
          d.lay = 0;
          if (res.length < 70) res.push({ side: d.side, u: d.u + rnd(-0.6, 0.6), y: d.y - d.r * 0.9, r: d.r * rnd(0.16, 0.3), t: 0, life: rnd(3, 7) });
        }
        const tr = d.tr;
        if (!tr.length || d.y - tr[tr.length - 1] > 4) { tr.push(d.u, d.y); if (tr.length > 80) tr.splice(0, 2); }
        // The trail dries from its far end.
        d.tc += st;
        if (d.tc > 0.2 && tr.length > 4) { d.tc = 0; tr.splice(0, 2); }
        // Smaller drops on its way join it.
        for (let j = res.length - 1; j >= 0; j--) {
          const q = res[j];
          if (q.side === d.side && Math.abs(q.u - d.u) < d.r && Math.abs(q.y - d.y) < d.r) {
            d.r = Math.min(9 * sz, Math.cbrt(d.r ** 3 + q.r ** 3));
            res.splice(j, 1);
          }
        }
      }
      if (d.y + d.r > bottom) {
        // Into the film along the bottom; now and then one drips off.
        const f = newFlow(p);
        Object.assign(f, { s: sBottom(p, d.side ? p.w - d.u : d.u), amp: d.r * 0.7, len: d.r * 5, t: 0.6, life: rnd(2.5, 4), x: true });
        if (s.flows.length < 12) s.flows.push(f);
        if (Math.random() < 0.3 && s.falls.length < 8) s.falls.push({ x: X(d.side, d.u), y: p.y + p.h + d.r * 0.3, vy: 12, r: d.r * 0.85, t: 0 });
        if (d.tr.length >= 4) s.ghosts.push({ side: d.side, tr: d.tr, r: d.r, a: 1 });
        ds.splice(i, 1);
      }
    }
    // Drops that touch merge into one (the volume adds up).
    for (let i = 0; i < ds.length; i++) {
      for (let j = i + 1; j < ds.length; j++) {
        const a = ds[i], b = ds[j];
        if (a.side !== b.side) continue;
        const du = a.u - b.u, dy = a.y - b.y, rr = (a.r + b.r) * 0.82;
        if (du * du + dy * dy < rr * rr) {
          const va = a.r ** 3, vb = b.r ** 3, k = vb / (va + vb);
          a.u += (b.u - a.u) * k; a.y += (b.y - a.y) * k;
          a.r = Math.min(9 * sz, Math.cbrt(va + vb));
          a.max = Math.max(a.max, b.max);
          a.slide = a.slide || b.slide || a.r >= rs;
          a.v = Math.max(a.v, b.v);
          a.t = Math.max(a.t, b.t);
          if (b.tr.length > a.tr.length) a.tr = b.tr;
          ds.splice(j, 1); j--;
        }
      }
    }
    // Wet trails.
    ctx.lineCap = 'round'; ctx.lineJoin = 'round';
    const trail = (side, tr, hy, r, a) => {
      if (tr.length < 4) return;
      const g = ctx.createLinearGradient(0, p.y + tr[1], 0, p.y + hy);
      g.addColorStop(0, rgba(C.wet, 0));
      g.addColorStop(1, rgba(C.wet, C.wetA * a));
      ctx.strokeStyle = g;
      ctx.lineWidth = r * 0.9;
      ctx.beginPath();
      ctx.moveTo(X(side, tr[0]), p.y + tr[1]);
      for (let j = 2; j < tr.length; j += 2) ctx.lineTo(X(side, tr[j]), p.y + tr[j + 1]);
      ctx.stroke();
    };
    for (let i = s.ghosts.length - 1; i >= 0; i--) {
      const g = s.ghosts[i];
      g.a -= dt * 0.7;
      if (g.a <= 0) { s.ghosts.splice(i, 1); continue; }
      trail(g.side, g.tr, g.tr[g.tr.length - 1], g.r, g.a * A);
    }
    for (const d of ds) if (d.slide) trail(d.side, d.tr, d.y, d.r, A);
    // Small drops left behind, drying.
    const dk = 1 / DROP;
    for (let i = res.length - 1; i >= 0; i--) {
      const q = res[i];
      q.t += dt * K.spd;
      if (q.t > q.life) { res.splice(i, 1); continue; }
      const k = q.t / q.life, r = q.r * (1 - 0.4 * k) * dk;
      ctx.globalAlpha = clamp(Math.min(1, (1 - k) * 2.5) * 0.9 * A, 0, 1);
      ctx.drawImage(sprites.drop, X(q.side, q.u) - r, p.y + q.y - r, r * 2, r * 2);
    }
    for (const d of ds) {
      const rx = d.r * dk, st = d.slide ? 1 + Math.min(0.22, d.v / 170) : 1;
      ctx.globalAlpha = clamp(Math.min(1, d.t * 1.2) * A, 0, 1);
      ctx.drawImage(sprites.drop, X(d.side, d.u) - rx, p.y + d.y - rx * (2 * st - 1), rx * 2, rx * 2 * st);
    }
    for (let i = s.falls.length - 1; i >= 0; i--) {
      const f = s.falls[i];
      f.t += dt;
      f.vy += 900 * dt; f.y += f.vy * dt;
      if (f.t > 0.9 || f.y > H + 20) { s.falls.splice(i, 1); continue; }
      const rx = f.r * dk, st = 1 + Math.min(0.7, f.vy / 700);
      ctx.globalAlpha = clamp(Math.min(1, (0.9 - f.t) * 3) * A, 0, 1);
      ctx.drawImage(sprites.drop, f.x - rx, f.y - rx * st, rx * 2, rx * 2 * st);
    }
    ctx.globalAlpha = 1;
  }
  function water(p, s, dt, A) {
    ctx.globalCompositeOperation = 'source-over';
    waterEdge(p, s, dt, A);
    waterDrops(p, s, dt, A);
  }

  // Black magic: dark ink pooled along the border (heavier low down and in the corners, its
  // pools slowly moving), a dark seam, slow tendrils curling out of it, and now and then a
  // faint violet or ember spark rising from the edge.
  // Round 15 — perf: the pooled ink along a border is some 150 soft sprites on a big panel
  // (about 300 a frame in all, and as many lit fringes in the dark), and it changes by a
  // fraction of a pixel a frame. It is drawn into a cache — bands along the border, a layer
  // for the ink and one for the lit fringes — every third frame (at once when the panel
  // moves, resizes or fades), and laid down from there in a few copies in between: the same
  // sprites at the same places, blended the same way (ink over, fringes added), pixel for
  // pixel where they are drawn.
  const POOL_EVERY = 3;
  let pcache = new WeakMap(), pver = 0;
  // The sprites of one panel's pools: [x, y, rx, ry, rot, alpha, sprite] and the fringes'.
  const POOLS = new Float32Array(300 * 7), FRINGES = new Float32Array(120 * 6);
  let npools = 0, nfr = 0;
  function poolSprites(p, s, ia, A) {
    // Round 24 — at fixed steps from the top right corner both ways round (`at`), each pool
    // numbered by its place: those along the top, the right side and the bottom stay as they are
    // when the panel's left edge moves.
    const step = Math.max(22 * K.size, p.P / 296);
    const k0 = Math.ceil(-p.P / 2 / step - 0.5), k1 = Math.floor(p.P / 2 / step - 0.5);
    let nf = 0, n = 0;
    for (let k = k0; k <= k1 && n < 300; k++, n++) {
      const s0 = (k + 0.5) * step, i = n;
      at(p, s0 + Math.sin(T * 0.11 + k * 1.7 + s.seed * 9) * step * 0.5, PT);
      const w = 0.5 + 0.5 * Math.sin(s0 * 0.0105 + T * 0.085 + s.seed * 6) * Math.cos(s0 * 0.0043 - T * 0.055 + s.seed * 3);
      const pool = clamp(w * w * 0.95 + 0.3 * Math.max(0, PT.ny) + 0.6 * Math.abs(PT.nx * PT.ny), 0, 1);
      const r = (10 + 30 * pool) * K.size * K.edge;
      const off = r * 0.2 - 1;
      const rot = Math.atan2(PT.ny, PT.nx) + Math.PI / 2 + Math.sin(T * 0.07 + k) * 0.6;
      const k7 = i * 7;
      POOLS[k7] = PT.x + PT.nx * off; POOLS[k7 + 1] = PT.y + PT.ny * off; POOLS[k7 + 2] = r * 1.55; POOLS[k7 + 3] = r; POOLS[k7 + 4] = rot;
      POOLS[k7 + 5] = clamp((0.14 + 0.5 * pool) * ia * C.poolK, 0, 1); POOLS[k7 + 6] = ((k % 3) + 3) % 3;
      if (C.litA > 0 && pool > 0.35 && nf < 120) {
        const o = off + r * 0.55, j = nf * 6;
        FRINGES[j] = PT.x + PT.nx * o; FRINGES[j + 1] = PT.y + PT.ny * o; FRINGES[j + 2] = r * 0.8 * 1.4; FRINGES[j + 3] = r * 0.8; FRINGES[j + 4] = rot + 1.3;
        FRINGES[j + 5] = clamp((pool - 0.35) * 0.22 * A, 0, 1);
        nf++;
      }
    }
    npools = n; nfr = nf;
  }
  // Draws sprites (B: POOLS or FRINGES, n of them, `st` numbers each) on g, whose top left is page
  // device pixel (dx, dy); only those reaching into the device rect R (or all, R null). BB:
  // grown to the device box they cover (within R).
  const BB = [0, 0, 0, 0];
  function spritesOn(g, B, n, st, imgs, dx, dy, R) {
    for (let i = 0; i < n; i++) {
      const k = i * st, x = B[k] * dpr, y = B[k + 1] * dpr;
      if (R) {
        const e = Math.hypot(B[k + 2], B[k + 3]) * dpr + 2;
        if (x + e < R[0] || x - e > R[2] || y + e < R[1] || y - e > R[3]) continue;
        if (x - e < BB[0]) BB[0] = x - e;
        if (y - e < BB[1]) BB[1] = y - e;
        if (x + e > BB[2]) BB[2] = x + e;
        if (y + e > BB[3]) BB[3] = y + e;
      }
      const c = Math.cos(B[k + 4]) * dpr, sn = Math.sin(B[k + 4]) * dpr;
      g.globalAlpha = B[k + 5];
      g.setTransform(c, sn, -sn, c, x - dx, y - dy);
      g.drawImage(st === 7 ? imgs[B[k + 6]] : imgs, -B[k + 2], -B[k + 3], B[k + 2] * 2, B[k + 3] * 2);
    }
    g.globalAlpha = 1;
  }
  // The device rects the pools of `p` can reach: four bands along its border (or one).
  function poolRects(p) {
    const m = 2.15 * 40 * K.size * K.edge + 4, band = m + p.rr + 1;
    const x0 = Math.floor((p.x - m) * dpr), y0 = Math.floor((p.y - m) * dpr);
    const x3 = Math.ceil((p.x + p.w + m) * dpr), y3 = Math.ceil((p.y + p.h + m) * dpr);
    const x1 = Math.ceil((p.x + band) * dpr), x2 = Math.floor((p.x + p.w - band) * dpr);
    const y1 = Math.ceil((p.y + band) * dpr), y2 = Math.floor((p.y + p.h - band) * dpr);
    if (x2 <= x1 || y2 <= y1) return [[x0, y0, x3, y3]];
    return [[x0, y0, x3, y1], [x0, y2, x3, y3], [x0, y1, x1, y2], [x2, y1, x3, y2]];
  }
  function pools(p, s, A, ia) {
    const lit = C.litA > 0;
    // (Round 26: a theme switch's ghost, `direct`, draws them straight: the cache is the live colours'.)
    if (direct) {
      poolSprites(p, s, ia, A);
      ctx.globalCompositeOperation = 'source-over';
      spritesOn(ctx, POOLS, npools, 7, sprites.ink, 0, 0, null);
      if (nfr) { ctx.globalCompositeOperation = 'lighter'; spritesOn(ctx, FRINGES, nfr, 6, sprites.fringe, 0, 0, null); ctx.globalCompositeOperation = 'source-over'; }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      return;
    }
    const key = p.x + ',' + p.y + ',' + p.w + ',' + p.h + ',' + p.rr + ',' + dpr + ',' + K.size + ',' + K.edge + ',' + pver;
    let c = pcache.get(p.el);
    if (!c || c.key !== key || Math.abs(c.A - A) > 0.004 || --c.left <= 0) {
      poolSprites(p, s, ia, A);
      if (!c || c.key !== key) {
        const rects = poolRects(p);
        let px = 0;
        for (const R of rects) px += (R[2] - R[0]) * (R[3] - R[1]);
        // A panel too big for a cache: straight onto the page, as before.
        if (px > 4e6) {
          pcache.delete(p.el);
          ctx.globalCompositeOperation = 'source-over';
          spritesOn(ctx, POOLS, npools, 7, sprites.ink, 0, 0, null);
          if (nfr) { ctx.globalCompositeOperation = 'lighter'; spritesOn(ctx, FRINGES, nfr, 6, sprites.fringe, 0, 0, null); ctx.globalCompositeOperation = 'source-over'; }
          ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
          return;
        }
        const old = c && c.bands;
        c = { key, bands: rects.map((R, i) => {
          const b = old && old[i] ? old[i] : { ink: mk(1), lit: null };
          b.R = R;
          if (b.ink.width !== R[2] - R[0] || b.ink.height !== R[3] - R[1]) { b.ink.width = R[2] - R[0]; b.ink.height = R[3] - R[1]; }
          return b;
        }) };
        pcache.set(p.el, c);
      }
      c.A = A; c.left = POOL_EVERY; c.nf = nfr;
      for (const b of c.bands) {
        const R = b.R, g = b.ink.getContext('2d');
        g.setTransform(1, 0, 0, 1, 0, 0);
        g.clearRect(0, 0, b.ink.width, b.ink.height);
        BB[0] = BB[1] = Infinity; BB[2] = BB[3] = -Infinity;
        spritesOn(g, POOLS, npools, 7, sprites.ink, R[0], R[1], R);
        if (lit && nfr) {
          if (!b.lit) b.lit = mk(1);
          if (b.lit.width !== b.ink.width || b.lit.height !== b.ink.height) { b.lit.width = b.ink.width; b.lit.height = b.ink.height; }
          const gl = b.lit.getContext('2d');
          gl.setTransform(1, 0, 0, 1, 0, 0);
          gl.clearRect(0, 0, b.lit.width, b.lit.height);
          gl.globalCompositeOperation = 'lighter';
          spritesOn(gl, FRINGES, nfr, 6, sprites.fringe, R[0], R[1], R);
          gl.globalCompositeOperation = 'source-over';
        }
        // Only the part with ink in it is laid down (band pixels, whole).
        b.u = Math.max(0, Math.floor(BB[0]) - R[0]); b.v = Math.max(0, Math.floor(BB[1]) - R[1]);
        b.uw = Math.min(b.ink.width, Math.ceil(BB[2]) - R[0]) - b.u; b.vh = Math.min(b.ink.height, Math.ceil(BB[3]) - R[1]) - b.v;
      }
    }
    // Laid down 1:1 on whole device pixels: no resampling.
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'source-over';
    for (const b of c.bands) if (b.uw > 0 && b.vh > 0) ctx.drawImage(b.ink, b.u, b.v, b.uw, b.vh, b.R[0] + b.u, b.R[1] + b.v, b.uw, b.vh);
    if (lit && c.nf) {
      ctx.globalCompositeOperation = 'lighter';
      for (const b of c.bands) if (b.lit && b.uw > 0 && b.vh > 0) ctx.drawImage(b.lit, b.u, b.v, b.uw, b.vh, b.R[0] + b.u, b.R[1] + b.v, b.uw, b.vh);
      ctx.globalCompositeOperation = 'source-over';
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }

  function magic(p, s, dt, A) {
    ctx.globalCompositeOperation = 'source-over';
    const ia = C.inkA * A;
    pools(p, s, A, ia);
    ctx.globalAlpha = 1;
    ctx.lineJoin = 'round';
    ctx.strokeStyle = rgba(C.ink, 0.3 * ia);
    ctx.lineWidth = 2.5;
    rrPath(p, 0.5);
    ctx.stroke();
    if (C.litA > 0) {
      ctx.globalCompositeOperation = 'lighter';
      rimShimmer(p, C.lit, 0.02 * A, 0.16 * A, 0.016, 1);
      ctx.globalCompositeOperation = 'source-over';
    }
    // Tendrils.
    s.acc += dt * K.spd * (p.P / 900) * K.dens;
    const cap = Math.round(11 * K.dens * Math.min(1.5, p.P / 2400)) + 1;
    while (s.acc > 1) {
      s.acc -= 1;
      if (s.parts.length >= cap) continue;
      at(p, Math.random() * p.P, PT);
      // Longer tendrils: they set off faster (and so reach further before they slow down).
      s.parts.push({
        x: PT.x + PT.nx * 2, y: PT.y + PT.ny * 2, a: Math.atan2(PT.ny, PT.nx) + rnd(-0.6, 0.6), v: rnd(10, 22) * Math.sqrt(K.size) * K.tend,
        c: rnd(0.35, 1.1) * (Math.random() < 0.5 ? -1 : 1), ph: Math.random() * TAU, t: 0, life: rnd(5, 9), w: rnd(3.5, 7) * K.size, P: [], gap: 0,
      });
    }
    // Points further apart on a longer tendril: the same number of them carry all of it.
    const tGap = 3 * Math.max(1, K.tend * 0.8);
    for (let i = s.parts.length - 1; i >= 0; i--) {
      const q = s.parts[i], st = dt * K.spd;
      q.t += st;
      if (q.t > q.life) { s.parts.splice(i, 1); continue; }
      const k = q.t / q.life;
      q.a += (q.c * (0.4 + k) + Math.sin(q.t * 0.9 + q.ph) * 0.5) * st;
      q.v *= Math.exp(-0.18 * st);
      const dx = Math.cos(q.a) * q.v * st, dy = Math.sin(q.a) * q.v * st - 3 * st;
      q.x += dx; q.y += dy; q.gap += Math.hypot(dx, dy);
      if (q.gap > tGap || q.P.length < 4) { q.gap = 0; q.P.push(q.x, q.y); if (q.P.length > 96) q.P.splice(0, 2); }
      inkStrand(q.P, q.w, 0.4, Math.pow(Math.sin(Math.PI * k), 0.7) * ia * 1.4);
    }
    // Sparks, rare and faint.
    s.acc2 += dt * K.spd * (p.P / 9000) * (0.3 + 0.7 * K.dens);
    while (s.acc2 > 1) {
      s.acc2 -= 1;
      if (s.arcs.length > 6) continue;
      at(p, Math.random() * p.P, PT);
      const o = rnd(3, 16);
      s.arcs.push({ x: PT.x + PT.nx * o, y: PT.y + PT.ny * o, vx: PT.nx * rnd(3, 9) + rnd(-4, 4), vy: PT.ny * rnd(3, 9) - rnd(8, 16), t: 0, life: rnd(1.5, 2.8), e: Math.random() < 0.3, r: rnd(0.9, 1.7) * Math.sqrt(K.size), ph: Math.random() * TAU });
    }
    motes(s.arcs, dt, A);
  }
  function motes(list, dt, A) {
    ctx.globalCompositeOperation = C.comp;
    for (let i = list.length - 1; i >= 0; i--) {
      const q = list[i];
      q.t += dt * K.spd;
      if (q.t > q.life) { list.splice(i, 1); continue; }
      const k = q.t / q.life;
      q.x += (q.vx + Math.sin(q.t * 2.3 + q.ph) * 4) * dt * K.spd; q.y += q.vy * dt * K.spd;
      const fl = 0.6 + 0.4 * Math.sin(q.t * 13 + q.ph) * Math.sin(q.t * 5.3);
      ctx.globalAlpha = clamp(Math.sin(Math.PI * k) * fl * A * (dark ? 0.75 : 0.55), 0, 1);
      const r = q.r * 5;
      ctx.drawImage(q.e ? sprites.ember : sprites.violet, q.x - r, q.y - r, r * 2, r * 2);
    }
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'source-over';
  }

  // Round 45 — the storm along a panel. No sparks and no arcs any more: the glass's rim, wet, a
  // faint cold line, lit on the side towards the lightning while it flashes (and more the
  // nearer it is); the rain splashing on its top edge (Splashes).
  function storm(p, s, dt, A) {
    ctx.globalCompositeOperation = C.comp;
    ctx.lineWidth = 1;
    ctx.strokeStyle = rgba(C.rim, (dark ? 0.06 : 0.08) * A);
    rrPath(p, 0.5);
    ctx.stroke();
    const g = FL.glass;
    if (g > 0.01) {
      const fx = (FL.L >= 0.35 * FL.L2 ? FL.x : FL.x2) * W, fy = (FL.L >= 0.35 * FL.L2 ? FL.y : FL.y2) * H;
      const cx = p.x + p.w / 2, cy = p.y + p.h / 2;
      let dx = fx - cx, dy = fy - cy;
      const dist = Math.hypot(dx, dy) || 1;
      dx /= dist; dy /= dist;
      const R = Math.max(p.w, p.h) * 0.6;
      const peak = clamp(g * clamp(1.25 - dist / Math.max(W, H), 0.35, 1) * A * 0.65, 0, 1);
      const gr = ctx.createLinearGradient(cx - dx * R, cy - dy * R, cx + dx * R, cy + dy * R);
      gr.addColorStop(0, rgba(C.core, peak * 0.06));
      gr.addColorStop(0.55, rgba(C.core, peak * 0.3));
      gr.addColorStop(1, rgba(C.core, peak));
      ctx.strokeStyle = gr;
      ctx.lineWidth = 1.2;
      rrPath(p, 0.5);
      ctx.stroke();
      ctx.globalAlpha = 0.2;
      ctx.lineWidth = 5 * Math.sqrt(K.edge);
      ctx.stroke();
      ctx.globalAlpha = 1;
    }
    if (cfg.spill && K.rain > 0) splashes(p, s, dt, A);
    else if (s.parts.length) s.parts.length = 0;
  }
  // Drops striking the top edge: a short bright tick where each lands, two or three droplets
  // thrown up that fall back. Along the straight part only (not the rounded corners).
  function splashes(p, s, dt, A) {
    const x0 = p.x + p.rr + 2, x1 = p.x + p.w - p.rr - 2;
    if (x1 - x0 > 20) {
      s.acc += dt * (x1 - x0) * 0.032 * K.rain * K.spd * QL.parts;
      while (s.acc > 1) {
        s.acc -= 1;
        if (s.parts.length > 110) continue;
        const x = rnd(x0, x1), m = Math.random() < 0.4 ? 3 : 2, hard = 0.7 + 0.5 * Math.random();
        s.parts.push({ k: 0, x, y: p.y, t: 0, life: 0.13, w: rnd(2.5, 5) });
        for (let j = 0; j < m; j++) s.parts.push({ k: 1, x, y: p.y - 0.5, vx: rnd(-85, 85), vy: -rnd(55, 130) * hard, t: 0, life: rnd(0.2, 0.36) });
      }
    }
    if (!s.parts.length) return;
    ctx.lineCap = 'round';
    ctx.lineWidth = 1;
    ctx.strokeStyle = rgba(C.drop, (dark ? 0.55 : 0.5) * Math.min(1.3, A) * (1 + 0.8 * FL.glass));
    ctx.beginPath();
    for (let i = s.parts.length - 1; i >= 0; i--) {
      const q = s.parts[i];
      q.t += dt;
      if (q.t > q.life || q.k === undefined) { s.parts.splice(i, 1); continue; }
      if (q.k === 0) {
        const w = q.w * (0.5 + q.t / q.life);
        ctx.moveTo(q.x - w, q.y); ctx.lineTo(q.x + w, q.y);
      } else {
        q.vy += 900 * dt;
        q.x += q.vx * dt; q.y += q.vy * dt;
        ctx.moveTo(q.x, q.y); ctx.lineTo(q.x - q.vx * 0.018, q.y - q.vy * 0.018);
      }
    }
    ctx.stroke();
  }

  // ---- the storm's rain (Round 45) ----
  // In front of everything, as the snow's near flakes: thin streaks slanted by the wind, in
  // three depths (the nearest longer, faster and brighter), lit up for a moment by the
  // lightning. The window's (quieter under an open sheet, none under Settings), then each
  // little stage's, clipped to it. Three paths a frame, one per depth.
  const rain = [], boxRain = new WeakMap();
  const RB = [[], [], []];
  function newDrop(d, w, h, anywhere) {
    const z = Math.pow(Math.random(), 1.4);
    d.z = z; d.b = z < 0.45 ? 0 : z < 0.8 ? 1 : 2;
    d.v = (720 + 880 * z) * rnd(0.9, 1.1);
    d.len = 9 + 28 * z;
    // (Slanted: they come in from the left too.)
    d.x = Math.random() * (w + 260) - 200;
    d.y = anywhere ? Math.random() * (h + 40) - 40 : -rnd(10, 160);
    return d;
  }
  function moveRain(list, dt, X0, Y0, w, h, A, share) {
    const want = Math.min(420, Math.round(((w * h) / 10000) * 1.25 * K.rain * QL.parts * share));
    const empty = list.length === 0;
    while (list.length < want) list.push(newDrop({}, w, h, empty || list.length > want * 0.6));
    if (list.length > want) list.length = want;
    if (!list.length) return;
    const ang = 0.05 + 0.17 * K.wind, sx = Math.sin(ang), sy = Math.cos(ang), v = K.spd, ln = 0.55 + 0.45 * K.spd;
    for (const b of RB) b.length = 0;
    for (const d of list) {
      if (dt > 0) {
        d.x += sx * d.v * v * dt; d.y += sy * d.v * v * dt;
        if (d.y - d.len > h || d.x - 40 > w) newDrop(d, w, h, false);
      }
      RB[d.b].push(d);
    }
    const g = FL.glass;
    ctx.globalCompositeOperation = C.comp;
    ctx.lineCap = 'butt';
    for (let i = 0; i < 3; i++) {
      const L = RB[i];
      if (!L.length) continue;
      const al = clamp(((dark ? [0.095, 0.15, 0.24] : [0.085, 0.13, 0.19])[i] + g * [0.16, 0.28, 0.42][i]) * A, 0, 1);
      if (al < 0.004) continue;
      ctx.strokeStyle = rgba(C.rain, al);
      ctx.lineWidth = [0.6, 0.85, 1.15][i];
      ctx.beginPath();
      for (const d of L) {
        const x = d.x + X0, y = d.y + Y0, l = d.len * ln;
        ctx.moveTo(x, y); ctx.lineTo(x - sx * l, y - sy * l);
      }
      ctx.stroke();
    }
    ctx.globalCompositeOperation = 'source-over';
  }
  function rainfall(dt) {
    const me = ms * ms * (3 - 2 * ms), under = 1 - (mSet ? 1 : 0.65) * me;
    const A = K.str * (mz >= 0 ? under : 1);
    if (A > 0.003) moveRain(rain, dt, 0, 0, W, H, A, 1);
    const seen = new Set();
    for (const p of panels) {
      const box = p.box;
      if (!box || seen.has(box) || !box.isConnected) continue;
      seen.add(box);
      const b = box.getBoundingClientRect();
      if (b.width < 40 || b.height < 40) continue;
      const v = p.sc && p.sc.isConnected ? p.sc.getBoundingClientRect() : null;
      if (v && (b.bottom <= v.top || b.top >= v.bottom)) continue;
      let list = boxRain.get(box);
      if (!list) boxRain.set(box, (list = []));
      ctx.save();
      if (v) { ctx.beginPath(); ctx.rect(v.left, v.top, v.width, v.height); ctx.clip(); }
      rrect(b.left, b.top, b.width, b.height, Math.min(p.br, b.width / 2, b.height / 2));
      ctx.clip();
      moveRain(list, dt, b.left, b.top, b.width, b.height, K.str, 1.6);
      ctx.restore();
    }
  }

  // ---- the starry sky and noir (Round 45) ----
  // What both draw in front of the glass, over the whole window (quieter under a sheet, none
  // under Settings) and on Settings' little stage, clipped to it: `inFront(draw)` calls
  // draw(state, x0, y0, w, h, A) once for each, each with its own state.
  const frontState = new WeakMap();
  const winState = {};
  function inFront(draw) {
    const me = ms * ms * (3 - 2 * ms), under = 1 - (mSet ? 1 : 0.65) * me;
    const A = K.str * (mz >= 0 ? under : 1);
    if (A > 0.003) draw(winState, 0, 0, W, H, A, 1);
    const seen = new Set();
    for (const p of panels) {
      const box = p.box;
      if (!box || seen.has(box) || !box.isConnected) continue;
      seen.add(box);
      const b = box.getBoundingClientRect();
      if (b.width < 40 || b.height < 40) continue;
      const v = p.sc && p.sc.isConnected ? p.sc.getBoundingClientRect() : null;
      if (v && (b.bottom <= v.top || b.top >= v.bottom)) continue;
      let st = frontState.get(box);
      if (!st) frontState.set(box, (st = {}));
      ctx.save();
      if (v) { ctx.beginPath(); ctx.rect(v.left, v.top, v.width, v.height); ctx.clip(); }
      rrect(b.left, b.top, b.width, b.height, Math.min(p.br, b.width / 2, b.height / 2));
      ctx.clip();
      draw(st, b.left, b.top, b.width, b.height, K.str, 1.6);
      ctx.restore();
    }
  }

  // The starry sky along a panel: its rim faintly starlit, a slow light running round it (in the
  // dark), and now and then a point of light that comes up on the rim, glows and goes out
  // (Round 46: a point, slowly; the four-point glints that sparkled there were tinsel).
  function starsEdge(p, s, dt, A) {
    ctx.globalCompositeOperation = C.comp;
    ctx.lineWidth = 1;
    ctx.strokeStyle = rgba(C.rim, (dark ? 0.08 : 0.1) * A);
    rrPath(p, 0.5);
    ctx.stroke();
    if (dark) rimShimmer(p, C.rim, 0.01 * A, 0.1 * A, 0.01, 1);
    const P = sprites.pts;
    if (!P.length) return;
    s.acc += dt * K.spd * (p.P / 1500) * (0.3 + 0.7 * K.dens) * (0.5 + 0.5 * K.tw);
    const cap = Math.round(7 * Math.min(1.6, p.P / 2400) * (0.3 + 0.7 * K.dens)) + 1;
    while (s.acc > 1) {
      s.acc -= 1;
      if (s.parts.length >= cap) continue;
      at(p, Math.random() * p.P, PT);
      s.parts.push({ x: PT.x, y: PT.y, t: 0, life: rnd(1.8, 3.6), r: rnd(3, 5) * Math.sqrt(K.size), c: (Math.random() * 3) | 0 });
    }
    for (let i = s.parts.length - 1; i >= 0; i--) {
      const q = s.parts[i];
      q.t += dt * K.spd;
      if (q.t > q.life) { s.parts.splice(i, 1); continue; }
      const e = Math.sin(Math.PI * (q.t / q.life));
      ctx.globalAlpha = clamp(e * e * A * (dark ? 0.95 : 0.7), 0, 1);
      const r = q.r * (0.7 + 0.3 * e);
      ctx.drawImage(P[q.c % P.length], q.x - r, q.y - r, r * 2, r * 2);
    }
    ctx.globalAlpha = 1;
  }
  // Round 46 — the ceiling's points of light, in front of everything: set once, evenly (one to a
  // cell of a grid, each a little off its middle, so no clumps and no rows: placed by hand, not
  // thrown), most of them faint and fine, a few bright with a small halo, never any rays. They do
  // not move. Most hold steady and a fifth breathe slowly, each at its own pace; a soft wave of
  // light crosses the ceiling now and then; the ones round the pointer wake while it is there,
  // and a press sends a ring of light out through them (`pulse`). With the Milky Way, more and
  // finer ones along its band. A shooting star now and then (`meteors`). By day fewer, and white all the
  // same: they show over the night between the panels and melt into the paper (in ink they were specks).
  const sh = (i, j, k) => { let n = (Math.imul(i, 374761393) + Math.imul(j, 668265263) + Math.imul(k, 1274126177)) | 0; n = Math.imul(n ^ (n >>> 13), 1274126177); return ((n ^ (n >>> 16)) >>> 0) / 4294967296; };
  function starsSet(st, w, h) {
    const milky = cfg.milky !== false;
    let cell = clamp(36 / Math.sqrt(Math.max(0.15, K.dens)), 20, 110) * (dark ? 1 : 1.5);
    cell = Math.max(cell, Math.sqrt((w * h * 0.6) / 950));
    const key = (w | 0) + 'x' + (h | 0) + ':' + cell.toFixed(1) + ':' + (milky ? 1 : 0) + ':' + (dark ? 1 : 0);
    if (st.starKey === key) return st.stars;
    st.starKey = key;
    const L = (st.stars = []), asp = w / Math.max(1, h);
    const put = (i, j, k, fine) => {
      const x = (i + 0.14 + 0.72 * sh(i, j, k + 1)) * cell, y = (j + 0.14 + 0.72 * sh(i, j, k + 2)) * cell;
      const c = fine ? 0.3 * sh(i, j, k + 3) : sh(i, j, k + 3), u = sh(i, j, k + 4), v = sh(i, j, k + 5);
      // faint, small, bright, brilliant
      const cls = c < 0.6 ? 0 : c < 0.9 ? 1 : c < 0.98 ? 2 : 3;
      L.push({
        x, y, cls,
        r: cls === 0 ? 0.5 + 0.3 * u : cls === 1 ? 0.85 + 0.35 * u : cls === 2 ? 1.4 + 0.4 * u : 2 + 0.5 * u,
        a: cls === 0 ? 0.3 + 0.3 * u : cls === 1 ? 0.55 + 0.3 * u : 0.92 + 0.08 * u,
        c: v < 0.24 ? 0 : v < 0.86 ? 1 : 2,
        ph: sh(i, j, k + 6) * TAU, f: 0.35 + 0.9 * sh(i, j, k + 7), deep: sh(i, j, k + 8) < 0.2,
      });
    };
    for (let j = 0, rows = Math.ceil(h / cell); j < rows; j++) for (let i = 0, cols = Math.ceil(w / cell); i < cols; i++) {
      let band = 0;
      if (milky) { const ac = (((i + 0.5) * cell / h - 0.55 * asp) * -0.55 + (0.5 - (j + 0.5) * cell / h)) / 1.1413; band = Math.exp(-ac * ac * 9); }
      if (sh(i, j, 0) < 0.56 + 0.3 * band) put(i, j, 10, false);
      if (band > 0.3 && sh(i, j, 20) < band * 0.75) put(i, j, 30, true);
    }
    return L;
  }
  // Round 46 — the lights keep off the words: one that hangs over a button, an event or a line of
  // text goes down to a glimmer (on letters a point of light reads as a speck of dirt). Looked up
  // a few at a time, all of them within a few seconds.
  const WORDS = 'button, a, input, textarea, select, [role="button"], .ev, .event, .chip, .glass .icon';
  function overWords(x, y) {
    const e = document.elementFromPoint(x, y);
    if (!e || e === document.body || e === root) return false;
    const c = e.closest(WORDS);
    let own = false;
    for (let n = e.firstChild; n; n = n.nextSibling) if (n.nodeType === 3 && n.data.trim()) { own = true; break; }
    const t = c || (own ? e : null);
    if (!t) return false;
    const b = t.getBoundingClientRect();
    return b.width < 420 && b.height < 420;
  }
  function starsFront(dt) {
    inFront((st, X0, Y0, w, h, A) => {
      // (Once, over the whole window: the ceiling is one, the same over a panel as beside it.)
      if (st !== winState) return;
      if (cfg.front !== false && sprites.pts.length) {
        const L = starsSet(st, w, h), P = sprites.pts, sz = Math.sqrt(K.size), tw = K.tw;
        ctx.globalCompositeOperation = C.comp;
        // The wave: a band of light some 300 px wide, slanted, crossing in ~9 s, then a pause.
        const span = w + h * 0.5 + 700, wp = ((rt * 0.055) % 1.7) * span - 350, wk = 0.3 * Math.min(1, tw);
        // The pointer's light: full while it moves, fading out over 2.5 s once it rests.
        const idle = performance.now() - ptr.t, pk = idle < 900 ? 1 : clamp(1 - (idle - 900) / 2500, 0, 1);
        const px = ptr.x - X0, py = ptr.y - Y0, PR = 170 * sz, PR2 = PR * PR;
        const pulse = st.pulse || (st.pulse = []);
        while (pulse.length && rt - pulse[0].t0 > 1.9) pulse.shift();
        const day = dark ? 1 : 0.9;
        for (let c = Math.min(14, L.length); c > 0; c--) { st.look = ((st.look || 0) + 1) % L.length; const q = L[st.look]; q.keep = overWords(X0 + q.x, Y0 + q.y) ? 0.22 : 1; }
        for (let n = 0; n < L.length; n++) {
          const q = L[n];
          if (q.on === undefined) { q.on = 1; q.keep = 1; }
          if (q.on !== q.keep) q.on += clamp(q.keep - q.on, -dt * 2, dt * 2);
          let b = q.a;
          if (tw > 0) {
            const s1 = 0.5 + 0.5 * Math.sin(q.ph + rt * q.f * (q.deep ? 0.8 : 2.2));
            b *= 1 - (q.deep ? 0.62 * s1 * s1 : 0.14 * s1) * Math.min(1.4, tw);
            const d = q.x + q.y * 0.5 - wp;
            if (d > -300 && d < 300) { const g = 1 - (d * d) / 90000; b *= 1 + wk * g * g; }
          }
          let grow = 1;
          if (pk > 0) {
            const dx = q.x - px, dy = q.y - py, d2 = dx * dx + dy * dy;
            if (d2 < PR2) { const g = 1 - d2 / PR2; b *= 1 + 1.1 * pk * g * g; grow += 0.3 * pk * g * g; }
          }
          for (let m = 0; m < pulse.length; m++) {
            const u = pulse[m], age = rt - u.t0, d = Math.hypot(q.x - u.x, q.y - u.y) - age * 420;
            if (d > -70 && d < 70) { const g = (1 - (d * d) / 4900) * (1 - age / 1.9); b *= 1 + 2.2 * g; grow += 0.35 * g; }
          }
          const al = b * A * day * q.on;
          if (al < 0.02) continue;
          const r = q.r * 2.7 * sz * grow, x = X0 + q.x, y = Y0 + q.y;
          if (q.cls > 1) {
            const hr = r * (q.cls === 3 ? 3.4 : 2.6);
            ctx.globalAlpha = clamp(al * (q.cls === 3 ? 0.2 : 0.13), 0, 1);
            ctx.drawImage(sprites.halo, x - hr, y - hr, hr * 2, hr * 2);
          }
          ctx.globalAlpha = al > 1 ? 1 : al;
          ctx.drawImage(P[q.c % P.length], x - r, y - r, r * 2, r * 2);
        }
        ctx.globalAlpha = 1;
      } else if (st.stars) { st.stars = null; st.starKey = ''; }
      if (cfg.meteors !== false) meteors(st, dt, X0, Y0, w, h, A, 1);
      else if (st.met) st.met.length = 0;
    });
  }
  function meteors(st, dt, X0, Y0, w, h, A, share) {
    const M = st.met || (st.met = []);
    if (st.next === undefined) st.next = rt + rnd(1, 4);
    const shower = !!cfg.shower;
    if (rt > st.next && napGoal && M.length < (shower ? 6 : 2)) {
      const sz = Math.sqrt(K.size);
      let x, y, a;
      if (shower) {
        // Out of the radiant: from wherever they start, away from it.
        const rx = w * 0.82, ry = -h * 0.25;
        x = rnd(0.05, 0.95) * w; y = rnd(0.02, 0.6) * h;
        a = Math.atan2(y - ry, x - rx) + rnd(-0.05, 0.05);
      } else {
        const right = Math.random() < 0.5;
        x = rnd(0.1, 0.9) * w; y = rnd(0.03, 0.45) * h;
        a = (right ? 0 : Math.PI) + (right ? 1 : -1) * rnd(0.22, 0.5);
      }
      // (Round 46: a fine line drawn across the ceiling and gone, not a firework.)
      const v = rnd(620, 980) * (0.6 + 0.4 * K.spd) * Math.sqrt(Math.min(1.5, Math.max(w, h) / 1200));
      M.push({ x, y, vx: Math.cos(a) * v, vy: Math.sin(a) * v, t: 0, life: rnd(0.7, 1.15) * (shower ? 0.7 : 1), len: rnd(220, 400) * sz * (shower ? 0.6 : 1) * Math.min(1, Math.max(w, h) / 900), w: rnd(0.9, 1.4) * sz });
      st.next = rt + (shower ? rnd(0.25, 1.3) : rnd(7, 18)) / K.fl / share;
    }
    if (!M.length) return;
    ctx.globalCompositeOperation = C.comp;
    ctx.lineCap = 'round';
    for (let i = M.length - 1; i >= 0; i--) {
      const m = M[i];
      m.t += dt;
      if (m.t > m.life) { M.splice(i, 1); continue; }
      m.x += m.vx * dt; m.y += m.vy * dt;
      const k = m.t / m.life, e = Math.min(1, k * 6) * Math.pow(1 - k, 0.7);
      const sp = Math.hypot(m.vx, m.vy) || 1, L = m.len * Math.min(1, k * 4);
      const hx = X0 + m.x, hy = Y0 + m.y, tx = hx - (m.vx / sp) * L, ty = hy - (m.vy / sp) * L;
      const g = ctx.createLinearGradient(hx, hy, tx, ty);
      g.addColorStop(0, rgba(C.meteor, clamp(0.95 * e * A, 0, 1)));
      g.addColorStop(0.12, rgba(C.meteor, clamp(0.42 * e * A, 0, 1)));
      g.addColorStop(1, rgba(C.meteor, 0));
      ctx.strokeStyle = g;
      ctx.lineWidth = m.w;
      ctx.beginPath(); ctx.moveTo(hx, hy); ctx.lineTo(tx, ty); ctx.stroke();
      if (sprites.pts.length) {
        ctx.globalAlpha = clamp(e * A * (dark ? 0.95 : 0.7), 0, 1);
        const r = 5 * m.w;
        ctx.drawImage(sprites.pts[1 % sprites.pts.length], hx - r, hy - r, r * 2, r * 2);
        ctx.globalAlpha = 1;
      }
    }
  }

  // Noir: the light through the blinds, as the field draws it (in window coordinates over
  // w × h), for the dust and the glass: 0 in the dark, about 1 in a bar of light.
  function noirLit(x, y, w, h) {
    const asp = w / Math.max(1, h), px = x / Math.max(1, h), py = 1 - y / Math.max(1, h);
    const sk = 0.35 + 0.35 * K.wind;
    const qy = py - 0.56, qx = px - 0.62 * asp + qy * sk;
    const ss = (a, b, v) => { const t = clamp((v - a) / (b - a), 0, 1); return t * t * (3 - 2 * t); };
    const pat = ss(0.36 * asp, 0.28 * asp, Math.abs(qx)) * ss(0.44, 0.34, Math.abs(qy));
    if (pat <= 0) return 0;
    const t = T % 3600, sw = 0.018 * Math.sin(t * 0.21) + 0.008 * Math.sin(t * 0.57 + 1.3);
    const sl = ((((qy + (px - 0.62 * asp) * (0.16 + 0.22 * K.wind)) * 9) / K.size + 0.25 + sw) % 1 + 1) % 1;
    const fd = clamp(0.5 - qy * 1.05 - (qx * 0.5) / asp, 0, 1), e = 0.035 + 0.1 * fd;
    return pat * ss(0.15 - e, 0.15 + e, sl) * ss(0.61 + e, 0.61 - e, sl) * (1 - 0.4 * fd);
  }
  // Noir along a panel: its glass lit from the side the light comes from (high on the right),
  // dark on the far side; the rim brightest where a bar of light crosses it.
  function noirEdge(p, s, dt, A) {
    ctx.globalCompositeOperation = C.comp;
    const cx = p.x + p.w / 2, cy = p.y + p.h / 2, R = Math.max(p.w, p.h) * 0.6;
    const lx = 0.72, ly = -0.69;
    const g = ctx.createLinearGradient(cx - lx * R, cy - ly * R, cx + lx * R, cy + ly * R);
    const pw = clamp(K.fp, 0.25, 2);
    if (dark) {
      g.addColorStop(0, rgba(C.core, 0.02 * A)); g.addColorStop(0.6, rgba(C.core, 0.1 * A * pw)); g.addColorStop(1, rgba(C.core, clamp(0.42 * A * pw, 0, 1)));
    } else {
      g.addColorStop(0, rgba(C.shade, 0.2 * A)); g.addColorStop(0.5, rgba(C.shade, 0.05 * A)); g.addColorStop(1, rgba(C.core, clamp(0.9 * A, 0, 1)));
    }
    ctx.strokeStyle = g;
    ctx.lineWidth = 1.1;
    rrPath(p, 0.5);
    ctx.stroke();
    if (dark) {
      ctx.globalAlpha = 0.18;
      ctx.lineWidth = 5 * Math.sqrt(K.edge);
      ctx.stroke();
      ctx.globalAlpha = 1;
    }
  }
  // Noir in front: dust floating in the light (with the edges), rain on the window, an old
  // film's scratches and specks, the vignette and the grain, over everything.
  const noir = { car: null, nextCar: 0, flick: 0, gAt: 0, gi: 0, gx: 0, gy: 0 };
  let grainPat = [];
  function noirFront(dt, now) {
    if (cfg.wet && K.rain > 0) rainfall(dt);
    // The grain moves on about 24 times a second, as film does.
    if (now - noir.gAt > 41) { noir.gAt = now; noir.gi = (Math.random() * 4) | 0; noir.gx = Math.random() * 128; noir.gy = Math.random() * 128; }
    inFront((st, X0, Y0, w, h, A, share) => {
      if (cfg.edges && sprites.dust) {
        const want = Math.min(110, Math.round(((w * h) / 12000) * K.dens * share));
        const L = st.dust || (st.dust = []);
        while (L.length < want) L.push({ x: Math.random() * w, y: Math.random() * h, vx: rnd(-6, 6), vy: rnd(-4, 3), r: rnd(0.5, 1.5), ph: Math.random() * TAU });
        if (L.length > want) L.length = want;
        ctx.globalCompositeOperation = C.comp;
        const car = noir.car ? Math.sin(Math.PI * clamp(noir.car.k, 0, 1)) * 0.5 : 0;
        for (const q of L) {
          q.ph += dt * 0.7;
          q.vx += (Math.random() - 0.5) * 8 * dt; q.vy += (Math.random() - 0.5) * 8 * dt;
          q.vx *= 0.995; q.vy *= 0.995;
          q.x += (q.vx + Math.sin(q.ph) * 3) * dt * K.spd; q.y += (q.vy - 1.5) * dt * K.spd;
          if (q.x < -6) q.x += w + 12; else if (q.x > w + 6) q.x -= w + 12;
          if (q.y < -6) q.y += h + 12; else if (q.y > h + 6) q.y -= h + 12;
          const lit = noirLit(q.x, q.y, w, h) * clamp(K.fp, 0.25, 2) + car;
          const a = (dark ? 0.06 + 0.85 * lit : 0.05 + 0.3 * lit) * A;
          if (a < 0.01) continue;
          ctx.globalAlpha = clamp(a, 0, 1);
          const r = q.r * 3 * Math.sqrt(K.size) * (1 + 0.6 * lit);
          ctx.drawImage(sprites.dust, X0 + q.x - r, Y0 + q.y - r, r * 2, r * 2);
        }
        ctx.globalAlpha = 1;
      }
      ctx.globalCompositeOperation = 'source-over';
      if (cfg.film) {
        // A scratch or two down the film, jittering, for a moment; specks of dust for a frame.
        const S = st.scr || (st.scr = []);
        if (Math.random() < dt * 0.9 && S.length < 2) S.push({ x: Math.random() * w, t: 0, life: rnd(0.15, 0.9), a: rnd(0.08, 0.22), y0: rnd(-0.2, 0.4) * h, y1: rnd(0.6, 1.2) * h });
        ctx.lineWidth = 1;
        for (let i = S.length - 1; i >= 0; i--) {
          const q = S[i];
          q.t += dt;
          if (q.t > q.life) { S.splice(i, 1); continue; }
          q.x += rnd(-1.2, 1.2);
          ctx.strokeStyle = rgba(C.scratch, q.a * A);
          ctx.beginPath(); ctx.moveTo(X0 + q.x, Y0 + q.y0); ctx.lineTo(X0 + q.x + rnd(-1, 1), Y0 + q.y1); ctx.stroke();
        }
        if (Math.random() < 0.3) {
          const x = X0 + Math.random() * w, y = Y0 + Math.random() * h, r = rnd(0.8, 2.6);
          ctx.fillStyle = rgba(Math.random() < 0.7 ? C.shade : C.scratch, rnd(0.25, 0.55) * A);
          ctx.beginPath(); ctx.ellipse(x, y, r, r * rnd(0.5, 1), Math.random() * 3, 0, TAU); ctx.fill();
        }
      }
      if (K.vig > 0 && sprites.vig) {
        ctx.globalAlpha = clamp((dark ? 0.62 : 0.4) * K.vig * A * (1 + noir.flick * 1.5), 0, 1);
        ctx.drawImage(sprites.vig, X0, Y0, w, h);
        ctx.globalAlpha = 1;
      }
      if (K.grain > 0 && sprites.grain.length) {
        if (!grainPat.length) grainPat = sprites.grain.map((c) => ctx.createPattern(c, 'repeat'));
        const pt = grainPat[noir.gi];
        if (pt) {
          ctx.globalAlpha = clamp(0.34 * K.grain * A, 0, 1);
          ctx.save();
          ctx.translate(X0 - noir.gx, Y0 - noir.gy);
          ctx.fillStyle = pt;
          ctx.fillRect(noir.gx, noir.gy, w, h);
          ctx.restore();
          ctx.globalAlpha = 1;
        }
      }
    });
  }
  // Once a frame: noir's passing car and the film's flicker.
  function noirTick() {
    noir.flick = 0;
    if (kind !== 'noir') { noir.car = null; return; }
    if (cfg.film) noir.flick = (Math.random() - 0.5) * 0.09 + (Math.random() < 0.025 ? -0.22 : 0);
    if (noir.car) {
      noir.car.k = (rt - noir.car.t0) / noir.car.d;
      if (noir.car.k > 1) noir.car = null;
    } else if (cfg.headlights && cfg.back && napGoal && rt > noir.nextCar) {
      if (noir.nextCar === 0) noir.nextCar = rt + rnd(3, 8);
      else { noir.car = { t0: rt, d: rnd(2.6, 4) / Math.sqrt(K.spd), k: 0 }; noir.nextCar = rt + rnd(14, 34) / K.fl; }
    }
  }

  // ---- snow (Round 44) ----
  // On each panel's top lies snow: a height every DS px along its top edge, growing slowly
  // towards a lumpy shape of its own (knots about 40 px apart, eased between), smoothed and fed
  // by the near flakes that land on it. Only the flatter part of a rounded corner holds any.
  // It spills when the panel moves or changes size (`follow`). Frost grows in from the panel's
  // corners over half a minute. Settings' little stage gets both within seconds (a preview).
  const DS = 3;
  const ease = (x) => x * x * (3 - 2 * x);
  const snowH = () => 15 * Math.sqrt(K.size) * K.dh;
  // How high snow may pile on a panel's top: up to the window's top, or the panel above it and a
  // touch over its edge (Round 47: 4 px, so the heaps show; the toolbar's buttons stay clear).
  function roomAbove(p) {
    let room = p.box ? 8 : p.y, over = -1.5;
    for (const q of panels) {
      if (q === p || q.box !== p.box || !(q.w > 0) || q.x + q.w <= p.x + p.rr || q.x >= p.x + p.w - p.rr) continue;
      const b = q.y + q.h;
      if (b <= p.y + 2 && p.y - b < room) { room = p.y - b; if (!p.box) over = 4; }
    }
    return Math.max(3, room + over);
  }
  function driftOf(p, s) {
    const n = Math.max(2, Math.ceil(p.w / DS) + 1);
    let d = s.dr;
    if (d && d.n === n) return d;
    const h = new Float32Array(n), tg = new Float32Array(n);
    // (A new width: what lay there is stretched onto it.)
    if (d) for (let i = 0; i < n; i++) h[i] = d.h[Math.min(d.n - 1, Math.round((i * (d.n - 1)) / Math.max(1, n - 1)))];
    // Its shape: soft mounds about 40 px apart with smaller lumps on them; under the crest, the
    // part that hangs over the panel's front edge, lumpy too.
    const noise = (step) => {
      const kn = [];
      for (let k = 0, m = Math.ceil((n * DS) / step) + 2; k < m; k++) kn.push(Math.random());
      return (i) => { const u = (i * DS) / step, k = Math.floor(u); return kn[k] + (kn[k + 1] - kn[k]) * ease(u - k); };
    };
    // (Round 47: long dunes under the mounds; a second, further drift behind, for depth.)
    const big = noise(46), dune = noise(170), small = noise(17), hang = noise(29), far = noise(64);
    const ov = new Float32Array(n), nb = new Float32Array(n), ns = new Float32Array(n), bk = new Float32Array(n);
    for (let i = 0; i < n; i++) {
      nb[i] = 0.5 * big(i) + 0.5 * dune(i); ns[i] = small(i);
      ov[i] = 0.4 + 0.75 * hang(i) * hang(i);
      bk[i] = 0.7 + 0.6 * far(i);
    }
    // Icicles in little groups of one to three, 26–70 px apart, the middle one of a group the
    // longest (where the snow lies flat: see `icicles`).
    const ic = [];
    for (let x = rnd(10, 40); x < n * DS; x += rnd(26, 70)) {
      const m = 1 + ((Math.random() * 3) | 0), top = rnd(0.55, 1);
      for (let j = 0; j < m; j++) {
        const L = j === ((m - 1) >> 1) ? top : top * rnd(0.3, 0.7);
        ic.push({ i: Math.round((x + j * rnd(5, 9)) / DS), L, w: rnd(1.1, 2) * (0.7 + 0.3 * L), drip: rnd(3, 14) });
      }
    }
    const gls = [];
    for (let i = 0, m = Math.max(1, Math.round(n / 24)); i < m; i++) gls.push({ i: (Math.random() * n) | 0, ph: Math.random() * TAU, w: rnd(0.5, 1.4) });
    return (s.dr = { n, h, tg, ov, bk, nb, ns, ic, gls, bx: new Float32Array(n), tp: new Float32Array(n), lump: -1, cv: d && d.cv, hc: new Float32Array(0) });
  }
  // Where the top edge is under each sample, and how much of the snow its slope holds there
  // (none on the steep part of a rounded corner).
  function topAt(p, d) {
    const r = p.rr, l = p.x + r, rr = p.x + p.w - r, hold = Math.max(1, r * 0.62);
    for (let i = 0; i < d.n; i++) {
      const x = Math.min(p.x + i * DS, p.x + p.w);
      const u = x < l ? l - x : x > rr ? x - rr : 0;
      d.bx[i] = u > 0 ? p.y + r - Math.sqrt(Math.max(0, r * r - u * u)) : p.y;
      d.tp[i] = u > 0 ? Math.pow(clamp(1 - u / hold, 0, 1), 0.7) : 1;
    }
  }
  function addSnow(d, i, amt) {
    for (let j = -2; j <= 2; j++) {
      const k = i + j;
      if (k >= 0 && k < d.n) d.h[k] = Math.max(d.h[k], Math.min((d.cap || 0) * (d.up ? d.up[k] : 1), d.h[k] + amt * [0.25, 0.6, 1, 0.6, 0.25][j + 2]));
    }
  }
  // How far the snow hangs over the panel's front edge at a sample; never onto its first words.
  const overhang = (p, d, i) => 0.6 + Math.min(d.h[i] * d.ov[i] * clamp(K.dh, 0.4, 2), Math.max(2, (p.tclear === undefined ? 14 : p.tclear) - 4));
  // Round 44 — the snow on a panel that moved or changed size (see `follow`): most of it falls off
  // in clumps.
  function spill(p, s, o) {
    const d = s.dr;
    if (!d) return;
    const sz = Math.sqrt(K.size);
    for (let i = 0; i < d.n; i += 4) {
      const hh = d.h[i] * d.tp[i];
      if (hh < 1.2 || Math.random() < 0.35 || s.spill.length > 90) continue;
      s.spill.push({ x: o[0] + i * DS, y: d.bx[i] - hh * 0.5, vx: rnd(-25, 25), vy: rnd(-15, 25), t: 0, life: rnd(0.8, 1.3), r: rnd(1, 2.2) * sz * Math.min(1.6, hh / 4) });
    }
    for (let i = 0; i < d.n; i++) d.h[i] *= 0.3;
    s.icy = 0;
  }
  function snow(p, s, dt, A, tops) {
    const quick = !!p.box;
    if (cfg.edges) {
      const d = driftOf(p, s);
      topAt(p, d);
      // Round 47 — a first cover within seconds, then it visibly piles up for some three minutes
      // more, fed by the flakes that land (each a small heap that settles sideways).
      s.age = (s.age || 0) + dt * K.spd * K.dr;
      // Its shape (Lumps: 0 lies flat and even, 200 % in soft heaps).
      if (d.lump !== K.lump) {
        d.lump = K.lump;
        const L = Math.min(1.4, K.lump);
        for (let i = 0; i < d.n; i++) d.tg[i] = clamp(1 - 0.9 * L * (1 - d.nb[i]) + 0.16 * L * (d.ns[i] - 0.5), 0.22, 1);
      }
      const Hm = p.floor ? p.floor : Math.min(snowH(), roomAbove(p)), h = d.h, n = d.n;
      const grown = quick ? 1 : 0.4 + 0.6 * Math.pow(Math.min(1, s.age / 200), 0.8);
      const g = 1 - Math.exp(-dt * (quick ? 0.6 : 0.3) * K.dr * (0.35 + 0.65 * Math.min(1.5, K.dens0)));
      if (g > 0) {
        d.cap = Hm;
        for (let i = 0; i < n; i++) {
          const to = d.tg[i] * Hm * (d.up ? d.up[i] : 1), low = to * grown;
          // (Up at that pace; what flakes heaped over its shape settles slowly.)
          h[i] += h[i] < low ? (low - h[i]) * g : h[i] > to ? (to - h[i]) * g * 0.12 : 0;
        }
        const k = Math.min(0.25, dt * 1.2) * 0.5;
        let prev = h[0];
        for (let i = 1; i < n - 1; i++) { const c = h[i]; h[i] = c + k * (prev + h[i + 1] - 2 * c); prev = c; }
      }
      if (p.floor) { drawDrift(p, d, A); if (tops) tops.push({ p, s }); return; }
      frost(p, s, dt, A, quick);
      drawDrift(p, d, A);
      if (cfg.icicles) icicles(p, s, d, dt, A, quick);
      if (tops) tops.push({ p, s });
    }
    if (s.spill.length) clumps(s.spill, dt, A);
    if (cfg.garland && p.gar) garland(p, s, A);
  }
  // Round 47 — snow on the window's floor: a low bank along its bottom edge, deeper towards the
  // corners, behind everything that opens over the app.
  const floorState = { spill: [] };
  function floorSnow(dt, A, tops) {
    const s = floorState, Hf = clamp(H * 0.016, 8, 13) * Math.sqrt(K.size) * K.dh;
    const p = { x: -6, y: H, w: W + 12, h: 40, rr: 0, floor: Hf, tclear: 14 };
    const d = driftOf(p, s);
    if (!d.up) {
      d.up = new Float32Array(d.n);
      const far = clamp(W * 0.07, 34, 110);
      for (let i = 0; i < d.n; i++) { const e = Math.min(i, d.n - 1 - i) * DS; d.up[i] = 0.75 + 1.15 * Math.exp(-Math.pow(e / far, 1.4)); }
    }
    snow(p, s, dt, A, tops);
  }
  function drawDrift(p, d, A) {
    const n = d.n, h = d.h, bx = d.bx, tp = d.tp;
    let i0 = 0, i1 = n - 1, top = 0;
    while (i0 < n && !(tp[i0] > 0)) i0++;
    while (i1 > i0 && !(tp[i1] > 0)) i1--;
    if (i1 - i0 < 2) return;
    for (let i = i0; i <= i1; i++) top = Math.max(top, h[i] * tp[i]);
    if (top < 0.4) return;
    const X = (i) => Math.min(p.x + i * DS, p.x + p.w);
    // Under the crest the snow hangs a little over the panel's front edge (lumpy, like a
    // cornice), which is what makes it read as a soft cap sitting on the glass, not a line.
    const lo = (i) => bx[i] + overhang(p, d, i) * tp[i];
    const ovm = top * 1.15 * clamp(K.dh, 0.4, 2) + 0.6;
    // Energy: the drift is drawn into a picture of its own, and that is drawn each frame; the
    // picture is made again only when the snow has changed by a quarter of a pixel somewhere
    // (it grows slowly, a flake lands), the panel moved, or the colours or depth changed.
    const ox = p.x - 4, oy = Math.floor((p.y - top * 1.3 - 4) / 4) * 4, cw = p.w + 8, ch = Math.ceil((p.y + ovm + 6 - oy) / 4) * 4;
    // (Round 47: the crest's own height is no reason by itself: see the pace below.)
    const key = ox + ',' + p.y + ',' + cw + ',' + p.rr + ',' + dpr;
    let stale = !d.cv || d.key !== key || d.pal !== C || d.hc.length !== n;
    if (!stale && rt - d.at > 0.12) for (let i = i0; i <= i1; i++) if (Math.abs(h[i] - d.hc[i]) > 0.25) { stale = true; break; }
    if (stale) {
      if (!d.cv) d.cv = document.createElement('canvas');
      const W2 = Math.ceil(cw * dpr), H2 = Math.ceil(ch * dpr);
      if (d.cv.width !== W2 || d.cv.height !== H2) { d.cv.width = W2; d.cv.height = H2; }
      const g = d.cv.getContext('2d');
      g.setTransform(1, 0, 0, 1, 0, 0);
      g.clearRect(0, 0, W2, H2);
      g.setTransform(dpr, 0, 0, dpr, -ox * dpr, -oy * dpr);
      const crest = () => {
        g.beginPath();
        g.moveTo(X(i0), bx[i0]);
        for (let i = i0; i <= i1; i++) g.lineTo(X(i), bx[i] - h[i] * tp[i]);
      };
      const under = () => {
        g.beginPath();
        g.moveTo(X(i0), bx[i0]);
        for (let i = i0; i <= i1; i++) g.lineTo(X(i), lo(i));
      };
      g.lineJoin = 'round'; g.lineCap = 'round';
      // Round 47 — the drift behind: a little higher here and there, in the shade.
      g.beginPath();
      g.moveTo(X(i0), bx[i0]);
      for (let i = i0; i <= i1; i++) g.lineTo(X(i), bx[i] - h[i] * tp[i] * d.bk[i]);
      g.lineTo(X(i1), bx[i1]);
      g.closePath();
      g.fillStyle = rgba(mix(C.shade, C.snow, dark ? 0.15 : 0.4), 1);
      g.fill();
      // Its soft shadow on the glass under it (in the light also a fine slate line round it,
      // so white snow shows on white glass).
      under();
      g.strokeStyle = C.line ? rgba(C.line, 0.2) : 'rgba(0,0,0,.3)';
      g.lineWidth = 5;
      g.stroke();
      if (C.line) {
        crest();
        g.strokeStyle = rgba(C.line, 0.42); g.lineWidth = 1.6;
        g.stroke();
        under();
        g.strokeStyle = rgba(C.line, 0.38); g.lineWidth = 1.5;
        g.stroke();
      }
      crest();
      for (let i = i1; i >= i0; i--) g.lineTo(X(i), lo(i));
      g.closePath();
      const gr = g.createLinearGradient(0, p.y - top, 0, p.y + ovm);
      gr.addColorStop(0, rgba(C.snow, 1));
      gr.addColorStop(0.45, rgba(C.snow, 1));
      gr.addColorStop(1, rgba(C.shade, 1));
      g.fillStyle = gr;
      g.fill();
      // Round 47 — volume: a cool shade along the lower side, and in the hollows between heaps.
      g.save();
      g.clip();
      under();
      for (const [w, a] of [[7, 0.22], [3.5, 0.34]]) { g.strokeStyle = rgba(mix(C.shade, [70, 96, 150], 0.45), a); g.lineWidth = w; g.stroke(); }
      for (let i = i0 + 3; i <= i1 - 3; i += 2) {
        const sl = (h[i + 3] - h[i - 3]) / (6 * DS);
        if (sl > 0.02) { g.fillStyle = rgba(C.shade, Math.min(0.45, sl * 1.6)); g.fillRect(X(i) - DS, bx[i] - h[i] * tp[i], DS * 2, h[i] * 0.75 + 1); }
      }
      g.restore();
      // Its crest catches the light.
      crest();
      g.strokeStyle = rgba(C.crest, dark ? 0.7 : 0.95); g.lineWidth = 0.9;
      g.stroke();
      d.key = key; d.pal = C; d.at = rt; d.ox = ox; d.oy = oy; d.cw = W2 / dpr; d.ch = H2 / dpr;
      if (d.hc.length !== n) d.hc = new Float32Array(n);
      d.hc.set(h);
    }
    ctx.globalCompositeOperation = 'source-over';
    ctx.globalAlpha = clamp(A, 0, 1);
    ctx.drawImage(d.cv, d.ox, d.oy, d.cw, d.ch);
    ctx.globalAlpha = 1;
    // Glints now and then, in the dark.
    if (dark) {
      ctx.globalCompositeOperation = 'lighter';
      for (const q of d.gls) {
        const i = clamp(q.i, i0, i1), hh = h[i] * tp[i];
        if (hh < 1.5) continue;
        const k = Math.pow(Math.max(0, Math.sin(rt * q.w + q.ph)), 14);
        if (k < 0.02) continue;
        ctx.globalAlpha = clamp(k * A, 0, 1);
        const r = 3.4 * k + 1;
        ctx.drawImage(sprites.twinkle, X(i) - r, bx[i] - hh * 0.75 - r, r * 2, r * 2);
      }
      ctx.globalAlpha = 1;
      ctx.globalCompositeOperation = 'source-over';
    }
  }
  // Round 44 — icicles hanging from the snow's front edge where it lies flat: they grow over a
  // minute and a half (on the little stage in a few seconds), each to a length of its own, as
  // long as the panel's first line of text leaves room; now and then a drop forms at a tip
  // and falls.
  function icicles(p, s, d, dt, A, quick) {
    s.icy = Math.min(1, (s.icy || 0) + (dt * K.spd * K.dr) / (quick ? 4 : 90));
    const k = ease(s.icy);
    if (k < 0.02) return;
    const sz = Math.sqrt(K.size), room = (p.tclear === undefined ? 14 : p.tclear) - 3;
    const Lm = Math.min((9 + 6 * Math.min(2, K.dh)) * sz, room);
    if (Lm < 2.5) return;
    const X = (i) => Math.min(p.x + i * DS, p.x + p.w);
    ctx.globalCompositeOperation = 'source-over';
    ctx.lineJoin = 'round';
    for (const q of d.ic) {
      const i = q.i;
      if (i < 0 || i >= d.n || !(d.tp[i] > 0.85) || d.h[i] < 1.5) continue;
      const x = X(i), y = d.bx[i] + overhang(p, d, i) * d.tp[i] - 1.2;
      const l = q.L * Lm * k, w = q.w * sz * (0.6 + 0.4 * k);
      if (l < 1 || !sprites.icicle) continue;
      ctx.globalAlpha = clamp(A * 1.1, 0, 1);
      ctx.drawImage(sprites.icicle, x - w, y, w * 2, l);
      // Now and then, once it has grown, a drop at its tip falls.
      if (k > 0.9 && dt > 0) {
        q.drip -= dt * K.spd;
        if (q.drip <= 0) {
          q.drip = rnd(5, 16);
          if (!s.drops) s.drops = [];
          if (s.drops.length < 12) s.drops.push({ x, y: y + l, vy: 0, t: 0, r: rnd(0.8, 1.2) * sz });
        }
      }
    }
    if (s.drops && s.drops.length) {
      for (let j = s.drops.length - 1; j >= 0; j--) {
        const q = s.drops[j];
        q.t += dt;
        // (It swells at the tip for half a second, then falls.)
        if (q.t > 0.5) { q.vy += 900 * dt; q.y += q.vy * dt; }
        if (q.t > 1.4 || q.y > p.y + p.h) { s.drops.splice(j, 1); continue; }
        const r = q.r * (q.t < 0.5 ? 0.4 + 1.2 * q.t : 1);
        ctx.globalAlpha = clamp(A * (q.t > 0.9 ? (1.4 - q.t) / 0.5 : 1), 0, 1);
        ctx.fillStyle = dark ? 'rgba(220,236,255,.9)' : 'rgba(150,176,214,.9)';
        ctx.beginPath(); ctx.ellipse(q.x, q.y + r, r, r * (q.t > 0.5 ? 1.5 : 1.1), 0, 0, TAU); ctx.fill();
      }
    }
    ctx.globalAlpha = 1;
  }
  // Frost in the corners of the glass, clipped to the panel: full at the bottom, smaller at the
  // top (under the snow).
  function frost(p, s, dt, A, quick) {
    s.fr = Math.min(1, (s.fr || 0) + (dt * K.spd) / (quick ? 3 : 32));
    const k = ease(s.fr);
    if (k <= 0.01 || K.frost <= 0.01 || !sprites.frost.length) return;
    const R = clamp(80 * Math.sqrt(K.size) * Math.sqrt(K.frost), 14, Math.min(p.w, p.h) * 0.45);
    if (s.fv === undefined) s.fv = (Math.random() * 2) | 0;
    ctx.save();
    rrPath(p, 0.5);
    ctx.clip();
    ctx.globalCompositeOperation = dark ? 'lighter' : 'source-over';
    ctx.globalAlpha = clamp(A * k * (dark ? 0.7 : 0.9) * Math.min(1, 0.35 + 0.65 * K.frost), 0, 1);
    const cs = [[p.x, p.y + p.h, 1, -1, 1], [p.x + p.w, p.y + p.h, -1, -1, 0.9], [p.x, p.y, 1, 1, 0.5], [p.x + p.w, p.y, -1, 1, 0.45]];
    for (let j = 0; j < 4; j++) {
      const c = cs[j], z = (R * c[4] * (0.45 + 0.55 * k)) / FN;
      ctx.setTransform(c[2] * z * dpr, 0, 0, c[3] * z * dpr, c[0] * dpr, c[1] * dpr);
      ctx.drawImage(sprites.frost[(s.fv + j) & 1], 0, 0);
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.restore();
  }
  // Clumps of snow falling off a panel that moved.
  function clumps(list, dt, A) {
    ctx.globalCompositeOperation = C.comp;
    for (let i = list.length - 1; i >= 0; i--) {
      const q = list[i];
      q.t += dt;
      if (q.t > q.life) { list.splice(i, 1); continue; }
      q.vy += 520 * dt; q.vx *= Math.exp(-1.5 * dt);
      q.x += q.vx * dt; q.y += q.vy * dt;
      ctx.globalAlpha = clamp((1 - q.t / q.life) * A, 0, 1);
      const r = q.r * 2.4;
      ctx.drawImage(sprites.flake, q.x - r, q.y - r, r * 2, r * 2);
    }
    ctx.globalAlpha = 1;
  }
  // The garland: a dark wire hung from the top panel's upper edge in shallow swags, a light on
  // it every so often, each glowing and breathing at its own pace, a slow wave running along.
  // Round 44 — a real garland's controller: a program of patterns, a new one about every 7½ s,
  // each easing into the next: the two halves in turns, a light running along, all breathing
  // together, colour after colour, each twinkling on its own, all flashing at once. An unlit
  // light is dim coloured glass, never gone.
  const PROG = 7.5, NPROG = 6;
  const soft = (x) => ease(clamp(x, 0, 1));
  function pattern(m, idx, c, b, t) {
    switch (m) {
      case 0: return soft(0.5 + 2.2 * Math.sin(t * 2.4) * (idx % 2 ? 1 : -1));
      case 1: return Math.pow(0.5 + 0.5 * Math.sin(t * 4 - idx * 0.8), 4);
      case 2: return 0.12 + 0.88 * ease(0.5 + 0.5 * Math.sin(t * 1.5));
      case 3: return Math.pow(Math.max(0, Math.sin(t * 1.8 - c * 1.2566)), 2);
      case 4: return soft(0.5 + 3 * (Math.sin(t * b.w * 4 + b.ph) + 0.35));
      default: return soft(0.5 + 6 * Math.sin(t * 7.5));
    }
  }
  function blinkLum(idx, c, b) {
    const t = rt, m = Math.floor(t / PROG) % NPROG, f = soft((t % PROG) / 0.8);
    const now = pattern(m, idx, c, b, t);
    return f >= 1 ? now : pattern((m + NPROG - 1) % NPROG, idx, c, b, t) * (1 - f) + now * f;
  }
  function garland(p, s, A) {
    const x0 = p.x + p.rr + 4, x1 = p.x + p.w - p.rr - 4, len = x1 - x0;
    if (len < 60) return;
    let bs = Math.sqrt(K.size);
    let spans = Math.max(1, Math.round(len / (120 * bs)));
    let sw = len / spans, sag = Math.min(7 * bs, sw * 0.1);
    // Hung in swags, its lowest lights reach about 16 px into the panel. Where the panel's first
    // line of text is nearer its top than that (the calendar on a phone), it runs along the top
    // edge instead, a little smaller, its lights turned up and down in turn.
    const flat = p.gclear !== undefined && p.gclear < 1 + sag + 8 * bs + 3;
    if (flat) { bs *= 0.85; spans = Math.max(1, Math.round(len / (64 * bs))); sw = len / spans; sag = 1.4 * bs; }
    const y0 = p.y + (flat ? 0.5 : 1), off = (flat ? 3.9 : 4.2) * bs;
    const per = flat ? Math.max(2, Math.round(sw / (22 * bs))) : Math.max(2, Math.round(sw / (30 * bs)));
    const nb = spans * per;
    if (!s.gb || s.gb.length !== nb) {
      s.gb = [];
      for (let i = 0; i < nb; i++) s.gb.push({ ph: Math.random() * TAU, w: rnd(0.45, 1.2), c: i % BULBS.length });
    }
    ctx.globalCompositeOperation = 'source-over';
    ctx.globalAlpha = 1;
    ctx.strokeStyle = rgba(C.wire, C.wireA * Math.min(1, A * 1.2));
    ctx.lineWidth = 1.1; ctx.lineCap = 'round';
    ctx.beginPath();
    for (let k = 0; k < spans; k++) {
      const a = x0 + k * sw;
      ctx.moveTo(a, y0);
      ctx.quadraticCurveTo(a + sw / 2, y0 + 2 * sag, a + sw, y0);
    }
    ctx.stroke();
    for (let k = 0, idx = 0; k < spans; k++) {
      for (let j = 0; j < per; j++, idx++) {
        const b = s.gb[idx], col = (cfg.warm ? WARM : BULBS)[b.c];
        const u = (j + 0.5) / per, x = x0 + (k + u) * sw, y = y0 + 4 * sag * u * (1 - u);
        const ang = Math.atan((4 * sag * (1 - 2 * u)) / sw) * 0.6 + (flat && idx % 2 ? Math.PI : 0);
        const blink = cfg.blink !== false;
        const lum = blink ? 0.06 + 0.94 * blinkLum(idx, b.c, b)
          : (0.5 + 0.5 * ease(0.5 + 0.5 * Math.sin(rt * b.w * 2 + b.ph))) * (0.82 + 0.18 * Math.sin(rt * 1.3 - idx * 0.5));
        const cx = x - Math.sin(ang) * off, cy = y + Math.cos(ang) * off;
        ctx.globalCompositeOperation = dark ? 'lighter' : 'source-over';
        ctx.globalAlpha = clamp(lum * A * (dark ? 0.75 : 0.55), 0, 1);
        const gr = 14 * bs * (0.75 + 0.35 * lum);
        if (lum > 0.08) ctx.drawImage((cfg.warm ? sprites.warm : sprites.bulbs)[b.c], cx - gr, cy - gr, gr * 2, gr * 2);
        ctx.globalCompositeOperation = 'source-over';
        ctx.globalAlpha = clamp(A * 1.25, 0, 1);
        // (Its little cap: square to the wire, the swag's slight tilt is too small to see.)
        ctx.fillStyle = 'rgb(58,64,60)';
        ctx.fillRect(x - 1.25 * bs, Math.cos(ang) > 0 ? y - 0.2 : y - 1.9 * bs, 2.5 * bs, 2.1 * bs);
        const lit = mix(col, WHITE, 0.12 + (dark ? 0.45 : 0.25) * lum);
        ctx.fillStyle = rgba(blink ? mix(mix(col, BLACK, dark ? 0.6 : 0.32), lit, clamp(lum * 1.4, 0, 1)) : lit, 1);
        ctx.beginPath(); ctx.ellipse(cx, cy, 2.7 * bs, 3.8 * bs, ang, 0, TAU); ctx.fill();
        if (!dark) { ctx.strokeStyle = rgba(mix(col, BLACK, 0.45), 0.55); ctx.lineWidth = 0.7; ctx.stroke(); }
        ctx.fillStyle = 'rgba(255,255,255,' + (blink ? 0.25 + 0.65 * lum : 0.45 + 0.45 * lum).toFixed(3) + ')';
        ctx.beginPath(); ctx.arc(cx - 0.8 * bs, cy - 1.2 * bs, 0.75 * bs, 0, TAU); ctx.fill();
      }
    }
    ctx.globalAlpha = 1;
  }


  // The near flakes, in front of everything: small and sharp, at different depths (nearer:
  // bigger, faster, some of them crystals), swaying, carried by the wind and its gusts,
  // swirling out of the pointer's way. The nearer ones that cross a panel's top may land and
  // add to its snow. Their number follows the window's area (a phone has fewer). Settings'
  // little stage has a few of its own, kept inside it.
  const flakes = [], boxFlakes = new WeakMap();
  const ptr = { x: -1e4, y: -1e4, vx: 0, vy: 0, t: -1e4 };
  document.addEventListener('pointermove', (e) => {
    if (kind !== 'snow') return;
    const now = performance.now(), gap = now - ptr.t, d = Math.max(8, gap) / 1000;
    const vx = clamp((e.clientX - ptr.x) / d, -3000, 3000), vy = clamp((e.clientY - ptr.y) / d, -3000, 3000);
    ptr.vx = gap > 120 ? 0 : ptr.vx * 0.6 + vx * 0.4;
    ptr.vy = gap > 120 ? 0 : ptr.vy * 0.6 + vy * 0.4;
    ptr.x = e.clientX; ptr.y = e.clientY; ptr.t = now;
  }, { capture: true, passive: true });
  function respawn(f, w, h, anywhere) {
    const z = (f.z = Math.pow(Math.random(), 1.5)), sz = Math.sqrt(K.size);
    f.r = (0.9 + 2 * z) * sz;
    f.vy = (15 + 40 * z) * rnd(0.85, 1.15);
    f.cr = z > 0.72 && Math.random() < 0.45;
    f.ex = 0; f.ey = 0;
    f.x = Math.random() * (w + 60) - 30;
    f.y = anywhere ? Math.random() * h : -rnd(6, 40);
    f.a = anywhere ? 0 : 1;
    return f;
  }
  function moveFlakes(list, dt, X0, Y0, w, h, tops, A, now, share) {
    const want = Math.min(260, Math.round(((w * h) / 10000) * K.dens * share));
    const empty = list.length === 0;
    while (list.length < want) list.push(respawn({ ph: Math.random() * TAU, sw: rnd(0.5, 1.3), rot: Math.random() * TAU, vr: rnd(-0.9, 0.9) }, w, h, empty || list.length > want * 0.6));
    if (list.length > want) list.length = want;
    const sz = Math.sqrt(K.size), wind = 24 * K.wind;
    const gust = gustAt(rt);
    const near = now - ptr.t < 260, R = 95 * sz, R2 = R * R, px = ptr.x - X0, py = ptr.y - Y0;
    ctx.globalCompositeOperation = C.comp;
    for (const f of list) {
      if (dt > 0) {
        const y0 = f.y;
        if (near) {
          const dx = f.x - px, dy = f.y - py, d2 = dx * dx + dy * dy;
          if (d2 < R2) {
            const d = Math.sqrt(d2) + 1, q = (1 - d / R) * (1 - d / R);
            f.ex += ((dx / d) * 700 + ptr.vx * 1.6) * q * dt;
            f.ey += ((dy / d) * 700 + ptr.vy * 1.6) * q * dt;
          }
        }
        const e = Math.exp(-1.7 * dt);
        f.ex *= e; f.ey *= e;
        const sway = Math.cos(rt * f.sw + f.ph) * (8 + 10 * f.z);
        f.x += ((wind * gust * (0.45 + 0.55 * f.z) + sway) * K.spd + f.ex) * dt;
        f.y += (f.vy * K.spd + f.ey) * dt;
        f.rot += f.vr * dt * K.spd;
        if (f.a < 1) f.a = Math.min(1, f.a + dt / 0.8);
        let gone = f.y > h + 14;
        if (tops && !gone && f.z > 0.45 && f.ey < 40) {
          const lx = f.x + X0;
          for (const q of tops) {
            const p = q.p, d = q.s.dr;
            if (!d || lx < p.x || lx > p.x + p.w) continue;
            const i = Math.round((lx - p.x) / DS);
            if (i < 0 || i >= d.n || !(d.tp[i] > 0.3)) continue;
            const yl = d.bx[i] - d.h[i] * d.tp[i] - Y0;
            if (y0 < yl && f.y >= yl) {
              if (Math.random() < 0.45 + 0.45 * f.z) { addSnow(d, i, (0.6 + 0.9 * f.z) * sz); gone = true; }
              break;
            }
          }
        }
        if (gone) respawn(f, w, h, false);
        else if (f.x > w + 30) f.x -= w + 60;
        else if (f.x < -30) f.x += w + 60;
      }
      const al = clamp((dark ? 0.32 + 0.58 * f.z : 0.55 + 0.45 * f.z) * A * f.a, 0, 1);
      if (al < 0.01) continue;
      ctx.globalAlpha = al;
      const x = f.x + X0, y = f.y + Y0;
      // (Crystals catch the light as they turn, in the dark; the very nearest flakes are out of
      // focus there: big, soft and faint.)
      if (f.cr) {
        if (dark) ctx.globalAlpha = clamp(al * (0.75 + 0.7 * Math.pow(Math.max(0, Math.sin(f.rot * 2.3)), 10)), 0, 1);
        const r = f.r * 3.4;
        blit(sprites.crystal, x, y, r, r, f.rot);
      } else if (dark && f.z > 0.92 && sprites.bokeh) {
        ctx.globalAlpha = al * 0.32;
        const r = f.r * 5.5;
        ctx.drawImage(sprites.bokeh, x - r, y - r, r * 2, r * 2);
      } else { const r = f.r * (dark ? 2.5 : 3); ctx.drawImage(sprites.flake, x - r, y - r, r * 2, r * 2); }
    }
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'source-over';
  }
  // The wind's gusts (0.2–1), slow and irregular; the flakes and the sound follow them.
  const gustAt = (t) => 0.6 + 0.4 * Math.sin(t * 0.23) * Math.sin(t * 0.097 + 1.3);
  // The flakes of a frame: the window's (quieter under an open sheet, none under Settings), then
  // each little stage's, clipped to it (and to the pane it scrolls in).
  function snowfall(dt, now, tops) {
    if (!sprites.flake) return;
    const me = ms * ms * (3 - 2 * ms), under = 1 - (mSet ? 1 : 0.65) * me;
    const A = K.str * (mz >= 0 ? under : 1);
    const app = tops.filter((q) => !q.p.box);
    if (A > 0.003) moveFlakes(flakes, dt, 0, 0, W, H, app, A, now, 1);
    const seen = new Set();
    for (const p of panels) {
      const box = p.box;
      if (!box || seen.has(box) || !box.isConnected) continue;
      seen.add(box);
      const b = box.getBoundingClientRect();
      if (b.width < 40 || b.height < 40) continue;
      const v = p.sc && p.sc.isConnected ? p.sc.getBoundingClientRect() : null;
      if (v && (b.bottom <= v.top || b.top >= v.bottom)) continue;
      let list = boxFlakes.get(box);
      if (!list) boxFlakes.set(box, (list = []));
      ctx.save();
      if (v) { ctx.beginPath(); ctx.rect(v.left, v.top, v.width, v.height); ctx.clip(); }
      rrect(b.left, b.top, b.width, b.height, Math.min(p.br, b.width / 2, b.height / 2));
      ctx.clip();
      moveFlakes(list, dt, b.left, b.top, b.width, b.height, tops.filter((q) => q.p.box === box), K.str, now, 1.6);
      ctx.restore();
    }
  }

  // ---- clicks ----
  const bursts = [];
  const HIT = 'button, a[href], [role="button"], [role="switch"], [role="radio"], [role="tab"], [role="menuitem"], [role="option"], [role="checkbox"], label, select, summary, .ev, .mv-chip, .fx-preview';
  function burst(x, y) {
    // Click size C: lengths and reach go with it, small particles with its square root (so a
    // small burst keeps visible drops and a big one no blobs), their number in between.
    const C = K.click, rC = Math.sqrt(C), nC = Math.pow(C, 0.75);
    const n = (k) => Math.max(2, Math.round(k * (0.35 + 0.65 * K.dens) * nC));
    const S = K.size, L = S * C;
    if (kind === 'water') {
      // Rings of waves on the surface, lit on their slopes; a small dome of water where it
      // struck; a splash of drops that fly, fall, land on the glass and dry.
      for (const [d0, r, a] of [[0, 62, 1], [0.11, 46, 0.75], [0.22, 32, 0.5]]) bursts.push({ k: 'wring', x, y, t: -d0, life: 1.05, r: r * L, a, w: Math.sqrt(S * C) });
      bursts.push({ k: 'dome', x, y, t: 0, life: 0.3, r: 6 * S * rC });
      for (let i = 0, m = n(9); i < m; i++) {
        // Thrown up and pulled down: how far a drop gets goes with its speed squared.
        const a = -Math.PI / 2 + rnd(-1.15, 1.15), v = rnd(110, 260) * Math.sqrt(S) * rC;
        bursts.push({ k: 'splash', x, y, vx: Math.cos(a) * v, vy: Math.sin(a) * v, t: 0, life: rnd(1.6, 2.6), r: rnd(1.4, 3.2) * S * rC, land: y + rnd(-4, 46) * C, landed: -1 });
      }
      ripples.push({ x: x / Math.max(1, W), y: 1 - y / Math.max(1, H), t0: rt, a: 1, c: C });
      if (ripples.length > 4) ripples.shift();
    } else if (kind === 'magic') {
      // A drop of ink: a dark cloud blooming out, fingers of it curling away, dissolving.
      bursts.push({ k: 'ink', x, y, t: 0, life: 2.1, r: 46 * L, rot: Math.random() * TAU });
      for (let i = 0, m = n(7); i < m; i++) {
        // Only the water slows them: how far a finger gets goes with its speed.
        const a = (i / m) * TAU + rnd(-0.35, 0.35);
        bursts.push({ k: 'finger', x, y, a, v: rnd(110, 200) * Math.sqrt(S) * C, c: rnd(-2.4, 2.4), t: 0, life: rnd(1.4, 2.1), w: rnd(3, 5.5) * S * rC, P: [x, y], gap: 0, sp: i % 3, cz: C });
      }
      for (let i = 0, m = Math.max(1, Math.round(2 * K.dens * nC)); i < m; i++) {
        bursts.push({ k: 'ember', x: x + rnd(-6, 6) * C, y: y + rnd(-6, 6) * C, vx: rnd(-20, 20) * C, vy: rnd(-40, -18) * C, t: 0, life: rnd(0.9, 1.5), e: Math.random() < 0.4, r: rnd(1, 1.6) * rC, ph: Math.random() * TAU });
      }
    } else if (kind === 'storm') {
      // Round 45 — a press: the clouds light up where it was (`pressFlash`), a soft glow on the
      // glass, two rings as of a drop striking water, a spray of drops thrown up that fall away.
      pressFlash(x, y);
      bursts.push({ k: 'glint', x, y, t: 0, life: 0.4, r: 26 * L });
      bursts.push({ k: 'rring', x, y, t: 0, life: 0.75, r: 34 * L, a: 1 });
      bursts.push({ k: 'rring', x, y, t: -0.13, life: 0.7, r: 22 * L, a: 0.6 });
      for (let i = 0, m = n(12); i < m; i++) {
        const a = -Math.PI / 2 + rnd(-1.25, 1.25), v = rnd(120, 300) * Math.sqrt(S) * rC;
        bursts.push({ k: 'rdrop', x, y, vx: Math.cos(a) * v, vy: Math.sin(a) * v, t: 0, life: rnd(0.45, 0.85) });
      }
    }
    else if (kind === 'stars') {
      // Round 46 — a press lights a star there for a moment, and a ring of light runs out from
      // it through the ceiling's stars (starsFront, `pulse`); now and then a shooting star leaves.
      bursts.push({ k: 'sflare', x, y, t: 0, life: 1.3, r: 26 * L });
      const pu = winState.pulse || (winState.pulse = []);
      if (pu.length > 2) pu.shift();
      pu.push({ x, y, t0: rt });
      if (Math.random() < 0.4) {
        const a = rnd(0, TAU), v = rnd(420, 600) * rC;
        bursts.push({ k: 'smet', x, y, vx: Math.cos(a) * v, vy: Math.sin(a) * v, t: 0, life: rnd(0.5, 0.75), len: rnd(90, 150) * L });
      }
    } else if (kind === 'noir') {
      // Round 45 — a press: a flash bulb's pop (a white burst, gone at once), and a curl of
      // smoke from where it was that rises and spreads.
      bursts.push({ k: 'nflash', x, y, t: 0, life: 0.6, r: 150 * L });
      bursts.push({ k: 'glint', x, y, t: 0, life: 0.3, r: 40 * L });
      for (let i = 0, m = Math.max(2, Math.round(4 * nC)); i < m; i++) {
        bursts.push({ k: 'npuff', x: x + rnd(-5, 5) * C, y: y + rnd(-4, 4) * C, vx: rnd(-12, 12) * C, vy: -rnd(26, 52) * C, t: -(0.05 + i * 0.08), life: rnd(1.8, 2.6), r: rnd(30, 46) * L, rot: Math.random() * TAU, s: i % 3 });
      }
    }
    else if (kind === 'snow') {
      // Round 44 — a puff of snow: a soft cloud (in the dark), powder thrown up and floating
      // down, a crystal or two spinning away.
      if (dark) bursts.push({ k: 'poof', x, y, t: 0, life: 0.9, r: 34 * L });
      for (let i = 0, m = n(16); i < m; i++) {
        const a = -Math.PI / 2 + rnd(-1.4, 1.4), v = rnd(60, 190) * Math.sqrt(S) * C;
        bursts.push({ k: 'powder', x, y, vx: Math.cos(a) * v, vy: Math.sin(a) * v, t: 0, life: rnd(1.1, 1.9), r: rnd(0.9, 2) * Math.sqrt(S) * rC, cr: false });
      }
      for (let i = 0, m = Math.max(1, Math.round(2 * nC)); i < m; i++) {
        const a = Math.random() * TAU, v = rnd(50, 110) * Math.sqrt(S) * C;
        bursts.push({ k: 'powder', x, y, vx: Math.cos(a) * v, vy: Math.sin(a) * v - 40 * C, t: 0, life: rnd(1.4, 2.2), r: rnd(2.4, 3.4) * Math.sqrt(S) * rC, cr: true, rot: Math.random() * TAU, vr: rnd(-3, 3) });
      }
    }
    if (bursts.length > 400) bursts.splice(0, bursts.length - 400);
    kick();
  }
  const embers = [];
  function drawBursts(dt) {
    const A = K.str;
    const dk = 1 / DROP;
    embers.length = 0;
    for (let i = bursts.length - 1; i >= 0; i--) {
      const b = bursts[i];
      b.t += dt;
      if (b.t > b.life) { bursts.splice(i, 1); continue; }
      if (b.t < 0) continue;
      const k = b.t / b.life;
      switch (b.k) {
        case 'wring': {
          // A crest: its outer slope lit where it faces the light, shadowed opposite; the
          // inner slope the other way round; a fine refracting line along its top.
          ctx.globalCompositeOperation = 'source-over';
          const r = 3 + (b.r - 3) * (1 - Math.pow(1 - k, 2.2));
          const f = Math.pow(1 - k, 1.3) * b.a * Math.min(1.4, A);
          const w = (3 + 4.5 * k) * b.w;
          const gx = LX * r, gy = LY * r;
          let g = ctx.createLinearGradient(b.x + gx, b.y + gy, b.x - gx, b.y - gy);
          g.addColorStop(0, rgba(C.hi, 0.9 * f)); g.addColorStop(0.5, rgba(C.hi, 0.12 * f)); g.addColorStop(0.5, rgba(C.edge, 0.12 * f)); g.addColorStop(1, rgba(C.edge, 0.6 * f));
          ctx.strokeStyle = g; ctx.lineWidth = w * 0.55;
          ctx.beginPath(); ctx.arc(b.x, b.y, r + w * 0.3, 0, TAU); ctx.stroke();
          g = ctx.createLinearGradient(b.x + gx, b.y + gy, b.x - gx, b.y - gy);
          g.addColorStop(0, rgba(C.edge, 0.5 * f)); g.addColorStop(0.5, rgba(C.edge, 0.1 * f)); g.addColorStop(0.5, rgba(C.hi, 0.1 * f)); g.addColorStop(1, rgba(C.hi, 0.7 * f));
          ctx.strokeStyle = g; ctx.lineWidth = w * 0.5;
          ctx.beginPath(); ctx.arc(b.x, b.y, Math.max(1, r - w * 0.3), 0, TAU); ctx.stroke();
          ctx.strokeStyle = rgba(C.edge, 0.2 * f); ctx.lineWidth = 0.8;
          ctx.beginPath(); ctx.arc(b.x, b.y, r, 0, TAU); ctx.stroke();
          break;
        }
        case 'dome': {
          ctx.globalCompositeOperation = 'source-over';
          const r = b.r * (1 - k * 0.7) * dk;
          ctx.globalAlpha = clamp((1 - k) * A, 0, 1);
          ctx.drawImage(sprites.drop, b.x - r, b.y - r, r * 2, r * 2);
          ctx.globalAlpha = 1;
          break;
        }
        case 'splash': {
          ctx.globalCompositeOperation = 'source-over';
          let al = 1, st = 1, rot = 0;
          if (b.landed < 0) {
            b.vy += 900 * dt; b.x += b.vx * dt; b.y += b.vy * dt;
            if (b.vy > 0 && b.y >= b.land) { b.landed = b.t; b.r *= 1.15; }
            const sp = Math.hypot(b.vx, b.vy);
            st = 1 + Math.min(0.7, sp / 650);
            rot = Math.atan2(b.vy, b.vx) - Math.PI / 2;
          } else {
            al = 1 - (b.t - b.landed) / (b.life - b.landed);
          }
          const rx = b.r * dk * (b.landed < 0 ? 1 : 0.75 + 0.25 * al);
          ctx.globalAlpha = clamp(Math.min(1, al * 2) * Math.min(1, A), 0, 1);
          blit(sprites.drop, b.x, b.y, rx, rx * st, rot);
          ctx.globalAlpha = 1;
          break;
        }
        case 'ink': {
          ctx.globalCompositeOperation = 'source-over';
          const e = 1 - Math.exp(-4.5 * k);
          const r = b.r * (0.25 + 0.75 * e);
          const al = Math.pow(1 - k, 1.4) * Math.min(1, k * 12) * A * C.inkA;
          // In the dark, its rim lit faintly first; the ink then darkens the middle.
          if (C.litA > 0) {
            ctx.globalCompositeOperation = 'lighter';
            ctx.globalAlpha = clamp(al * 0.55, 0, 1);
            blit(sprites.fringe, b.x, b.y, r * 1.4, r * 1.25, b.rot + k);
            ctx.globalCompositeOperation = 'source-over';
          }
          for (let j = 0; j < 3; j++) {
            ctx.globalAlpha = clamp(al * (0.95 - j * 0.2), 0, 1);
            const a = b.rot + j * 2.1;
            blit(sprites.ink[j], b.x + Math.cos(a) * r * 0.22, b.y + Math.sin(a) * r * 0.22, r * (1 + j * 0.2), r * (0.85 + j * 0.15), a + k * 0.8);
          }
          ctx.globalAlpha = 1;
          break;
        }
        case 'finger': {
          b.a += b.c * dt * (0.3 + k);
          b.v *= Math.exp(-2.6 * dt);
          const dx = Math.cos(b.a) * b.v * dt, dy = Math.sin(b.a) * b.v * dt - 6 * dt * b.cz;
          b.x += dx; b.y += dy; b.gap += Math.hypot(dx, dy);
          if (b.gap > 2.5 * Math.max(1, b.cz)) { b.gap = 0; b.P.push(b.x, b.y); if (b.P.length > 80) b.P.splice(0, 2); }
          const env = Math.pow(1 - k, 1.2) * Math.min(1, k * 10) * A * C.inkA;
          inkStrand(b.P, b.w * 0.45, b.w * 1.2, env * 1.8);
          ctx.globalAlpha = clamp(env * 0.6, 0, 1);
          const r = b.w * 2.2 * (0.6 + k);
          blit(sprites.ink[b.sp], b.x, b.y, r, r * 0.85, b.a);
          ctx.globalAlpha = 1;
          break;
        }
        case 'ember': {
          b.vy *= Math.exp(-0.8 * dt);
          embers.push(b);
          break;
        }
        case 'glint': {
          ctx.globalCompositeOperation = C.comp;
          ctx.globalAlpha = clamp((1 - k) * 0.9 * A, 0, 1);
          const r = b.r * (0.6 + 0.4 * k);
          ctx.drawImage(sprites.glow, b.x - r, b.y - r, r * 2, r * 2);
          ctx.globalAlpha = 1;
          break;
        }
        case 'rring': {
          ctx.globalCompositeOperation = C.comp;
          const r = 2 + (b.r - 2) * (1 - Math.pow(1 - k, 2.2));
          ctx.strokeStyle = rgba(C.drop, Math.pow(1 - k, 1.4) * 0.75 * b.a * Math.min(1.3, A));
          ctx.lineWidth = 1.3 * (1 - 0.5 * k);
          ctx.beginPath(); ctx.arc(b.x, b.y, r, 0, TAU); ctx.stroke();
          break;
        }
        case 'rdrop': {
          ctx.globalCompositeOperation = C.comp;
          b.vy += 900 * dt;
          b.x += b.vx * dt; b.y += b.vy * dt;
          ctx.strokeStyle = rgba(C.drop, Math.min(1, (1 - k) * 1.6) * 0.8 * Math.min(1.3, A));
          ctx.lineWidth = 1.2; ctx.lineCap = 'round';
          ctx.beginPath(); ctx.moveTo(b.x, b.y); ctx.lineTo(b.x - b.vx * 0.022, b.y - b.vy * 0.022); ctx.stroke();
          break;
        }
        case 'sflare': {
          ctx.globalCompositeOperation = C.comp;
          const e = Math.min(1, k * 9) * Math.pow(1 - k, 1.8);
          ctx.globalAlpha = clamp(e * 0.45 * A, 0, 1);
          const g = b.r * 1.5 * (0.75 + 0.25 * k);
          ctx.drawImage(sprites.glow, b.x - g, b.y - g, g * 2, g * 2);
          if (sprites.pts.length) {
            ctx.globalAlpha = clamp(e * A, 0, 1);
            const r = b.r * 0.42;
            ctx.drawImage(sprites.pts[1 % sprites.pts.length], b.x - r, b.y - r, r * 2, r * 2);
          }
          ctx.globalAlpha = 1;
          break;
        }
        case 'sdust': {
          ctx.globalCompositeOperation = C.comp;
          const drag = Math.exp(-2.8 * dt);
          b.vx *= drag; b.vy = b.vy * drag + 14 * dt;
          b.x += b.vx * dt; b.y += b.vy * dt;
          const tw = 0.55 + 0.45 * Math.sin(b.t * 22 + b.ph);
          ctx.globalAlpha = clamp(Math.min(1, (1 - k) * 2) * tw * A, 0, 1);
          const r = b.r * 3;
          ctx.drawImage(b.r > 2.2 ? sprites.glint : sprites.star, b.x - r, b.y - r, r * 2, r * 2);
          ctx.globalAlpha = 1;
          break;
        }
        case 'smet': {
          ctx.globalCompositeOperation = C.comp;
          b.x += b.vx * dt; b.y += b.vy * dt;
          const e = Math.min(1, k * 8) * (1 - k), sp = Math.hypot(b.vx, b.vy) || 1, Lm = b.len * Math.min(1, k * 3);
          const g = ctx.createLinearGradient(b.x, b.y, b.x - (b.vx / sp) * Lm, b.y - (b.vy / sp) * Lm);
          g.addColorStop(0, rgba(C.meteor, clamp(0.9 * e * A, 0, 1))); g.addColorStop(1, rgba(C.meteor, 0));
          ctx.strokeStyle = g; ctx.lineWidth = 1.1; ctx.lineCap = 'round';
          ctx.beginPath(); ctx.moveTo(b.x, b.y); ctx.lineTo(b.x - (b.vx / sp) * Lm, b.y - (b.vy / sp) * Lm); ctx.stroke();
          break;
        }
        case 'nflash': {
          // A flash bulb: a white light that fills the space around at once and dies away.
          ctx.globalCompositeOperation = C.comp;
          const r = b.r * (0.75 + 0.25 * k);
          ctx.globalAlpha = clamp(Math.pow(1 - k, 2.2) * (dark ? 0.75 : 0.9) * Math.min(1.3, A), 0, 1);
          ctx.drawImage(sprites.glow, b.x - r, b.y - r, r * 2, r * 2);
          ctx.globalAlpha = 1;
          break;
        }
        case 'npuff': {
          ctx.globalCompositeOperation = 'source-over';
          const drag = Math.exp(-1.2 * dt);
          b.vx *= drag; b.vy *= drag;
          b.x += b.vx * dt; b.y += b.vy * dt;
          const r = b.r * (0.5 + 1.6 * Math.sqrt(k));
          ctx.globalAlpha = clamp(Math.min(1, k * 5) * Math.pow(1 - k, 1.2) * (dark ? 1 : 0.8) * A, 0, 1);
          blit(sprites.smoke[b.s], b.x, b.y, r, r * 0.85, b.rot + k * 0.6);
          ctx.globalAlpha = 1;
          break;
        }
        case 'poof': {
          ctx.globalCompositeOperation = C.comp;
          const r = b.r * (0.35 + 0.65 * (1 - Math.pow(1 - k, 2.4)));
          ctx.globalAlpha = clamp((1 - k) * 0.5 * A, 0, 1);
          ctx.drawImage(sprites.flake, b.x - r, b.y - r, r * 2, r * 2);
          ctx.globalAlpha = 1;
          break;
        }
        case 'powder': {
          ctx.globalCompositeOperation = C.comp;
          const drag = Math.exp(-2.4 * dt);
          b.vx *= drag; b.vy = b.vy * drag + 90 * dt;
          b.x += b.vx * dt; b.y += b.vy * dt;
          ctx.globalAlpha = clamp(Math.min(1, (1 - k) * 2.2) * Math.min(1, k * 14 + 0.3) * A, 0, 1);
          if (b.cr) { b.rot += b.vr * dt; const R = b.r * 3; blit(sprites.crystal, b.x, b.y, R, R, b.rot); }
          else { const R = b.r * 2.6; ctx.drawImage(sprites.flake, b.x - R, b.y - R, R * 2, R * 2); }
          ctx.globalAlpha = 1;
          break;
        }
      }
    }
    // The embers go on top, moved by the same rules as the edge sparks (which age them).
    if (embers.length) {
      for (const b of embers) b.t -= dt * K.spd;
      motes(embers, dt, A);
    }
    ctx.globalCompositeOperation = 'source-over';
    ctx.globalAlpha = 1;
  }

  document.addEventListener('pointerdown', (e) => {
    if (kind === 'off' || !cfg.clicks || blocked() || document.hidden) return;
    // On buttons and the like, or (by choice) wherever you press.
    const el = e.target && e.target.closest ? e.target : null;
    const t = el && (cfg.click_any ? el : el.closest(HIT));
    if (!t || t.disabled) return;
    burst(e.clientX, e.clientY);
  }, { capture: true, passive: true });

  // ---- previews (Settings → Effects) ----
  // Round 39 — a preview is a 2D copy of the one field (never a canvas of its own on the GPU: the
  // field keeps the page's only WebGL context), at most about 20 times a second (each copy reads
  // the field back from the GPU). A new one fades in once it has its first picture (style.css),
  // so the stage never shows empty and then filled.
  let prevBlank = false, prevAt = 0;
  function drawPreviews(fresh) {
    if (!fresh && prevBlank) return;
    const now = performance.now(), due = now - prevAt >= 48;
    if (fresh && due) prevAt = now;
    for (const c of document.querySelectorAll('canvas.fx-prev-bg')) {
      const w = c.clientWidth, h = c.clientHeight;
      if (!w || !h) continue;
      if (fresh && c.__drawn && !due) continue;
      if (c.width !== Math.round(w * 0.6) || c.height !== Math.round(h * 0.6)) { c.width = Math.round(w * 0.6); c.height = Math.round(h * 0.6); }
      const g = c.getContext('2d');
      g.clearRect(0, 0, c.width, c.height);
      if (!fresh) continue;
      c.__drawn = true;
      if (!c.classList.contains('on')) requestAnimationFrame(() => c.classList.add('on'));
      // The middle of the field, at the preview's proportions.
      const fw = field.width, fh = field.height;
      let sw = fw * 0.85, sh = (sw * h) / w;
      if (sh > fh) { sh = fh; sw = (sh * w) / h; }
      g.drawImage(field, (fw - sw) / 2, (fh - sh) / 2, sw, sh, 0, 0, c.width, c.height);
      // The smoke's vignette lies at the window's edges: give the little stage its own.
      if (kind === 'magic' && sprites.vig) {
        g.globalAlpha = clamp((dark ? 0.55 : 0.5) * K.str * K.back, 0, 1);
        g.drawImage(sprites.vig, 0, 0, c.width, c.height);
        g.globalAlpha = 1;
      }
    }
    prevBlank = !fresh;
  }

  // ---- the sound of snow (Round 44) ----
  // Off unless chosen (Settings → Effects → Sound). A quiet hush: five seconds of pink noise
  // made once (each ear its own) and looped by the audio thread, through a low "wind" band
  // that swells and opens with the gusts and a faint high band, the flakes. Its own
  // AudioContext, which runs only while the snow does with the sound on: it fades out and is
  // suspended (the audio device may sleep) when the window is hidden, the effects rest (three
  // minutes untouched), in Battery saver or with reduced motion, or the sound is turned off,
  // and is closed after three minutes unused. A browser lets sound start only after a press:
  // the next press anywhere starts it then.
  // Round 45 — the storm's sound, the same way: rain (the pink noise above 250 Hz, a band of it
  // for its patter) and, after each strike, thunder: brown noise through a low-pass, silent
  // until then, rising a moment after the flash (later and softer for a far one), cracking
  // brighter at first when near, then rolling in a few swells and dying away over seconds.
  const snd = { c: null, k: '', g: null, lp: null, wg: null, hg: null, tg: null, tl: null, t: 0, off: 0, end: 0 };
  let gest = false;
  const sndKinds = { snow: 1, storm: 1 };
  const sndWant = () => !!sndKinds[kind] && !!cfg.sound && !blocked() && !resting() && napGoal === 1;
  // Five seconds of noise, each ear its own, its last half second faded into its first (no
  // seam): pink (Paul Kellet's filter) or brown.
  function noiseBuf(c, brown) {
    const sr = c.sampleRate, n = Math.round(sr * 5), x = Math.round(sr * 0.5), buf = c.createBuffer(2, n, sr);
    for (let ch = 0; ch < 2; ch++) {
      const d = new Float32Array(n + x);
      let b0 = 0, b1 = 0, b2 = 0, b3 = 0, b4 = 0, b5 = 0, b6 = 0;
      for (let i = 0; i < n + x; i++) {
        const w = Math.random() * 2 - 1;
        if (brown) { b0 = (b0 + 0.02 * w) / 1.02; d[i] = b0 * 3.5; continue; }
        b0 = 0.99886 * b0 + w * 0.0555179; b1 = 0.99332 * b1 + w * 0.0750759; b2 = 0.969 * b2 + w * 0.153852;
        b3 = 0.8665 * b3 + w * 0.3104856; b4 = 0.55 * b4 + w * 0.5329522; b5 = -0.7616 * b5 - w * 0.016898;
        d[i] = (b0 + b1 + b2 + b3 + b4 + b5 + b6 + w * 0.5362) * 0.11;
        b6 = w * 0.115926;
      }
      const o = buf.getChannelData(ch);
      o.set(d.subarray(0, n));
      for (let i = 0; i < x; i++) { const a = ((i + 0.5) / x) * (Math.PI / 2); o[i] = d[i] * Math.sin(a) + d[n + i] * Math.cos(a); }
    }
    return buf;
  }
  function sndMake() {
    const AC = window.AudioContext || window.webkitAudioContext;
    if (!AC) return false;
    let c;
    try { c = new AC({ latencyHint: 'playback' }); } catch (e) { return false; }
    const src = c.createBufferSource();
    src.buffer = noiseBuf(c, false); src.loop = true;
    const g = c.createGain(); g.gain.value = 0;
    const f = (type, hz, q) => { const b = c.createBiquadFilter(); b.type = type; b.frequency.value = hz; if (q != null) b.Q.value = q; return b; };
    const gain = (v) => { const x = c.createGain(); x.gain.value = v; return x; };
    let lp, wg, hg, tg = null, tl = null;
    if (kind === 'storm') {
      const hp = f('highpass', 250);
      lp = f('lowpass', 5200, 0.4);
      wg = gain(0.5);
      const bp = f('bandpass', 2600, 0.8);
      hg = gain(0.12);
      src.connect(hp); hp.connect(lp); lp.connect(wg); wg.connect(g);
      src.connect(bp); bp.connect(hg); hg.connect(g);
      const br = c.createBufferSource();
      br.buffer = noiseBuf(c, true); br.loop = true;
      tl = f('lowpass', 160, 0.7);
      tg = gain(0);
      br.connect(tl); tl.connect(tg); tg.connect(g);
      br.start();
    } else {
      const hp = f('highpass', 110);
      lp = f('lowpass', 600, 0.3);
      wg = gain(0.6);
      const hi = f('bandpass', 5200, 0.7);
      hg = gain(0.08);
      src.connect(hp); hp.connect(lp); lp.connect(wg); wg.connect(g);
      src.connect(hi); hi.connect(hg); hg.connect(g);
    }
    g.connect(c.destination);
    src.start();
    Object.assign(snd, { c, k: kind, g, lp, wg, hg, tg, tl });
    return true;
  }
  function sndClose() {
    if (!snd.c) return;
    if (snd.off) { clearTimeout(snd.off); snd.off = 0; }
    if (snd.end) { clearTimeout(snd.end); snd.end = 0; }
    snd.c.close().catch(() => {});
    Object.assign(snd, { c: null, k: '', g: null, lp: null, wg: null, hg: null, tg: null, tl: null });
  }
  function sndTick(now, force) {
    const want = sndWant();
    // (Another effect's sound: made anew for this one.)
    if (snd.c && want && snd.k !== kind) sndClose();
    if (!snd.c) {
      if (!want || !gest || !sndMake()) return;
      force = true;
    }
    if (!force && now - snd.t < 200) return;
    snd.t = now;
    const c = snd.c, at = c.currentTime;
    if (want) {
      if (snd.off) { clearTimeout(snd.off); snd.off = 0; }
      if (snd.end) { clearTimeout(snd.end); snd.end = 0; }
      if (c.state === 'suspended') c.resume().catch(() => {});
      if (snd.k === 'storm') {
        // (No rain in front: a softer, farther rain.)
        const r = Math.min(2, K.rain);
        snd.g.gain.setTargetAtTime(0.42 * K.vol, at, 0.8);
        snd.wg.gain.setTargetAtTime(0.18 + 0.3 * r, at, 0.6);
        snd.lp.frequency.setTargetAtTime(2600 + 1600 * Math.min(1.5, r), at, 0.6);
        snd.hg.gain.setTargetAtTime(0.05 + 0.06 * r, at, 0.8);
      } else {
        const gu = gustAt(rt), w = Math.min(2, K.wind);
        snd.g.gain.setTargetAtTime(0.45 * K.vol, at, 0.8);
        snd.wg.gain.setTargetAtTime((0.3 + 0.7 * gu) * (0.45 + 0.3 * w), at, 0.5);
        snd.lp.frequency.setTargetAtTime(340 + 700 * gu * (0.55 + 0.25 * w), at, 0.6);
        snd.hg.gain.setTargetAtTime(0.09 * (0.4 + 0.6 * Math.min(1.5, K.dens0)), at, 0.8);
      }
    } else if (c.state === 'running' && !snd.off) {
      snd.g.gain.setTargetAtTime(0, at, 0.25);
      snd.off = setTimeout(() => {
        snd.off = 0;
        if (sndWant() || !snd.c) return;
        snd.c.suspend().catch(() => {});
        snd.end = setTimeout(() => {
          snd.end = 0;
          if (sndWant() || !snd.c) return;
          sndClose();
        }, 180000);
      }, 1500);
    }
  }
  // Thunder after a strike: pw 1 for one in the clouds, less for a far flicker.
  function thunder(pw) {
    if (!snd.c || snd.k !== 'storm' || snd.c.state !== 'running' || !sndWant()) return;
    const c = snd.c, now = c.currentTime, near = clamp(pw * K.fp * rnd(0.55, 1), 0.1, 1.2);
    const at = now + rnd(0.5, 1.2) + (1.2 - near) * rnd(1.2, 3.5);
    const peak = (0.3 + 0.6 * near) * 0.9;
    const tg = snd.tg.gain, tl = snd.tl.frequency;
    tg.cancelScheduledValues(at); tl.cancelScheduledValues(at);
    tl.setTargetAtTime(200 + 600 * Math.min(1, near), at, 0.02);
    tl.setTargetAtTime(105 + 55 * Math.min(1, near), at + 0.18, 0.7);
    tg.setTargetAtTime(peak, at, 0.03 + (1.2 - near) * 0.18);
    let x = at + 0.25;
    for (let i = 0, m = 3 + ((Math.random() * 3) | 0); i < m; i++) {
      x += rnd(0.25, 0.7);
      tg.setTargetAtTime(peak * rnd(0.35, 0.9) * Math.pow(0.8, i), x, rnd(0.08, 0.25));
    }
    tg.setTargetAtTime(0, x + 0.3, rnd(0.8, 1.6));
  }
  const sndGesture = () => {
    gest = true;
    if (!sndWant()) return;
    if (snd.c && snd.c.state === 'suspended') snd.c.resume().catch(() => {});
    sndTick(performance.now(), true);
  };
  document.addEventListener('pointerdown', sndGesture, { capture: true, passive: true });
  document.addEventListener('keydown', sndGesture, { capture: true, passive: true });

  // ---- the loop ----
  const blocked = () => kind === 'off' || root.classList.contains('low-power') || !!(reduce && reduce.matches);
  // (Round 45: and while the first run's dark stage covers the whole window, html.ob-cover.)
  const resting = () => document.hidden || root.classList.contains('idle') || root.classList.contains('ob-cover');
  // (Round 44: snow's flakes in front and its garland count too.)
  // (Round 45: and the storm's rain in front.)
  // (Round 45: the stars in front and the shooting stars; noir's grain, vignette, film and rain.)
  const ambient = () => cfg.edges || cfg.back || (kind === 'snow' && (K.dens0 > 0 || cfg.garland)) || (kind === 'storm' && K.rain > 0)
    || (kind === 'stars' && (cfg.front !== false || cfg.meteors !== false)) || (kind === 'noir' && (K.grain > 0 || K.vig > 0 || !!cfg.film || !!cfg.wet));
  // Round 19 — the sidebar slides in or out (style.css, "sb-main-*"): the panels move on the
  // compositor at the display's own rate, which this canvas (about 30 frames a second) would
  // trail behind, a step at a time. What lives along the edges fades out for the move
  // (holdK → 0, nothing drawn and nothing to compute) and back in once the panels rest, where
  // they now are (`follow`). Until about the end of the slide (or its `animationend`).
  let holdUntil = 0, holdK = 1;
  const SLIDE = /^sb-main-/;
  document.addEventListener('animationstart', (e) => { if (SLIDE.test(e.animationName)) holdUntil = performance.now() + 700; }, true);
  // (A quick second toggle cancels the slide for a new one: that one still holds.)
  const settled = (e) => {
    if (!SLIDE.test(e.animationName)) return;
    const t = e.target;
    if (!(t && t.getAnimations && t.getAnimations().some((a) => SLIDE.test(a.animationName || '')))) holdUntil = 0;
  };
  document.addEventListener('animationend', settled, true);
  document.addEventListener('animationcancel', settled, true);
  // Round 24 — the effects' own layer while the sidebar slides (see the loop), and the shape a
  // panel over others cuts out of what is underneath it (the vignette too): its own; while it
  // slides, where it stood as the slide started, and (fading with the rest) all it covers.
  let lay = null, lctx = null;
  function layer() {
    if (!lay) { lay = document.createElement('canvas'); lctx = lay.getContext('2d'); }
    if (lay.width !== top.width || lay.height !== top.height) { lay.width = top.width; lay.height = top.height; }
    lctx.setTransform(1, 0, 0, 1, 0, 0);
    lctx.globalAlpha = 1;
    lctx.globalCompositeOperation = 'source-over';
    lctx.clearRect(0, 0, lay.width, lay.height);
    lctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    return lctx;
  }
  const rrOn = (g, x, y, w, h, r) => {
    r = Math.max(0, Math.min(r, w / 2, h / 2));
    g.beginPath();
    g.moveTo(x + r, y);
    g.arcTo(x + w, y, x + w, y + h, r);
    g.arcTo(x + w, y + h, x, y + h, r);
    g.arcTo(x, y + h, x, y, r);
    g.arcTo(x, y, x + w, y, r);
    g.closePath();
  };
  function cutOut(g, p, fx, live, a = 1) {
    g.globalCompositeOperation = 'destination-out';
    g.fillStyle = '#000';
    g.globalAlpha = a;
    if (!fx) { rrOn(g, p.x, p.y, p.w, p.h, p.rr); g.fill(); }
    else {
      const r0 = live ? fx.s : [p.x, p.y, p.w, p.h];
      rrOn(g, r0[0], r0[1], r0[2], r0[3], p.r); g.fill();
      if (holdK < 1) {
        const x0 = Math.min(fx.s[0], fx.e[0]), y0 = Math.min(fx.s[1], fx.e[1]);
        const x1 = Math.max(fx.s[0] + fx.s[2], fx.e[0] + fx.e[2]), y1 = Math.max(fx.s[1] + fx.s[3], fx.e[1] + fx.e[3]);
        g.globalAlpha = (1 - holdK) * a;
        rrOn(g, x0, y0, x1 - x0, y1 - y0, p.r); g.fill();
      }
    }
    g.globalAlpha = 1;
    g.globalCompositeOperation = 'source-over';
  }
  // Round 37 — energy: three minutes without input (html.untouched, ui::Root; the drift rests
  // then too) and the effects come to rest, on a phone as on a computer (they drew some 30
  // frames a second for as long as the window stayed in front: a fifth of a core in WebKit).
  // Everything slows down together, a slow-motion stop of about 1.6 s, and once it stands
  // still nothing more is drawn: the last frame stays as it is. Any input brings it back from
  // where it stood, easing up to speed in about 0.9 s. A burst (a press) keeps its own pace;
  // no lightning starts while the storm settles, nor right as it wakes.
  let napK = 1, napGoal = 1, napK0 = 1, napT0 = 0;
  const NAP_OUT = 1600, NAP_IN = 900;
  const drowsy = () => root.classList.contains('untouched');
  function napAt(now) {
    const g = drowsy() ? 0 : 1;
    if (g !== napGoal) {
      napGoal = g; napK0 = napK; napT0 = now;
      if (g && kind === 'storm' && nextFlash < rt + 2) nextFlash = rt + rnd(2, 5);
    }
    if (napK === napGoal) return napK;
    const span = (napGoal ? NAP_IN : NAP_OUT) * Math.abs(napGoal - napK0);
    const x = span > 0 ? clamp((now - napT0) / span, 0, 1) : 1;
    napK = x >= 1 ? napGoal : napK0 + (napGoal - napK0) * x * x * (3 - 2 * x);
    return napK;
  }
  function kick() {
    if (raf || blocked() || resting()) return;
    last = performance.now();
    // (A rest broken off part-way, the window hidden or in the background: it goes on easing
    // from where it was, not from where its clock says.)
    napK0 = napK; napT0 = last;
    raf = requestAnimationFrame(frame);
  }
  function frame(now) {
    raf = 0;
    if (blocked() || resting()) return;
    let busy = false;
    for (const b of bursts) if (b.t < 0.8) { busy = true; break; }
    if (!ambient() && !bursts.length) { ctx.setTransform(1, 0, 0, 1, 0, 0); ctx.clearRect(0, 0, top.width, top.height); drawPreviews(false); return; }
    raf = requestAnimationFrame(frame);
    if (!force && now - last < (busy ? QL.burst : QL.frame)) return;
    force = false;
    const rdt = Math.min(0.1, (now - last) / 1000);
    last = now;
    const nap = napAt(now), dt = rdt * nap;
    rt += dt;
    T += dt * K.spd;
    flashTick();
    noirTick();
    if (overlaysMoved(now) || now > refreshAt || now < fastUntil) { refreshAt = now + 300; refreshPanels(); }
    // Round 39 — the open sheet's share, eased (see `ms`).
    if (modalZ >= 0) { mz = modalZ; mSet = modalSet; }
    ms = modalZ >= 0 ? Math.min(1, ms + Math.min(rdt, 0.05) / MS) : Math.max(0, ms - Math.min(rdt, 0.05) / MS);
    if (ms === 0 && modalZ < 0) mz = -1;
    while (ripples.length && (rt - ripples[0].t0) * K.spd > 2.6) ripples.shift();

    // The field: every frame; the slow smoke at about 15 a second (it hardly moves in between).
    // Balanced and Saver keep their own pace (Balanced still runs water's rings smoothly).
    // Round 39 — under Settings (its strong blur and scrim) at most about 15 a second too, while
    // no preview of it shows (Effects).
    let fresh = false;
    // (Round 26: during a theme switch's glide, the field every frame, blended as far as it has come.)
    if (xf) xf.k = kOf(xf);
    if (cfg.back) {
      // (Round 45: the starry sky turns very slowly and shows blurred through the glass: about
      // 10 a second is plenty, and every redraw has the glass blurred again; noir's light and
      // smoke move slowly too, about 15 a second, a film's pace for its flicker.)
      let gap = xf && xf.fu ? 0 : kind === 'magic' ? Math.max(60, QL.field) : kind === 'stars' ? Math.max(100, QL.field) : kind === 'noir' ? Math.max(66, QL.field) : kind === 'water' && Q === 'balanced' && ripples.length ? 0 : QL.field;
      if (gap < 64 && mSet && ms === 1 && !(xf && xf.fu) && !document.querySelector('canvas.fx-prev-bg')) gap = 64;
      if (now - fieldAt > gap || !fieldOk) { fieldOk = drawField(); fieldAt = now; fresh = fieldOk; }
      if (fieldOk && !field.classList.contains('on')) field.classList.add('on');
    } else if (field.classList.contains('on')) field.classList.remove('on');
    paint(dt, now, rdt);
    if (sndKinds[kind] || snd.c) sndTick(now, false);
    // Round 26 — during a theme switch's crossfade, the same again in the old colours, onto the
    // ghost (dt 0: nothing moves on twice; see `glide`).
    if (xf && xf.live) {
      const o = xf.old, c0 = ctx, C0 = C, s0 = sprites, d0 = dark;
      ctx = xf.gt.getContext('2d'); C = o.C; sprites = o.sprites; dark = o.dark; direct = true;
      try { paint(0, now); } finally { ctx = c0; C = C0; sprites = s0; dark = d0; direct = false; }
    }
    if (cfg.back) { if (fresh) { drawPreviews(true); keepField(now); } } else drawPreviews(false);
    // Round 15 — perf: the glow's slow drift steps with this frame (backdrop.js), so the
    // glass re-blurs once for both.
    if (window.__monoDrift) window.__monoDrift.frame(now);
    // Round 37 — come to rest (see `napAt`): this frame is the one before again; it stays.
    if (nap === 0 && napGoal === 0 && !bursts.length && !xf && raf) { cancelAnimationFrame(raf); raf = 0; }
  }
  // What a frame draws on the top canvas (`ctx`), its things moved on by dt (rdt: real time,
  // for what follows the panels and for bursts, which keep their pace while the rest naps).
  function paint(dt, now, rdt = dt) {
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, W, H);
    // The smoke's deep vignette, over everything at the window's edges.
    if (kind === 'magic' && cfg.back && sprites.vig) {
      ctx.globalAlpha = clamp((dark ? 0.55 : 0.26) * K.str * K.back, 0, 1);
      ctx.drawImage(sprites.vig, 0, 0, W, H);
      ctx.globalAlpha = 1;
    }
    // Round 19 — the edges rest while the sidebar slides (see `holdUntil`): out quickly, back
    // gently once the panels stand still.
    // Round 24 — only near the edges that move. All of it resting looked like the effect starting
    // over (and its ink came back laid out anew), and the smoke's vignette, cut out of the
    // toolbar's glass at rest (a panel over others), lay over it meanwhile: the glass went darker
    // for the slide. Now a panel that slides (ui/mod.rs, sbGhost: el.__sbFx, where it stands as
    // the slide starts and ends) keeps its effects where its look ends, the right end and the top
    // and bottom edges standing still, from the slide's first frame: they go on as they were.
    // What lies left of where its left edge moves (the sidebar too) rests as before (`xb`: they
    // are drawn on their own layer, faded out there). A panel over others still hides what is
    // underneath it: where it stood as the slide started and, with the rest, all it covers.
    // Round 25 — the editor opening or closing (ui/mod.rs, inspGlide: el.__sbFx with `ig`): the
    // panels' right ends move (and the toolbar's bottom and the sheet's top when the toolbar
    // changes rows), their looks drawn by copies meanwhile. Their effects were drawn along their
    // boxes, which take the new place at once: an outline and sparks stood where the glass was
    // not yet (or no longer). Now as for the sidebar: where they end from the first frame, and
    // what lies near the edges that move (right of where the right ends go, the editor sliding
    // in or out with them; along a top or bottom that moves) rests meanwhile.
    let ig = false;
    for (const p of panels) if (p.el.__sbFx && p.el.__sbFx.ig) { ig = true; break; }
    const held = now < holdUntil || ig;
    // (Round 39: a step of at most 40 / 50 ms each frame: the editor's first frames are long, up to
    // 150 ms, and the edges went in one frame, which read as the effect blinking as an event opened.)
    // (Round 39, final pass: out at that pace for the editor only. The sidebar's slide rests what
    // lies left of where the edges move at once, as before: at a third a frame, the sidebar's ink
    // stood where it ends, over the calendar, for the slide's first two long frames, a flash.)
    holdK = held ? Math.max(0, holdK - (ig ? Math.min(rdt, 0.04) : rdt) / 0.12) : Math.min(1, holdK + Math.min(rdt, 0.05) / 0.45);
    const sliding = held || holdK < 1;
    let xb = -Infinity, xr = Infinity;
    const yb = [];
    // (Round 44: the garland lives on a panel too.)
    const edgesOn = cfg.edges || (kind === 'snow' && cfg.garland), tops = [];
    if (edgesOn && sliding) for (const p of panels) {
      const f = p.el.__sbFx || (pstate.get(p.el) || {}).fx;
      if (!f) continue;
      if (!f.ig) { xb = Math.max(xb, f.s[0], f.e[0]); continue; }
      const r0 = f.s[0] + f.s[2], r1 = f.e[0] + f.e[2], b0 = f.s[1] + f.s[3], b1 = f.e[1] + f.e[3];
      if (Math.abs(r0 - r1) > 1) xr = Math.min(xr, r0, r1);
      if (Math.abs(f.s[0] - f.e[0]) > 1) xb = Math.max(xb, f.s[0], f.e[0]);
      if (Math.abs(f.s[1] - f.e[1]) > 1) yb.push([Math.min(f.s[1], f.e[1]), Math.max(f.s[1], f.e[1])]);
      if (Math.abs(b0 - b1) > 1) yb.push([Math.min(b0, b1), Math.max(b0, b1)]);
    }
    const banded = xb > -Infinity || xr < Infinity || yb.length > 0;
    if (!banded && lay && lay.width) { lay.width = 0; lay.height = 0; }
    if (edgesOn && (holdK > 0 || banded)) {
      const base = ctx;
      if (banded) ctx = layer();
      let zTop = -Infinity;
      // (Round 39: the open sheet's share, eased; see `ms`.)
      const me = ms * ms * (3 - 2 * ms), under = 1 - (mSet ? 1 : 0.65) * me;
      if (kind === 'snow' && cfg.edges) { const A = K.str * (mz >= 0 ? under : 1); if (A > 0.003) floorSnow(dt, A, tops); }
      for (const p of panels) {
        if (!p.el.isConnected) continue;
        const live = p.el.__sbFx;
        const rc = live ? { left: live.e[0], top: live.e[1], width: live.e[2], height: live.e[3], right: live.e[0] + live.e[2], bottom: live.e[1] + live.e[3] } : p.el.getBoundingClientRect();
        if (rc.width < 24 || rc.height < 24 || rc.right < 0 || rc.bottom < 0 || rc.left > W || rc.top > H) continue;
        shape(p, rc);
        const s = stateOf(p);
        if (live) s.fx = live; else if (!sliding) s.fx = null;
        const fx = sliding ? s.fx : null;
        // A panel over others hides their effects underneath it (Round 39: as far as it shows).
        if (p.z > zTop && zTop > -Infinity) {
          p.cut = Math.min(1, p.op);
          if (banded) cutOut(base, p, fx, live, p.cut);
          cutOut(ctx, p, fx, live, p.cut);
        }
        zTop = Math.max(zTop, p.z);
        follow(p, s, !!fx);
        s.gw = s.gw > 0 ? s.gw + (p.w - s.gw) * Math.min(1, dt * 2.5) : p.w;
        p.gw = s.gw;
        // Under an open sheet (behind its dim layer) everything is quieter (Round 39: eased; none
        // under Settings).
        let A = K.str * Math.min(1, p.op) * (mz >= 0 && p.z < mz ? under : 1);
        // (Round 39: a panel that comes while the effect runs — the little stage in Settings →
        // Effects, a menu — has its effects ease in over 0.4 s, not all at once.)
        if (s.born === undefined) s.born = now;
        const age = (now - s.born) / 400;
        if (age < 1) A *= age > 0 ? age * age * (3 - 2 * age) : 0;
        if (!banded || (sliding && !fx && p.el.closest('.main, .sidebar'))) A *= holdK;
        if (!(A > 0)) continue;
        let clipped = false;
        if (p.box && p.box.isConnected) {
          const b = p.box.getBoundingClientRect();
          // Scrolled out of its pane: nothing of it shows outside the pane (over its title).
          const v = p.sc && p.sc.isConnected ? p.sc.getBoundingClientRect() : null;
          if (v && (b.bottom <= v.top || b.top >= v.bottom)) { ctx.globalCompositeOperation = 'source-over'; continue; }
          ctx.save();
          if (v) { ctx.beginPath(); ctx.rect(v.left, v.top, v.width, v.height); ctx.clip(); }
          rrect(b.left, b.top, b.width, b.height, Math.min(p.br, b.width / 2, b.height / 2));
          ctx.clip();
          clipped = true;
        }
        ctx.globalCompositeOperation = C.comp;
        if (kind === 'water') water(p, s, dt, A);
        else if (kind === 'magic') magic(p, s, dt, A);
        else if (kind === 'snow') snow(p, s, dt, A, tops);
        else if (kind === 'stars') starsEdge(p, s, dt, A);
        else if (kind === 'noir') noirEdge(p, s, dt, A);
        else storm(p, s, dt, A);
        if (clipped) ctx.restore();
        ctx.globalCompositeOperation = 'source-over';
        ctx.globalAlpha = 1;
      }
      // Round 39 — a panel that went (Settings closing, a card): its cut fades out (see `gone`).
      for (let i = gone.length - 1; i >= 0; i--) {
        const g = gone[i], k = 1 - (now - g.t) / GONE;
        if (!(k > 0) || g.t > now + 50) { gone.splice(i, 1); continue; }
        const q = { x: g.x, y: g.y, w: g.w, h: g.h, rr: g.rr };
        const a = g.a * k * k * (3 - 2 * k);
        if (banded) cutOut(base, q, null, null, a);
        cutOut(ctx, q, null, null, a);
      }
      if (banded) {
        // Left of where the moving edges go (and a little past), the effects rest.
        if (holdK < 1) {
          const k = 'rgba(0,0,0,' + (1 - holdK).toFixed(3) + ')', z = 'rgba(0,0,0,0)', f = 56;
          ctx.globalCompositeOperation = 'destination-out';
          if (xb > -Infinity) {
            const x1 = xb + 70, g = ctx.createLinearGradient(x1 - f, 0, x1, 0);
            g.addColorStop(0, k); g.addColorStop(1, z);
            ctx.fillStyle = g;
            ctx.fillRect(-20, -20, x1 + 20, H + 40);
          }
          // (Round 25: right of where the right ends go; along a top or bottom that moves.)
          if (xr < Infinity) {
            const x0 = xr - 70, g = ctx.createLinearGradient(x0, 0, x0 + f, 0);
            g.addColorStop(0, z); g.addColorStop(1, k);
            ctx.fillStyle = g;
            ctx.fillRect(x0, -20, W - x0 + 20, H + 40);
          }
          for (const [y0, y1] of yb) {
            const a = y0 - 40 - f / 2, b = y1 + 40 + f / 2, g = ctx.createLinearGradient(0, a, 0, b), e = Math.min(0.5, f / 2 / (b - a));
            g.addColorStop(0, z); g.addColorStop(e, k); g.addColorStop(1 - e, k); g.addColorStop(1, z);
            ctx.fillStyle = g;
            ctx.fillRect(-20, a, W + 40, b - a);
          }
          ctx.globalCompositeOperation = 'source-over';
        }
        ctx = base;
        ctx.setTransform(1, 0, 0, 1, 0, 0);
        ctx.drawImage(lay, 0, 0);
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      }
    }
    if (kind === 'snow') snowfall(dt, now, tops);
    else if (kind === 'storm' && K.rain > 0) rainfall(dt);
    else if (kind === 'stars') starsFront(dt);
    else if (kind === 'noir') noirFront(dt, now);
    drawBursts(rdt);
  }

  // Round 39 — the canvases drawn again right now, nothing moved on (after a resize cleared them).
  function redrawNow() {
    if (blocked() || !top.isConnected) return;
    const now = performance.now();
    try {
      if (cfg.back && field.classList.contains('on')) { fieldOk = drawField(); fieldAt = now; }
      if (ambient() || bursts.length) paint(0, now, 0);
    } catch (e) {}
  }

  function update() {
    applyQuality();
    sndTick(performance.now(), true);
    if (blocked()) {
      if (raf) { cancelAnimationFrame(raf); raf = 0; }
      endXf();
      top.classList.remove('on');
      field.classList.remove('on');
      if (heldCv) heldCv.remove();
      bursts.length = 0;
      ripples.length = 0;
      flakes.length = 0;
      rain.length = 0;
      strike = null; farF = null; FL.L = FL.L2 = FL.glass = 0;
      noir.car = null; for (const k in winState) delete winState[k];
      pcache = new WeakMap();
      return;
    }
    mount();
    if (!W) resize();
    top.classList.add('on');
    if (resting()) { if (raf) { cancelAnimationFrame(raf); raf = 0; } stillField(); return; }
    kick();
  }

  // Light or dark: read from the page's resolved background colour (palettes differ). Round 26 —
  // the colour it has after a switch, at once: the page's own glides there meanwhile (or is held
  // while the sidebar slides), so a hidden element's, of the same --bg (as html, body; style.css).
  let probe = null;
  function readTheme() {
    let d = dark;
    try {
      if (!probe) { probe = document.createElement('i'); probe.setAttribute('aria-hidden', 'true'); probe.style.cssText = 'display:none;background-color:var(--bg)'; }
      if (!probe.isConnected) document.body.appendChild(probe);
      const m = /rgba?\(([\d.]+)[, ]+([\d.]+)[, ]+([\d.]+)/.exec(getComputedStyle(probe).backgroundColor);
      if (m) d = (0.2126 * m[1] + 0.7152 * m[2] + 0.0722 * m[3]) / 255 < 0.5;
    } catch (e) {}
    if (d === dark) return;
    // A switch that glides (THEME_JS, launch.rs: window.__monoThemeFade): the effects with it.
    const f = window.__monoThemeFade;
    if (f && f.at && f !== seenFade) { seenFade = f; glide(f, d); return; }
    endXf(); dark = d; buildPalette(); fieldAt = 0;
  }
  // Round 26 — light or dark changing glides with the rest of the switch. Before, the effects
  // took their new colours in one frame: at the switch's start with the circle (the page's
  // background is new at once under it), at its end without (the system turning light or dark
  // under Auto). Now each canvas has a copy over it (a ghost: .fx-ghost) that goes on drawing
  // the effects in the old colours, the same things at the same places (each frame is drawn
  // twice meanwhile, the second time with dt 0), while the canvas under it draws the new: the
  // ghost fades out as the canvas fades in, on the switch's curve and clock (THEME_JS starts
  // them with its own colour glide: `at`). The field blends the two itself, on the same
  // curve (its shader's dark and light, uDark between 0 and 1), unless the circle sweeps the
  // new background in: it lies under the veil then, which copies the old. A second switch
  // meanwhile (a double click) undoes the first: the canvas and its ghost trade colours (`swap`,
  // in `glide`). While the effects rest (html.idle, a hidden window) the new is drawn once, and
  // the ghosts are still copies (the field's too); a second switch then flattens what shows onto
  // the ghost, which fades out.
  let xf = null, seenFade = null, force = false, direct = false, gTop = null, gFld = null;
  const ghost = (live, c) => {
    if (!c) { c = document.createElement('canvas'); c.setAttribute('aria-hidden', 'true'); }
    c.className = live.className + ' fx-ghost';
    if (c.width !== live.width || c.height !== live.height) { c.width = live.width; c.height = live.height; }
    if (c.previousSibling !== live) live.after(c);
    return c;
  };
  // Onto the ghost g (shown at opacity a, over `live` at b), what shows now; `fresh`: g is new.
  const flatten = (g, live, a, b, fresh) => {
    const x = g.getContext('2d');
    x.setTransform(1, 0, 0, 1, 0, 0);
    x.globalAlpha = 1;
    if (fresh) x.clearRect(0, 0, g.width, g.height);
    else { x.globalCompositeOperation = 'destination-in'; x.fillStyle = 'rgba(0,0,0,' + a + ')'; x.fillRect(0, 0, g.width, g.height); }
    x.globalCompositeOperation = 'destination-over';
    if (!fresh) x.globalAlpha = b;
    x.drawImage(live, 0, 0);
    x.globalAlpha = 1;
    x.globalCompositeOperation = 'source-over';
  };
  const opOf = (el) => { const v = parseFloat(getComputedStyle(el).opacity); return isNaN(v) ? 1 : v; };
  // How far a crossfade has come: the canvas's opacity on its way from where it started (k0) to 1.
  const kOf = (x) => x.k0 > 0.998 ? 1 : clamp((opOf(top) - x.k0) / (1 - x.k0), 0, 1);
  function glide(f, d) {
    const now = performance.now();
    if (kind === 'off' || blocked() || !W || !top.isConnected || !top.classList.contains('on')) { endXf(); dark = d; buildPalette(); fieldAt = 0; return; }
    // (Round 37: at rest after a while untouched, as while the window rests: no frames come.)
    const was = xf, run = !resting() && !(napK === 0 && napGoal === 0), fieldOn = cfg.back && gl && field.isConnected && field.classList.contains('on');
    const a = was ? opOf(gTop) : 1, b = was ? opOf(top) : 1;
    // Round 26 — a switch undone while its glide runs (a double click): the canvas and its ghost
    // trade colours, both still drawn live, each from the other's opacity, so what shows stays
    // as it is and glides back from there (a still copy stood frozen over the moving effects).
    // Undone before the glide began, nothing new shows yet: the ghost, unseen, rests (`rest`).
    // The glide isn't ended there and then: an opacity animation cancelled on its own starts
    // the canvas's CSS opacity transition from where it held it (0), in WebKit.
    const swap = !!(was && run && (was.live || was.rest)), rest = swap && b < 0.002;
    const x = { old: { C, sprites, dark }, live: (!was || swap) && run && !rest, rest, anims: [], gt: null, gf: null, fu: null, k: 0, k0: swap ? a : 0 };
    x.gt = gTop = ghost(top, gTop);
    if (!swap) flatten(gTop, top, a, b, !was);
    if (fieldOn && !f.reveal) {
      const had = !!(was && was.gf);
      // The field blends dark and light itself (uDark), from where it is; while the effects rest
      // (or it has a ghost already), a still ghost.
      if (run && !had) x.fu = [was && was.fu ? was.fu[0] + (was.fu[1] - was.fu[0]) * kOf(was) : dark ? 1 : 0, d ? 1 : 0];
      else {
        const ga = had ? opOf(gFld) : 1, gb = had ? opOf(field) : 1;
        x.gf = gFld = ghost(field, gFld);
        flatten(gFld, field, ga, gb, !had);
      }
    }
    if (!x.gf && gFld && gFld.isConnected) { gFld.remove(); gFld.width = gFld.height = 0; }
    if (was) for (const q of was.anims) q.cancel();
    xf = x;
    dark = d; buildPalette(); fieldAt = 0;
    const o = x.o = f.opt || { duration: 650, easing: 'ease' };
    const fade = (el, out, from) => { const q = el.animate([{ opacity: from }, { opacity: out ? 0 : 1 }], out ? { ...o, fill: 'forwards' } : o); q.pause(); x.anims.push(q); return q; };
    const end = fade(gTop, true, swap ? b : 1);
    fade(top, false, swap ? a : 0);
    if (x.gf) { fade(x.gf, true, 1); fade(field, false, 0); }
    f.at((tl) => {
      if (xf !== x) return;
      for (const q of x.anims) q.startTime = tl;
      end.finished.then(() => { if (xf === x) endXf(); }, () => {});
    });
    // The canvases in the new colours before the glide starts: on the next frame, or now while
    // the effects rest.
    if (raf && !resting()) { force = true; return; }
    if (now > refreshAt) { refreshAt = now + 300; refreshPanels(); }
    if (cfg.back && drawField()) fieldAt = now;
    paint(0, now);
  }
  function endXf() {
    const x = xf;
    if (!x) return;
    xf = null;
    for (const q of x.anims) q.cancel();
    for (const c of [x.gt, x.gf]) if (c && c.isConnected) { c.remove(); c.width = c.height = 0; }
    fieldAt = 0;
  }
  // The effects coming to rest during the glide: the field, blending itself, would stop part-way.
  // What shows is copied onto a ghost that fades out for the rest of the glide, over the new.
  function stillField() {
    const x = xf;
    if (!x || !x.fu || !gl) return;
    x.k = kOf(x);
    drawField();
    x.gf = gFld = ghost(field, gFld);
    flatten(gFld, field, 1, 1, true);
    x.fu = null;
    drawField();
    fieldAt = performance.now();
    const t = x.anims[0].currentTime || 0, q = gFld.animate([{ opacity: 1 }, { opacity: 0 }], { ...x.o, duration: Math.max(50, (x.o.duration || 650) - t), fill: 'forwards' });
    if (x.anims[0].startTime == null) q.pause();
    x.anims.push(q);
  }
  let themeTimer = 0;
  // The background glides to its new colour: read it once now and once it has arrived.
  const themeSoon = () => { clearTimeout(themeTimer); readTheme(); themeTimer = setTimeout(readTheme, 700); };

  new MutationObserver((ms) => {
    let cls = false, theme = false;
    for (const m of ms) { if (m.attributeName === 'class') cls = true; else theme = true; }
    if (cls) update();
    if (theme) themeSoon();
  }).observe(root, { attributes: true, attributeFilter: ['class', 'data-theme', 'data-palette'] });
  document.addEventListener('visibilitychange', update);
  if (reduce && reduce.addEventListener) reduce.addEventListener('change', update);
  if (window.matchMedia) {
    const mq = matchMedia('(prefers-color-scheme: dark)');
    if (mq.addEventListener) mq.addEventListener('change', () => setTimeout(themeSoon, 0));
  }

  window.__monoFx = {
    set(c) {
      const k = c.kind || 'off';
      const changed = k !== kind || c.colour !== cfg.colour;
      const sooner = c.flash_rate > cfg.flash_rate || (c.flash && !cfg.flash);
      cfg = c;
      kind = k;
      const pc = (v, d, lo, hi) => clamp((v == null ? d : v) / 100, lo, hi);
      K = {
        str: clamp((c.strength || 100) / 100, 0.1, 2), spd: clamp((c.speed || 100) / 100, 0.25, 2), size: clamp((c.size || 100) / 100, 0.5, 2),
        dens0: pc(c.density, 100, 0, 2), dens: 1, click: pc(c.click_size, 70, 0.25, 2), back: pc(c.back_strength, 100, 0.1, 2),
        edge: pc(c.edge_width, 100, 0.5, 2), rain: pc(c.rain, 100, 0, 2), smoke: pc(c.smoke, 100, 0.25, 2), tend: pc(c.tendrils, 100, 0.25, 2),
        fl: pc(c.flash_rate, 100, 0.25, 2.5), wind: pc(c.wind, 100, 0, 2), fp: pc(c.flash_power, 100, 0.25, 2),
        dh: pc(c.drift, 100, 0.25, 2), dr: pc(c.drift_rate, 100, 0.25, 2.5), lump: pc(c.lumps, 100, 0, 2), frost: pc(c.frost, 100, 0, 2), vol: pc(c.volume, 100, 0.1, 2),
        tw: pc(c.twinkle, 100, 0, 2), grain: pc(c.grain, 100, 0, 2), vig: pc(c.vignette, 100, 0, 2),
      };
      applyQuality();
      // More lightning asked for: the next flash comes soon, not after the old long wait.
      if (!changed && sooner && k === 'storm') nextFlash = Math.min(nextFlash, rt + rnd(0.8, 1.6));
      tint = hex(c.colour) || [127, 200, 220];
      if (changed) {
        endXf();
        if (k === 'storm') nextFlash = rt + 1.6;
        readTheme();
        buildPalette();
        bursts.length = 0;
        ripples.length = 0;
        fallbackPuffs.length = 0;
        flakes.length = 0;
        rain.length = 0;
        strike = null; farF = null;
        noir.car = null; noir.nextCar = 0; for (const k in winState) delete winState[k];
        refreshAt = 0;
        fieldAt = 0;
        pcache = new WeakMap();
        keptAt = 0;
        if (heldCv) heldCv.remove();
      }
      if (!c.edges && raf === 0) { ctx.setTransform(1, 0, 0, 1, 0, 0); ctx.clearRect(0, 0, top.width, top.height); }
      if (!c.back) field.classList.remove('on');
      update();
    },
    // The desktop apps: on battery or not (asked from the system).
    power(b) {
      nativePower = true;
      setBattery(b);
    },
    // Settings → Effects: a burst to show the click size, in the live preview (beside the
    // slider when the preview is scrolled out of sight). A moment later: the slider's new
    // value is on its way to set().
    sample() {
      clearTimeout(sampleTimer);
      sampleTimer = setTimeout(() => {
        if (kind === 'off' || !cfg.clicks || blocked() || document.hidden) return;
        const box = document.querySelector('.fx-preview');
        const r = box ? box.getBoundingClientRect() : null;
        let vt = 0, vb = H;
        for (let n = box && box.parentElement; n && n !== document.body; n = n.parentElement) {
          const o = getComputedStyle(n).overflowY;
          if (o === 'auto' || o === 'scroll') { const v = n.getBoundingClientRect(); vt = v.top; vb = v.bottom; break; }
        }
        if (r && r.width && r.bottom > vt + 40 && r.top < vb - 40) {
          const m = box.querySelector('.fx-mini.main');
          const q = m ? m.getBoundingClientRect() : r;
          burst(q.left + q.width * 0.55, q.top + q.height * 0.5);
          return;
        }
        const a = document.activeElement;
        if (!a || a.type !== 'range') return;
        const ar = a.getBoundingClientRect(), f = (a.value - a.min) / ((a.max - a.min) || 1);
        burst(ar.left + 8 + f * Math.max(0, ar.width - 16), ar.top + ar.height / 2);
      }, 90);
    },
    // For a quick look in the browser: the level drawn at now.
    level: () => Q,
    // (Round 44 — for checks: the snow sound's state, 'none' while it has none.)
    sound: () => (snd.c ? snd.c.state + ' ' + snd.g.gain.value.toFixed(3) : 'none'),
  };
  let sampleTimer = 0;
  readTheme();
  buildPalette();
  if (window.__monoFxPower != null) { const b = window.__monoFxPower; window.__monoFxPower = null; window.__monoFx.power(b); }
  if (window.__monoFxPending) { const c = window.__monoFxPending; window.__monoFxPending = null; window.__monoFx.set(c); }
})();
