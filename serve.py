#!/usr/bin/env python3
"""Tiny static server for dist/ with correct MIME types and no caching.

    python3 serve.py [port] [--lan]

--lan listens on all interfaces so a phone on the same Wi-Fi can open
http://<this-mac's-ip>:<port>/ (and add Mono to its home screen).
"""
import http.server, os, sys
os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), "dist"))
class H(http.server.SimpleHTTPRequestHandler):
    extensions_map = {
        **http.server.SimpleHTTPRequestHandler.extensions_map,
        ".wasm": "application/wasm",
        ".js": "text/javascript",
        ".webmanifest": "application/manifest+json",
    }
    def send_head(self):
        # Send a pre-compressed copy (made by build.sh) when the browser accepts it.
        path = self.translate_path(self.path)
        accept = self.headers.get("Accept-Encoding", "")
        for enc, ext in (("br", ".br"), ("gzip", ".gz")):
            if enc in accept and os.path.isfile(path + ext):
                try:
                    f = open(path + ext, "rb")
                except OSError:
                    break
                fs = os.fstat(f.fileno())
                self.send_response(200)
                self.send_header("Content-Type", self.guess_type(path))
                self.send_header("Content-Encoding", enc)
                self.send_header("Vary", "Accept-Encoding")
                self.send_header("Content-Length", str(fs.st_size))
                self.end_headers()
                return f
        return super().send_head()
    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        if self.path.split("?")[0].endswith("/sw.js"):
            self.send_header("Service-Worker-Allowed", "/")
        super().end_headers()
    def log_message(self, *a): pass
args = [a for a in sys.argv[1:] if not a.startswith("--")]
port = int(args[0]) if args else 8080
host = "0.0.0.0" if "--lan" in sys.argv else "127.0.0.1"
http.server.ThreadingHTTPServer((host, port), H).serve_forever()
