"""HTTP API entry point (trimmed for the example project: only /health)."""

import json
import socket
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlsplit

from kestrelpine import settings


def reachable(url, default_port):
    """True if a TCP connection to the host and port in `url` succeeds."""
    parts = urlsplit(url)
    try:
        with socket.create_connection((parts.hostname, parts.port or default_port), timeout=2):
            return True
    except OSError:
        return False


def health(cfg):
    db = reachable(cfg["database_url"], 5432)
    cache = reachable(cfg["redis_url"], 6379)
    return {
        "status": "ok" if db and cache else "degraded",
        "db": "ok" if db else "down",
        "cache": "ok" if cache else "down",
    }


def handler(cfg):
    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path != "/health":
                self.send_error(404)
                return
            body = json.dumps(health(cfg), separators=(",", ":")).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

    return Handler


def main():
    cfg = settings.load()
    print(f"api listening on :8000 (env={cfg['app_env']})", flush=True)
    ThreadingHTTPServer(("0.0.0.0", 8000), handler(cfg)).serve_forever()


if __name__ == "__main__":
    main()
