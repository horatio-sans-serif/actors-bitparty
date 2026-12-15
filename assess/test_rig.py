"""Synthetic reference inputs. No physical gate accepts results from this file."""

import copy
import hashlib
import json
import tempfile
import unittest
import wave
from pathlib import Path

import rig


def cue_fixture():
    data = {
        "manifest": "b" * 64,
        "error_us": 0,
        "epoch": 3,
        "wan_absent": True,
        "wired": True,
        "cues": [],
    }
    for i in range(100):
        t = i * 1_000_000
        slot = ["a", "b"][i % 2]
        commands = [
            {
                "role": role,
                "slot": slot,
                "epoch": 3,
                "sequence": i + 1,
                "manifest": data["manifest"],
                "time_us": t + 120_000 + k * 15_000,
            }
            for k, role in enumerate(sorted(rig.ROLES))
        ]
        data["cues"].append(
            {"commit_us": t, "slot": slot, "sequence": i + 1, "applied": commands}
        )
    return data


def pulses(path, delays, width=2, *, extra=False, clip=False, offset=6):
    step = 4800
    raw = bytearray(step * len(delays) * 2 * width)

    def mark(frame, channel, clipped=False):
        at = (2 * frame + channel) * width
        value = (1 << (8 * width - 1)) - 1 if clipped else 1 << (8 * width - 2)
        raw[at : at + width] = value.to_bytes(width, "little", signed=True)

    for i, delay in enumerate(delays):
        frame = step * i + 480
        mark(frame, 0)
        if delay is not None:
            mark(frame + offset + delay, 1, clip)
    if extra:
        mark(2350, 1)
    with wave.open(str(path), "wb") as f:
        f.setparams((2, width, 48000, 0, "NONE", "not compressed"))
        f.writeframes(raw)


class Instruments(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.cal = self.root / "align.wav"
        self.recording = self.root / "pulse.wav"

    def test_times(self):
        data = cue_fixture()
        actual = rig.transitions(data)
        self.assertTrue(actual["within_numeric_limits"])
        self.assertEqual(actual["latency_us"]["p95"], 150_000)
        self.assertEqual(actual["activation_skew_us"]["max"], 30_000)
        for row in data["cues"][:5]:
            for e in row["applied"]:
                e["time_us"] += 1
        self.assertTrue(rig.transitions(data)["within_numeric_limits"])
        for e in data["cues"][5]["applied"]:
            e["time_us"] += 1
        self.assertFalse(rig.transitions(data)["within_numeric_limits"])
        data = cue_fixture()
        data["cues"][2]["applied"][0]["time_us"] -= 1
        self.assertFalse(rig.transitions(data)["within_numeric_limits"])
        data = cue_fixture()
        data["error_us"] = 1
        self.assertFalse(rig.transitions(data)["within_numeric_limits"])
        for corrupt in (
            lambda xs: xs.pop(),
            lambda xs: xs.append(dict(xs[0])),
            lambda xs: xs[0].update(slot="bad"),
            lambda xs: xs[1].update(epoch=1),
            lambda xs: xs[2].update(sequence=0),
            lambda xs: xs[1].update(role=xs[2]["role"]),
            lambda xs: xs[0].update(manifest="c" * 64),
        ):
            data = cue_fixture()
            corrupt(data["cues"][50]["applied"])
            with self.assertRaises(ValueError):
                rig.transitions(data)
        data = cue_fixture()
        data["cues"].pop()
        with self.assertRaises(ValueError):
            rig.transitions(data)

    def test_pulse(self):
        for width, offset in [(2, 6), (3, -6)]:
            pulses(self.cal, [0] * 4, width, offset=offset)
            pulses(self.recording, [480] * 10 + [720] * 9 + [960], width, offset=offset)
            observed = rig.timing(self.cal, self.recording, 20)
            self.assertEqual(observed["recorder_offset_samples"], offset)
            self.assertEqual(observed["latency_ms"], {"p50": 10, "p95": 15, "max": 20})
            self.assertTrue(observed["within_numeric_limits"])
            pulses(self.recording, [721] * 3, width, offset=offset)
            self.assertFalse(
                rig.timing(self.cal, self.recording, 3)["within_numeric_limits"]
            )

    def test_drops(self):
        pulses(self.cal, [0] * 4)
        pulses(self.recording, [120, None, 121, 122])
        observed = rig.timing(self.cal, self.recording, 4)
        self.assertEqual(observed["lost_indices"], [1])
        self.assertFalse(observed["within_numeric_limits"])
        self.assertEqual(observed["latency_samples"]["max"], 122)
        pulses(self.recording, [111] * 4, clip=True)
        self.assertFalse(
            rig.timing(self.cal, self.recording, 4)["within_numeric_limits"]
        )
        pulses(self.recording, [240] * 4, extra=True)
        with self.assertRaises(ValueError):
            rig.timing(self.cal, self.recording, 4)
        pulses(self.cal, [0, 0, 2, 0])
        pulses(self.recording, [240] * 3)
        with self.assertRaises(ValueError):
            rig.timing(self.cal, self.recording, 3)
        pulses(self.cal, [0] * 3)
        with self.assertRaises(ValueError):
            rig.timing(self.cal, self.recording, 4)

    def test_ranges(self):
        data = {
            "manifest": "f" * 64,
            "expected_frames": 1200 * rig.RATE,
            "segments": [],
        }
        for i in range(240):
            blob = hashlib.sha256(str(i).encode()).digest()
            (self.root / f"{i:08d}.sealed").write_bytes(blob)
            data["segments"].append(
                {
                    "sequence": i,
                    "start_frame": i * 240000,
                    "frames": 240000,
                    "confirmed": True,
                    "bytes": len(blob),
                    "sha256": hashlib.sha256(blob).hexdigest(),
                }
            )
        self.assertTrue(rig.archive(data, self.root)["within_numeric_limits"])
        for mutate in (
            lambda a: a.pop(),
            lambda a: a.pop(5),
            lambda a: a.reverse(),
            lambda a: a[7].update(sha256="0" * 64),
            lambda a: a[8].update(confirmed=False),
            lambda a: a[3].update(start_frame=1),
            lambda a: a[6].update(gap="capacity"),
        ):
            broken = copy.deepcopy(data)
            mutate(broken["segments"])
            with self.assertRaises(ValueError):
                rig.archive(broken, self.root)
        data["segments"][2] = {
            "sequence": 2,
            "start_frame": 480000,
            "frames": 240000,
            "gap": "limit",
        }
        observed = rig.archive(data, self.root)
        self.assertEqual(observed["gaps"], [[480000, 720000]])
        self.assertFalse(observed["within_numeric_limits"])
        (self.root / "00000005.sealed").write_bytes(bytes(32))
        with self.assertRaises(ValueError):
            rig.archive(data, self.root)


def measure(verbose=False):
    results = {}
    for name in ("times", "pulse", "drops", "ranges"):
        tests = unittest.TestResult()
        Instruments("test_" + name).run(tests)
        results[name] = int(tests.wasSuccessful() and tests.testsRun == 1)
        if verbose:
            for _, error in tests.errors + tests.failures:
                print(error)
    return results


if __name__ == "__main__":
    results = measure(verbose=True)
    print(json.dumps(results))
    if not all(results.values()):
        raise SystemExit(1)
