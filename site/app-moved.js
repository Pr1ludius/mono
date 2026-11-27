// Mono's web app moved from /app/ to /web/ (Round 41). Cloudflare answers /app/ itself with a
// copy of the web app's page that loads its files from /web/ (<base href="/web/">) and starts
// with this script (.github/workflows/pages.yml: _redirects and app-moved/); everything else
// under /app/ is a 301 to /web/.
//  - In a browser tab: straight on to /web/, the ?query and the #part with it (a share or
//    sync-pairing link keeps its data). The rest of this page is never parsed, so the app
//    doesn't start here first.
//  - Mono added to the Home Screen while it lived at /app/: that installed app only counts
//    /app/ as its own, so a redirect would open /web/ in a browser view with Safari's bars
//    around it. It runs right here instead, in its own window, with its own data (kept per
//    site, not per folder) and the current files from /web/.
(function () {
  var installed = (window.matchMedia && matchMedia('(display-mode: standalone)').matches) || navigator.standalone === true;
  if (installed) return;
  location.replace('/web/' + location.search + location.hash);
  document.write('<plaintext style="display:none">');
})();
