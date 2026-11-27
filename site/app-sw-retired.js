// Mono's web app moved from /app/ to /web/ (Round 41). The site redirects /app/… to /web/…
// (_redirects, written by .github/workflows/pages.yml), except this file: it is served as
// /app/sw.js, where the old app registered its service worker. A browser that still has that
// worker checks it for an update on its next visit (or within a day) and gets this one, which:
//   - drops what the old worker kept for /app/ (its cached app files, its copies of the focus
//     sounds), never the /web/ app's, and never the calendar (that is in localStorage);
//   - unregisters itself, so /app/ is plain network again and the redirect takes over;
//   - answers nothing itself meanwhile (no fetch handler).
// A page of the old app that is still open notices the new worker and reloads as after any
// update (quietly when idle, else "Mono was updated · Reload"); the reload lands on /web/.
self.addEventListener('install', () => self.skipWaiting());

self.addEventListener('activate', (event) => {
  event.waitUntil((async () => {
    try {
      for (const name of await caches.keys()) {
        const cache = await caches.open(name);
        const reqs = await cache.keys();
        const old = reqs.filter((r) => new URL(r.url).pathname.startsWith('/app/'));
        if (old.length && old.length === reqs.length) await caches.delete(name);
        else for (const r of old) await cache.delete(r);
      }
    } catch (e) {}
    try { await self.clients.claim(); } catch (e) {}
    await self.registration.unregister();
  })());
});
