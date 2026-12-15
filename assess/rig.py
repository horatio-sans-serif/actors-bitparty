"""Read-only measurement tools. Numerical limits here never certify a physical rehearsal."""

import argparse
import hashlib
import itertools
import json
import math
import re
import statistics
import wave
from pathlib import Path

RATE = 48_000
ROLES = {"guitar", "vocal", "mixer"}


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def integer(n):
    return type(n) is int and 0 <= n < 2**63


def digest(value):
    return isinstance(value, str) and re.fullmatch(r"[a-f0-9]{64}", value) is not None


def summary(values):
    if not values:
        return None
    ordered = sorted(values)
    return {
        "n": len(values),
        "p50": ordered[math.ceil(len(values) * 0.50) - 1],
        "p95": ordered[math.ceil(len(values) * 0.95) - 1],
        "max": ordered[-1],
    }


def transitions(data):
    """All timestamps use the same calibrated clock. Preserve one worst latency per cue."""
    error = data["error_us"]
    require(
        integer(error) and digest(data["manifest"]), "clock bound or manifest missing"
    )
    require(data["wan_absent"] is True and data["wired"] is True, "topology mismatch")
    require(integer(data["epoch"]) and data["epoch"] > 0, "invalid epoch")
    rows = data["cues"]
    require(len(rows) >= 100, "insufficient transitions")
    delay, skew = [], []
    last_commit = -1
    last_slot = None
    last_activation = {}
    base = rows[0]["sequence"]
    require(integer(base) and base > 0, "bad sequence")
    for i, row in enumerate(rows):
        seq, slot, sent = row["sequence"], row["slot"], row["commit_us"]
        require(
            integer(seq) and seq == base + i and integer(sent) and sent > last_commit,
            "out-of-order commit",
        )
        require(
            isinstance(slot, str) and 0 < len(slot) <= 128 and slot != last_slot,
            "missing or repeated slot",
        )
        events = row["applied"]
        require(
            len(events) == 3 and {e["role"] for e in events} == ROLES,
            "missing or duplicate device",
        )
        actual = []
        for e in events:
            role = e["role"]
            require(
                e["slot"] == slot
                and integer(e["sequence"])
                and e["sequence"] == seq
                and integer(e["epoch"])
                and e["epoch"] == data["epoch"]
                and e["manifest"] == data["manifest"],
                "wrong committed scene",
            )
            at = e["time_us"]
            require(
                integer(at) and at >= sent and at > last_activation.get(role, -1),
                "invalid activation time",
            )
            last_activation[role] = at
            actual.append(at)
        delay.append(max(actual) - sent)
        skew.append(max(actual) - min(actual))
        last_commit, last_slot = sent, slot
    latency, spread = summary(delay), summary(skew)
    return {
        "latency_us": latency,
        "activation_skew_us": spread,
        "paired_clock_error_us": 2 * error,
        "within_numeric_limits": latency["p95"] + 2 * error <= 150_000
        and spread["max"] + 2 * error <= 30_000,
    }


def onsets(path):
    """Find isolated above-threshold bursts on a single recorder's two PCM channels."""
    starts = [[], []]
    last = [-RATE, -RATE]
    clipped = [0, 0]
    frame = 0
    with wave.open(str(path), "rb") as wav:
        width = wav.getsampwidth()
        require(
            wav.getnchannels() == 2
            and wav.getframerate() == RATE
            and width in (2, 3)
            and wav.getcomptype() == "NONE",
            "expected stereo PCM at 48 kHz and 16 or 24 bits",
        )
        full = 1 << (8 * width - 1)
        while data := wav.readframes(4096):
            require(len(data) % (2 * width) == 0, "partial stereo frame")
            for offset in range(0, len(data), 2 * width):
                for k in (0, 1):
                    index = offset + k * width
                    x = int.from_bytes(
                        data[index : index + width], "little", signed=True
                    )
                    if x in (-full, full - 1):
                        clipped[k] += 1
                    if abs(x) >= full // 8:
                        if frame - last[k] >= RATE // 200:
                            starts[k].append(frame)
                        last[k] = frame
                        require(
                            frame - starts[k][-1] < RATE // 100,
                            "input is not a short isolated burst",
                        )
                frame += 1
        require(frame == wav.getnframes(), "truncated PCM")
    return starts[0], starts[1], clipped


def pairs(source, output, minimum, maximum):
    require(
        source
        and all(b - a > maximum - minimum for a, b in itertools.pairwise(source)),
        "reference pulses missing or too close",
    )
    # Reject ambiguous echoes or unmatched bursts instead of sliding the rest of the recording.
    i = 0
    offsets = []
    missing = []
    for n, a in enumerate(source):
        if i < len(output) and output[i] < a + minimum:
            raise ValueError("unexpected output pulse")
        if i < len(output) and output[i] <= a + maximum:
            offsets.append(output[i] - a)
            i += 1
            require(
                i == len(output) or output[i] > a + maximum, "ambiguous output pulse"
            )
        else:
            missing.append(n)
    require(i == len(output), "unmatched trailing pulse")
    return offsets, missing


def timing(calibration, recording, count):
    left, right, clips = onsets(calibration)
    require(len(left) >= 3 and not any(clips), "invalid recorder calibration")
    alignment, missing = pairs(left, right, -480, 480)
    require(
        not missing and max(alignment) - min(alignment) <= 1,
        "unstable recorder alignment",
    )
    offset = statistics.median_low(alignment)
    left, right, clips = onsets(recording)
    require(
        integer(count) and count >= 1 and len(left) == count, "reference count mismatch"
    )
    observed, loss = pairs(left, right, offset, offset + 2400)
    delays = [n - offset for n in observed]
    summary_frames = summary(delays)
    return {
        "rate": RATE,
        "recorder_offset_samples": offset,
        "count": count,
        "lost_indices": loss,
        "clipped_samples": clips,
        "latency_samples": summary_frames,
        "latency_ms": {
            k: v * 1000 / RATE for k, v in summary_frames.items() if k != "n"
        }
        if summary_frames
        else None,
        "within_numeric_limits": not loss
        and not any(clips)
        and summary_frames is not None
        and summary_frames["p95"] <= 720,
    }


def archive(data, folder):
    """Read sealed objects by sequential index only. Never open paths supplied by the manifest."""
    require(digest(data["manifest"]), "missing show identity")
    count = data["expected_frames"]
    require(integer(count) and count > 0, "missing independent capture duration")
    frame = 0
    gaps = []
    for i, item in enumerate(data["segments"]):
        start, length = item["start_frame"], item["frames"]
        require(
            integer(item["sequence"])
            and item["sequence"] == i
            and integer(start)
            and start == frame
            and integer(length)
            and 0 < length <= 10 * RATE,
            "non-contiguous segment",
        )
        if "gap" in item:
            require(
                isinstance(item["gap"], str) and item["gap"] and "sha256" not in item,
                "ambiguous gap",
            )
            gaps.append([start, start + length])
        else:
            path = folder / f"{i:08d}.sealed"
            require(
                item["confirmed"] is True
                and integer(item["bytes"])
                and item["bytes"] > 0
                and not path.is_symlink()
                and path.is_file()
                and path.stat().st_size == item["bytes"],
                "unconfirmed, missing or wrong-sized object",
            )
            with path.open("rb") as f:
                require(
                    hashlib.file_digest(f, "sha256").hexdigest() == item["sha256"],
                    "object checksum mismatch",
                )
        frame += length
    require(frame == count, "missing capture range")
    return {
        "frames": frame,
        "seconds": frame / RATE,
        "gaps": gaps,
        "within_numeric_limits": frame >= 1200 * RATE and not gaps,
    }


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    commands = cli.add_subparsers(dest="kind", required=True)
    commands.add_parser("cues").add_argument("trace", type=Path)
    audio = commands.add_parser("timing")
    audio.add_argument("calibration", type=Path)
    audio.add_argument("recording", type=Path)
    audio.add_argument("--count", type=int, required=True)
    backup = commands.add_parser("archive")
    backup.add_argument("trace", type=Path)
    backup.add_argument("folder", type=Path)
    args = cli.parse_args()
    try:
        if args.kind == "timing":
            report = timing(args.calibration, args.recording, args.count)
        else:
            data = json.loads(args.trace.read_bytes())
            report = (
                transitions(data) if args.kind == "cues" else archive(data, args.folder)
            )
    except (
        ValueError,
        TypeError,
        IndexError,
        KeyError,
        EOFError,
        AttributeError,
        OSError,
        wave.Error,
    ):
        cli.exit(2, "Invalid or incomplete input. Check the trace or pulse fixture.\n")
    print(
        json.dumps(
            {"scope": "numerical screening only", "measurements": report}, indent=2
        )
    )
    if not report["within_numeric_limits"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
