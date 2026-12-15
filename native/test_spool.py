"""Kill only this test's child. Keep the one-time key in pipes and use synthetic PCM."""

import hashlib
import json
import os
import select
import signal
import subprocess
import sys
import tempfile
from pathlib import Path

WIDTH = 240_000 * 6
PCM = b"".join(
    bytes((level, 0, 0, 255 - level, 0, 0)) * (WIDTH // 6) for level in (13, 42, 17)
)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def objects(path):
    return {
        f.name: (f.stat().st_ino, digest(f.read_bytes()))
        for f in path.iterdir()
        if not f.name.startswith(".")
    }


def exercise(binary, path, phase):
    key = os.urandom(32)
    gig = digest(("synthetic-" + phase).encode())
    args = [binary, path, gig]
    local = path / "spool"
    sink = path / "private-test-sink"
    name = f"{gig}-stereo-2"
    segment = local / name
    with subprocess.Popen(
        [*args, phase], stdin=subprocess.PIPE, stdout=subprocess.PIPE
    ) as proc:
        try:
            proc.stdin.write(key + PCM)
            proc.stdin.close()
            assert select.select([proc.stdout], [], [], 10)[0], "No durability boundary"
            assert proc.stdout.readline().decode().strip() == phase
        finally:
            proc.kill()
            proc.wait(timeout=4)
        assert proc.returncode == -signal.SIGKILL
    final_name = f"{gig}-archive.sealed"
    if phase == "finalized":
        assert not (local / "closed.sealed").exists()
        assert not segment.exists() and (sink / final_name).exists()
        segment = sink / name
    assert segment.exists()
    sealed = segment.read_bytes()
    assert len(sealed) == WIDTH + 28 and PCM[-128:] not in sealed
    prior = objects(sink)
    assert (name in prior) == (phase in ("published", "confirmed", "finalized"))
    if phase == "staged":
        assert (sink / ("." + name + ".incoming")).read_bytes() == sealed

    def resume(secret, ok=True):
        result = subprocess.run(
            [*args, "resume"],
            input=secret,
            capture_output=True,
            timeout=10,
            check=False,
        )
        if not ok:
            assert (
                result.returncode == 1
                and b"Recovery refused" in result.stderr
                and not result.stdout
            )
            return None
        assert result.returncode == 0, result.stderr.decode()
        return json.loads(result.stdout)

    resume(os.urandom(32), False)
    if phase == "save":
        segment.write_bytes(sealed[:-1] + bytes([sealed[-1] ^ 1]))
        resume(key, False)
        assert objects(sink) == prior
        segment.write_bytes(sealed)
    restored = resume(key)
    assert restored["sequence"] == [0, 1, 2] and restored["startFrames"] == [
        0,
        240000,
        480000,
    ]
    assert restored["bytes"] == len(PCM) and restored["sha256"] == digest(PCM)
    assert restored["remaining"] == 0
    assert (
        restored["pendingOnOpen"]
        == {
            "save": [0, 1, 2],
            "staged": [1, 2],
            "published": [1, 2],
            "confirmed": [1],
            "finalized": [],
        }[phase]
    )
    final = objects(sink)
    assert prior.items() <= final.items() and len(final) == 4
    assert final[name][1] == digest(sealed)
    assert {f.name for f in local.iterdir()} == {"index.sealed", "closed.sealed"}
    assert (
        final[final_name][1]
        == restored["finalSHA256"]
        == digest((local / "closed.sealed").read_bytes())
    )
    assert len(list(sink.iterdir())) == 4
    assert resume(key) == dict(restored, pendingOnOpen=[])
    assert objects(sink) == final
    return dict(
        restored,
        phase=phase,
        exit=-signal.SIGKILL,
        earlyObjects=len(prior),
        existingUnchanged=True,
        secondOpenPending=0,
        wrongKeyRejected=True,
        tamperedOrphanRejected=True if phase == "save" else None,
    )


def main(binary, out):
    if not __debug__:
        raise RuntimeError("Assertions must be enabled")
    with out.open("x") as file:
        for phase in ["save", "staged", "published", "confirmed", "finalized"]:
            with tempfile.TemporaryDirectory() as temp:
                item = exercise(binary, Path(temp), phase)
                print(json.dumps(item), file=file, flush=True)
                print(phase, item["bytes"], item["remaining"], flush=True)


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))
