// Mono service worker: offline support for the installed (PWA) app.
// build.sh replaces __BUILD__ with a hash of the build, so every rebuild ships a
// new cache and the page moves onto the fresh files: at once while no one is using it,
// else after the "Mono was updated · Reload" toast (index.html, src/update.rs).
const VERSION = '__BUILD__';
const CACHE = 'mono-' + VERSION;
// The focus sounds' recordings, in a cache that outlives app updates. build.sh replaces
// __SOUNDS__ with a hash of the files, so a recording that changes is fetched anew.
const SOUNDS = 'monosounds-__SOUNDS__';
const CORE = [
  './',
  './index.html',
  './mono.js',
  './mono_bg.wasm',
  './style.css',
  './widget.css',
  './manifest.webmanifest',
  './icons/icon-192.png',
  './icons/icon-512.png',
  './icons/icon-maskable-512.png',
  './icons/apple-touch-icon.png',
  /*__SNIPPETS__*/
];

const OFFLINE_HTML = `<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1"><title>Mono</title>
<style>html,body{height:100%;margin:0;background:#000;color:#f5f5f7;font:15px -apple-system,BlinkMacSystemFont,system-ui,sans-serif;display:grid;place-items:center;text-align:center}
p{color:rgba(245,245,247,.5);font-size:13px}</style></head>
<body><div><h2 style="font-weight:600">Mono is offline</h2><p>Open it once while online to make it work offline.</p></div></body></html>`;

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches.open(CACHE)
      .then((cache) => Promise.allSettled(CORE.map((url) => cache.add(new Request(url, { cache: 'reload' })))))
      .then(() => self.skipWaiting())
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches.keys()
      .then((keys) => Promise.all(keys.filter((k) => (k.startsWith('mono-') && k !== CACHE) || (k.startsWith('monosounds-') && k !== SOUNDS)).map((k) => caches.delete(k))))
      .then(() => self.clients.claim())
  );
});

self.addEventListener('fetch', (event) => {
  const req = event.request;
  if (req.method !== 'GET') return;
  const url = new URL(req.url);
  if (url.origin !== self.location.origin) return;

  const isPage = req.mode === 'navigate' || url.pathname.endsWith('/index.html') || url.pathname.endsWith('/');
  if (isPage) {
    // Prefer the newest page, but never let a slow network hold up the start: after 1.5 s
    // the cached page is used (the fresh one still lands in the cache for next time).
    event.respondWith((async () => {
      const cached =
        (await caches.match('./index.html', { ignoreSearch: true })) ||
        (await caches.match(req, { ignoreSearch: true }));
      const net = fetch(req).then((res) => {
        if (res.ok) {
          const copy = res.clone();
          caches.open(CACHE).then((c) => c.put('./index.html', copy));
        }
        return res;
      });
      event.waitUntil(net.then(() => {}, () => {}));
      if (!cached) {
        return net.catch(() => new Response(OFFLINE_HTML, { headers: { 'Content-Type': 'text/html; charset=utf-8' } }));
      }
      const slow = new Promise((resolve) => setTimeout(() => resolve(cached), 1500));
      return Promise.race([net.catch(() => cached), slow]);
    })());
    return;
  }

  // The focus sounds' recordings (~2 MB each): fetched when first played, then kept in a
  // cache of their own that outlives app updates (until one of the files changes).
  if (url.pathname.includes('/sounds/') && url.pathname.endsWith('.m4a')) {
    event.respondWith((async () => {
      const box = await caches.open(SOUNDS);
      const hit = await box.match(req, { ignoreSearch: true });
      if (hit) return hit;
      // Asked of the server, not of the browser's cache (which may still hold an older file).
      const res = await fetch(req, { cache: 'no-cache' });
      if (res.ok && res.type === 'basic' && res.status === 200) box.put(req, res.clone());
      return res;
    })());
    return;
  }

  // Cache first for static assets (wasm, js, css, icons, wasm-bindgen snippets).
  event.respondWith(
    caches.match(req, { ignoreSearch: true }).then(
      (hit) =>
        hit ||
        fetch(req).then((res) => {
          if (res.ok && res.type === 'basic') {
            const copy = res.clone();
            caches.open(CACHE).then((c) => c.put(req, copy));
          }
          return res;
        })
    )
  );
});
