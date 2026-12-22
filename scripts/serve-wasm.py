#!/usr/bin/env python3
import email.utils
import http.server
import socketserver
import os
import sys

root = os.environ.get("SERVE_ROOT") or os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
port = int(os.environ.get("PORT", "8092"))

class Handler(http.server.SimpleHTTPRequestHandler):
    extensions_map = {
        **http.server.SimpleHTTPRequestHandler.extensions_map,
        ".wasm": "application/wasm",
        ".js": "text/javascript",
        ".mjs": "text/javascript",
        ".json": "application/json",
    }

    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=root, **kwargs)

    def send_head(self):
        since = self.headers.get("If-Modified-Since")
        if since is not None:
            path = self.translate_path(self.path)
            try:
                current = email.utils.formatdate(int(os.stat(path).st_mtime), usegmt=True)
            except OSError:
                current = None
            if since != current:
                del self.headers["If-Modified-Since"]
        return super().send_head()

    def end_headers(self):
        self.send_header("Cross-Origin-Opener-Policy", "same-origin")
        self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
        self.send_header("Cross-Origin-Resource-Policy", "same-origin")
        self.send_header("Cache-Control", "no-cache" if self.path.split("?")[0].endswith((".wasm", ".bin")) else "no-store")
        super().end_headers()

    def log_message(self, fmt, *args):
        sys.stderr.write("%s - %s\n" % (self.address_string(), fmt % args))

class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True

with Server(("127.0.0.1", port), Handler) as httpd:
    print(f"serving {root} on http://127.0.0.1:{port}/web/wasm/", flush=True)
    httpd.serve_forever()
