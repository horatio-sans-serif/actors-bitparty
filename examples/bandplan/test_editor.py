"""Local WebKit acceptance test. Usage: python3 test_editor.py BANDPLAN WEBKIT_DRIVER"""
import http.client
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from contextlib import contextmanager

from editor import Worker, serve

HERE = Path(__file__).resolve()


class LostAcknowledgement(Worker):
    def dispatch(self):
        assert self.call("deliver")  # Receiver commits; sender's acknowledgement is lost.


@contextmanager
def server(binary, directory, port=0, lose_ack=False):
    args = ([str(HERE), "serve", binary, directory, str(port)] if lose_ack else
            [str(HERE.with_name("editor.py")), "--binary", binary, "--store", directory, "--port", str(port)])
    process = subprocess.Popen([sys.executable, "-B", *args], stdout=subprocess.PIPE, text=True)
    try:
        address = process.stdout.readline().strip()
        assert address.startswith("http://127.0.0.1:"), address
        yield address
    finally:
        process.terminate()
        process.wait(timeout=5)
        process.stdout.close()


def http_checks(port, address):
    for headers, body, expected in [
        ({"Origin": "http://unrelated.invalid"}, "{}", 403),
        ({"Host": "unrelated.invalid", "Origin": address}, "{}", 403),
        ({"Origin": address}, "x" * 1025, 413),
        ({"Origin": address}, "{}", 400),
    ]:
        conn = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
        conn.request("POST", "/command", body, {"Content-Type": "application/json", **headers})
        assert conn.getresponse().status == expected
        conn.close()


def verify(binary, driver, root):
    directory = root / "store"
    with server(binary, directory, lose_ack=True) as address:
        port = int(address.rsplit(":", 1)[1])
        http_checks(port, address)
        ui = subprocess.Popen([driver, address, root])
        try:
            for _ in range(400):
                if (root / "edited").exists():
                    break
                if ui.poll() is not None:
                    raise RuntimeError(f"WebKit exited {ui.returncode}")
                time.sleep(.1)
            else:
                raise TimeoutError("WebKit edit")
            first = json.loads((directory / "plan.json").read_text())
            assert first["playing"] == 0 and len(first["pending"]) == len(first["trace"]) == 1
        except BaseException:
            ui.terminate()
            ui.wait()
            raise
    try:
        with server(binary, directory, port):
            (root / "restarted").touch()
            assert ui.wait(timeout=60) == 0
            state = json.loads((directory / "plan.json").read_text())
            a, b = state["trace"]
            assert a["event"] == b["event"] == first["pending"][0]
            assert [a["applied"], b["applied"]] == [True, False]
            assert state["playing"] == 1 and not state["pending"]
            # Corrupt only this disposable fixture to exercise the public error response.
            snapshot = directory / "plan.json"
            snapshot.write_text("{")
            conn = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
            conn.request("GET", "/state")
            assert conn.getresponse().status == 503
            conn.close()
            assert snapshot.read_text() == "{"
            print("Command", a["event"]["command"], "delivery", a["event"]["id"], "2 attempts, 1 effect.")
    finally:
        if ui.poll() is None:
            ui.terminate()
            ui.wait()


if __name__ == "__main__":
    if sys.argv[1] == "serve":
        _, _, binary, directory, port = sys.argv
        serve(binary, Path(directory), int(port), LostAcknowledgement)
    else:
        with tempfile.TemporaryDirectory(prefix="bandplan-ui-") as tmp:
            verify(str(Path(sys.argv[1]).resolve()), str(Path(sys.argv[2]).resolve()), Path(tmp))
