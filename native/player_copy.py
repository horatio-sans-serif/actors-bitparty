"""Pair a fresh copy of the verified Mac app to a private Studio on loopback."""

import argparse
import json
import os
import plistlib
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def pair(app, link, destination):
    if link.is_symlink() or not link.is_file() or link.stat().st_size > 2048:
        raise ValueError("Select the operator's local public link")
    data = json.loads(link.read_bytes())
    key = data["publisher"]
    port = data["port"]
    if (
        data.keys() != {"publisher", "port", "schema"}
        or data["schema"] != "brunch.player-link/1"
        or not isinstance(key, list)
        or len(key) != 32
        or not all(type(i) is int and 0 <= i <= 255 for i in key)
        or type(port) is not int
        or not 0 < port <= 65535
        or destination.suffix != ".app"
        or destination.resolve().is_relative_to(app.resolve())
    ):
        raise ValueError("Invalid local player pairing")
    verify = ["codesign", "--verify", "--strict"]
    subprocess.run([*verify, app], check=True)
    # copytree refuses an existing destination. Never change a verified build.
    shutil.copytree(app, destination)
    info = destination / "Contents/Info.plist"
    props = plistlib.loads(info.read_bytes())
    props["StudioPort"] = port
    info.write_bytes(plistlib.dumps(props))
    (destination / "Contents/Resources/publisher.json").write_text(json.dumps(key))
    subprocess.run(
        ["codesign", "--force", "--sign", "-", "--timestamp=none", destination],
        check=True,
    )
    subprocess.run([*verify, destination], check=True)


if __name__ == "__main__":
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("link", type=Path)
    parser.add_argument("destination", type=Path)
    options = parser.parse_args()
    pair(
        (ROOT / "target/Brunch.app").resolve(strict=True),
        options.link,
        options.destination.absolute(),
    )
    print(options.destination)
