"""For a known local Studio process only. Save its public key once, outside source control."""

import http.client
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def main():
    port = int(
        subprocess.check_output(
            [Path.home() / "projects/bin/portboard", "get", "goatwand-studio"],
            text=True,
        )
    )
    connection = http.client.HTTPConnection("127.0.0.1", port, timeout=3)
    try:
        connection.request("GET", "/v1/key", headers={"X-Studio": "1"})
        reply = connection.getresponse()
        if reply.status != 200:
            raise RuntimeError("No test publisher")
        key = json.loads(reply.read(512))
    finally:
        connection.close()
    if (
        not isinstance(key, list)
        or len(key) != 32
        or not all(type(v) is int and 0 <= v < 256 for v in key)
    ):
        raise ValueError("Invalid fixture key")
    dest = ROOT / "target/studio-local/publisher.json"
    if dest.exists():
        if json.loads(dest.read_bytes()) != key:
            raise ValueError(
                "Publisher has changed. Keep the current pin and inspect the local Studio."
            )
    else:
        with dest.open("x") as f:
            json.dump(key, f)
    print("Public publisher pin verified", dest)


if __name__ == "__main__":
    main()
