"""Loopback-only extension of the BANDPLAN editor adapter for the Rust studio."""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import threading
import uuid
from http.server import ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "examples/bandplan"))
from editor import Handler, Worker

ASSETS = {
    "/icon.svg": ("icon.svg", "image/svg+xml"),
    "/": ("index.html", "text/html"),
    "/history.html": ("history.html", "text/html"),
    "/history.js": ("history.js", "text/javascript"),
    "/studio.css": ("studio.css", "text/css"),
    **{
        "/" + s: (s, "text/javascript")
        for s in (
            "app.js",
            "scene.js",
            "sw.js",
            "gig.js",
            "directory.js",
            "inputs.js",
            "metadata.js",
            "sections.js",
            "annotations.js",
            "sealed.js",
            "handler.js",
        )
    },
}


def build_input_trial():
    """Compile a private, content-addressed Mac helper before serving owner screens."""
    native = HERE.parent / "native"
    env = os.environ.copy()
    xcode = Path("/Volumes/VAULT/Developer/Xcode/Xcode.app/Contents/Developer")
    if xcode.is_dir():
        env.setdefault("DEVELOPER_DIR", str(xcode))
    sources = [
        native / "InputsMain.swift",
        *(
            native / "Stage" / (name + ".swift")
            for name in (
                "Show",
                "Sections",
                "Revision",
                "Readiness",
                "Media",
                "StudioLink",
                "Effects",
                "Offline",
                "Desk",
                "AssignedInputs",
            )
        ),
    ]
    stamp = hashlib.sha256(Path(__file__).read_bytes())
    for path in sources:
        stamp.update(hashlib.sha256(path.read_bytes()).digest())
    target = HERE / "target" / "inputs"
    target.mkdir(exist_ok=True, parents=True)
    binary = target / stamp.hexdigest()
    if not binary.is_file():
        with tempfile.TemporaryDirectory(dir=target) as work:
            result = Path(work) / "trial"
            subprocess.run(
                [
                    "xcrun",
                    "--sdk",
                    "macosx",
                    "swiftc",
                    "-parse-as-library",
                    "-warnings-as-errors",
                    "-whole-module-optimization",
                    "-Onone",
                    *sources,
                    "-o",
                    result,
                ],
                check=True,
                env=env,
            )
            os.replace(result, binary)
    return binary


class Studio(Worker):
    def __init__(
        self, binary, path, directory_owner=False, venue_history=False, note_grants=None
    ):
        if venue_history and not directory_owner:
            raise ValueError("Venue history requires --directory-owner")
        options = (
            ["--venue-history" if venue_history else "--directory-owner"]
            if directory_owner
            else []
        )
        if note_grants is not None:
            options[:0] = ["--note-grants", str(note_grants)]
        self.directory_owner = directory_owner
        self.input_trial = None
        if directory_owner:
            try:
                self.input_trial = build_input_trial()
            except (OSError, subprocess.CalledProcessError):
                print(
                    "The native input trial is unavailable. Planning stays local.",
                    file=sys.stderr,
                )
        self.trial_lock = threading.Lock()
        self.child = subprocess.Popen(
            [binary, path, "--local-feed", *options],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
        )
        self.lock = threading.Lock()
        self.changed = threading.Condition(self.lock)
        self.ticket = uuid.uuid4().hex
        self.readers = threading.BoundedSemaphore(12)

    def measurements(self):
        if not self.directory_owner:
            return {"error": "PermissionDenied"}
        if self.input_trial is None:
            return {"error": "TrialUnavailable"}
        if not self.trial_lock.acquire(blocking=False):
            return {"error": "Busy"}
        try:

            def read(op, target):
                return self.request({"op": op, "target": target, "scope": "brunch"})

            signed = read("soundcheck", "gig")
            if "error" in signed:
                return signed
            show = read("bundle", "set")
            args = {
                "plan": signed,
                "show": show,
                "revision": read("state", "gig")["revision"],
                "trust": read("key", "set"),
            }
            run = subprocess.run(
                [self.input_trial],
                input=json.dumps(args),
                text=True,
                capture_output=True,
                check=False,
                timeout=5,
            )
            if signed != read("soundcheck", "gig"):
                return {"error": "VersionConflict"}
            if run.returncode:
                return {"error": "TrialUnavailable"}
            return json.loads(run.stdout)
        except subprocess.TimeoutExpired:
            return {"error": "StoreUnavailable"}
        finally:
            self.trial_lock.release()

    def request(self, data):
        with self.changed:
            if data["op"] == "stage":
                previous = data.pop("after", None)
                # Waiting clients release the single-writer lock. The ticket is a wake
                # hint only. Every reply reads the durable row and signs a fresh nonce.
                if previous:
                    self.changed.wait_for(lambda: self.ticket != previous, timeout=0.4)
            self.child.stdin.write(
                json.dumps(
                    data, separators=(",", ":"), ensure_ascii=False, allow_nan=False
                )
                + "\n"
            )
            self.child.stdin.flush()
            raw = self.child.stdout.readline()
            if not raw:
                raise OSError("studio stopped")
            result = json.loads(raw)
            if data["op"] == "stage" and result and "error" not in result:
                return {"ticket": self.ticket, "snapshot": result}
            if data["scope"] == "brunch" and (
                data["op"] == "control"
                or (data["op"] == "send" and data.get("target") not in ("gig", "mail"))
            ):
                self.ticket = uuid.uuid4().hex
                self.changed.notify_all()
            return result


class Web(Handler):
    def log_message(self, *args):
        # URLs can contain operation IDs. Keep the local request log empty.
        pass

    def end_headers(self):
        self.send_header("Cross-Origin-Resource-Policy", "same-origin")
        self.send_header("Referrer-Policy", "no-referrer")
        super().end_headers()

    def rpc(self, request):
        try:
            if request["op"] == "measure":
                result = self.server.worker.measurements()
            else:
                result = self.server.worker.request(request)
        except (ValueError, RecursionError, UnicodeError):
            return self.reply(400, '{"error":"BadSchema"}')
        except OSError:
            return self.reply(503, '{"error":"StoreUnavailable"}')
        status = 200
        if result is None:
            status = 404
        # Fetching an existing terminal receipt succeeds even when the original
        # operation was rejected. The command endpoint still reports a conflict.
        found_terminal = (
            request["op"] == "receipt"
            and isinstance(result, dict)
            and result.get("operation_id") == request.get("id")
            and result.get("status") in ("rejected", "expired")
            and result.get("phase") == result["status"]
        )
        if isinstance(result, dict) and result.get("error") and not found_terminal:
            status = {
                "BadSchema": 400,
                "PermissionDenied": 403,
                "NoRoute": 404,
                "StoreUnavailable": 503,
                "QueueFull": 429,
            }.get(result["error"], 409)
        self.reply(status, json.dumps(result, allow_nan=False, separators=(",", ":")))

    def do_GET(self):
        if not self.valid_host():
            return self.reply(403, '{"error":"PermissionDenied"}')
        url = urlsplit(self.path)
        if url.path in ASSETS:
            file, mime = ASSETS[url.path]
            return self.reply(200, (HERE / "web" / file).read_text(), mime)
        if self.headers.get("X-Studio") != "1":
            return self.reply(403, '{"error":"PermissionDenied"}')
        q = parse_qs(url.query)
        if url.path == "/v1/gigs/brunch/stage":
            match = re.fullmatch(
                r"challenge=([0-9a-f-]{36})(?:&after=([0-9a-f]{32}))?", url.query
            )
            if not match:
                return self.reply(400, '{"error":"BadSchema"}')
            if not self.server.worker.readers.acquire(blocking=False):
                return self.reply(429, '{"error":"QueueFull"}')
            try:
                return self.rpc(
                    {
                        "op": "stage",
                        "scope": "brunch",
                        "challenge": match[1],
                        "after": match[2],
                    }
                )
            finally:
                self.server.worker.readers.release()
        if url.path == "/v1/gigs/brunch/soundcheck/readings":
            return self.rpc({"op": "measure"})
        if url.path == "/v1/gigs/brunch/soundcheck":
            return self.rpc({"op": "soundcheck", "scope": "brunch", "target": "gig"})
        if url.path == "/v1/gigs/brunch/note-grant":
            return self.rpc({"op": "noteGrant", "target": "mail", "scope": "brunch"})
        if url.path == "/v1/gigs/brunch/bundle":
            return self.rpc({"op": "bundle", "scope": "brunch"})
        if url.path == "/v1/gigs/brunch/candidate":
            return self.rpc({"op": "candidate", "scope": "brunch"})
        if url.path == "/v1/key":
            return self.rpc({"op": "key", "scope": "brunch"})
        if match := re.fullmatch(
            r"/v1/workspaces/(home|brunch)/actors/(room|set)/history/([1-9][0-9]{0,15})/([a-f0-9]{64})",
            self.path,
        ):
            scope, target, cursor, pin = match.groups()
            if (scope, target) not in {("home", "room"), ("brunch", "set")}:
                return self.reply(404, '{"error":"NoRoute"}')
            return self.rpc(
                {
                    "op": "compare",
                    "scope": scope,
                    "target": target,
                    "cursor": int(cursor),
                    "pin": pin,
                }
            )
        if match := re.fullmatch(r"/v1/receipts/([a-f0-9-]{36})", url.path):
            return self.rpc(
                {"op": "receipt", "scope": q.get("scope", [""])[0], "id": match[1]}
            )
        if match := re.fullmatch(
            r"/v1/workspaces/(home|brunch)/actors/(room|set|logic|gig)(/replay)?",
            url.path,
        ):
            scope, target, replay = match.groups()
            cursor = q.get("cursor", ["0"])[0]
            if not re.fullmatch("[0-9]{1,18}", cursor):
                return self.reply(400, '{"error":"BadCursor"}')
            return self.rpc(
                {
                    "scope": scope,
                    "target": target,
                    "op": "replay" if replay else "state",
                    "cursor": int(cursor),
                }
            )
        self.reply(404, '{"error":"NoRoute"}')

    def do_POST(self):
        if (
            not self.valid_host()
            or self.headers.get_all("Origin") != ["http://" + self.server.authority]
            or self.headers.get("X-Studio") != "1"
        ):
            return self.reply(403, '{"error":"PermissionDenied"}')
        match = re.fullmatch(r"/v1/workspaces/(home|brunch)/commands", self.path)
        if not match:
            return self.reply(404, '{"error":"NoRoute"}')
        if self.headers.get_content_type() != "application/json":
            return self.reply(415, '{"error":"BadSchema"}')
        length = self.headers.get_all("Content-Length", [])
        if (
            self.headers.get("Transfer-Encoding")
            or len(length) != 1
            or not re.fullmatch("[0-9]{1,6}", length[0])
            or not 1 <= int(length[0]) <= 262144
        ):
            return self.reply(413, '{"error":"BadSize"}')
        try:
            raw = self.rfile.read(int(length[0]))
            body = json.loads(raw)
            if len(raw) != int(length[0]) or not isinstance(body, dict):
                raise ValueError
            if body.get("op") == "inbox" and (
                match[1] != "brunch" or body.get("target") != "mail"
            ):
                raise ValueError
            if body.get("op") not in ("send", "test", "control", "assert", "inbox"):
                raise ValueError
            allowed = (
                {"op", "target", "mode", "action", "equals"}
                if body["op"] == "control"
                else {"op", "target", "command"}
            )
            if body["op"] == "assert":
                allowed.add("expected")
            if body.keys() - allowed:
                raise ValueError
        except (ValueError, RecursionError, UnicodeError):
            return self.reply(400, '{"error":"BadSchema"}')
        self.rpc(dict(body, scope=match[1]))


def serve(
    binary,
    store,
    port,
    directory_owner=False,
    venue_history=False,
    note_grants=None,
    player_link=None,
):
    os.umask(0o077)
    if store.is_symlink():
        raise ValueError("Use a dedicated fixture directory")
    store.mkdir(parents=True, exist_ok=True)
    with ThreadingHTTPServer(("127.0.0.1", port), Web) as server:
        server.authority = f"127.0.0.1:{server.server_port}"
        server.worker = Studio(
            str(binary), str(store), directory_owner, venue_history, note_grants
        )
        try:
            if not server.worker.request({"op": "state", "scope": "brunch"}).get(
                "state"
            ):
                raise RuntimeError("Studio not ready")
            if player_link is not None:
                public = server.worker.request(
                    {"op": "key", "target": "set", "scope": "brunch"}
                )
                with player_link.open("x") as output:
                    json.dump(
                        {
                            "schema": "brunch.player-link/1",
                            "port": server.server_port,
                            "publisher": public,
                        },
                        output,
                    )
            print("http://" + server.authority, flush=True)
            server.serve_forever()
        finally:
            server.worker.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--binary", type=Path, default=HERE / "target/release/goatwand-studio"
    )
    parser.add_argument("--store", type=Path, required=True)
    parser.add_argument("--port", type=int, default=0)
    parser.add_argument(
        "--player-link",
        type=Path,
        help="Write a new public Mac pairing file for this local worker",
    )
    parser.add_argument(
        "--note-grants",
        type=Path,
        help="Operator-approved public identities for one synthetic show",
    )
    parser.add_argument(
        "--directory-owner",
        action="store_true",
        help="Enable synthetic contacts for this local fixture",
    )
    parser.add_argument(
        "--venue-history",
        action="store_true",
        help="Allow the fixture owner to keep reviewed venue copies",
    )
    try:
        serve(**vars(parser.parse_args()))
    except KeyboardInterrupt:
        pass
