#!/usr/bin/env python3
"""Serves `_site` the way GitHub Pages does: from a repository subpath.

Pages publishes a project site at `/<repo>/`, not at the domain root. Serving
the build at `/` locally would hide every absolute path that only works at a
root — so this mounts it under a prefix instead, and the preview fails the same
way production would.

    python3 site/serve.py [port] [prefix]
"""

import functools
import http.server
import os
import socketserver
import sys

ROOT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "_site")


def main():
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 8082
    prefix = "/" + (sys.argv[2] if len(sys.argv) > 2 else "ember-crypt").strip("/")

    if not os.path.isdir(ROOT):
        sys.exit("_site is missing — run `make site` first")

    class Handler(http.server.SimpleHTTPRequestHandler):
        # Browsers refuse to stream-instantiate a module that is not served as
        # application/wasm, and Python's table has no entry for it.
        extensions_map = {
            **http.server.SimpleHTTPRequestHandler.extensions_map,
            ".wasm": "application/wasm",
            ".js": "text/javascript",
        }

        def _strip_prefix(self):
            """True when the request is ours to serve, with self.path rewritten.

            Both GET and HEAD go through this: overriding only do_GET left HEAD
            answering 404, which a `curl -I` finds immediately and a browser
            never does.
            """
            if self.path == prefix:
                self.send_response(301)
                self.send_header("Location", prefix + "/")
                self.end_headers()
                return False
            if not self.path.startswith(prefix + "/"):
                self.send_error(404, f"this preview only serves {prefix}/")
                return False
            self.path = self.path[len(prefix):]
            return True

        def do_GET(self):
            if self._strip_prefix():
                super().do_GET()

        def do_HEAD(self):
            if self._strip_prefix():
                super().do_HEAD()

        def log_message(self, fmt, *args):
            sys.stderr.write("  " + fmt % args + "\n")

    socketserver.TCPServer.allow_reuse_address = True
    handler = functools.partial(Handler, directory=ROOT)
    print(f"-> http://localhost:{port}{prefix}/ (Ctrl-C to stop)")
    with socketserver.TCPServer(("", port), handler) as httpd:
        httpd.serve_forever()


if __name__ == "__main__":
    main()
