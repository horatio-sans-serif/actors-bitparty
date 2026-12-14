"""Loopback HTTP adapter for the Rust BANDPLAN example (Python standard library)."""
import argparse
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
from pathlib import Path
import subprocess

HERE = Path(__file__).resolve().parent


class Worker:
    def __init__(self, binary, directory):
        self.child = subprocess.Popen([binary, "editor-worker", directory],
                                      stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

    def call(self, line):
        self.child.stdin.write(line + "\n")
        self.child.stdin.flush()
        raw = self.child.stdout.readline()
        if not raw:
            raise OSError("Bitparty worker stopped")
        reply = json.loads(raw)
        if "error" in reply:
            if reply["invalid"]:
                raise ValueError(reply["error"])
            raise OSError(reply["error"])
        return reply["ok"]

    def dispatch(self):
        while delivery := self.call("deliver"):
            self.call("ack " + delivery)

    def close(self):
        self.child.stdin.close()
        self.child.wait()
        self.child.stdout.close()


class Handler(BaseHTTPRequestHandler):
    def setup(self):
        super().setup()
        self.connection.settimeout(3)

    def reply(self, status, body, mime="application/json"):
        data = body.encode()
        self.send_response(status)
        self.send_header("Content-Type", mime + "; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Content-Security-Policy", "default-src 'self'; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'")
        self.end_headers()
        self.wfile.write(data)

    def valid_host(self):
        return self.headers.get_all("Host") == [self.server.authority]

    def do_GET(self):
        if not self.valid_host():
            return self.reply(403, '"invalid host"')
        if self.path == "/state":
            try:
                return self.reply(200, json.dumps(self.server.worker.call("state")))
            except OSError:
                return self.reply(503, '"Store unavailable. Reload before retrying."')
        assets = {"/": ("editor.html", "text/html"), "/editor.js": ("editor.js", "text/javascript")}
        if self.path not in assets:
            return self.reply(404, '"unknown route"')
        name, mime = assets[self.path]
        self.reply(200, (HERE / name).read_text(), mime)

    def do_POST(self):
        if self.path != "/command":
            return self.reply(404, '"unknown route"')
        if not self.valid_host() or self.headers.get_all("Origin") != ["http://" + self.server.authority]:
            return self.reply(403, '"invalid origin"')
        if self.headers.get_content_type() != "application/json":
            return self.reply(415, '"expected JSON"')
        lengths = self.headers.get_all("Content-Length", [])
        if (self.headers.get("Transfer-Encoding") or len(lengths) != 1 or
                not lengths[0].isascii() or not lengths[0].isdigit() or len(lengths[0]) > 4 or
                not 1 <= int(lengths[0]) <= 1024):
            return self.reply(413, '"expected a body of at most 1024 bytes"')
        try:
            data = self.rfile.read(int(lengths[0]))
            if len(data) != int(lengths[0]):
                raise ValueError("incomplete request")
            payload = json.loads(data)
            if not isinstance(payload, dict):
                raise ValueError("expected a command object")
            accepted = self.server.worker.call(json.dumps(payload, separators=(",", ":")))
            self.server.worker.dispatch()
        except (ValueError, RecursionError):
            return self.reply(400, '"Invalid command or tempo."')
        except OSError:
            return self.reply(503, '"Store unavailable. Reload and check the command receipt."')
        self.reply(200 if accepted else 409, json.dumps({"accepted": accepted}))


def serve(binary, directory, port, worker_type=Worker):
    directory.mkdir(parents=True, exist_ok=True)
    with HTTPServer(("127.0.0.1", port), Handler) as server:
        server.authority = f"127.0.0.1:{server.server_port}"
        server.worker = worker_type(binary, directory)
        try:
            server.worker.call("state")  # Verify lock, recovery and snapshot before advertising.
            print("http://" + server.authority, flush=True)
            server.serve_forever()
        finally:
            server.worker.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/debug/examples/bandplan"))
    parser.add_argument("--store", type=Path, required=True)
    parser.add_argument("--port", type=int, default=8731)
    args = parser.parse_args()
    try:
        serve(args.binary.resolve(), args.store, args.port)
    except KeyboardInterrupt:
        pass
