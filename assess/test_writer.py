"""Independent writer timing example with a checkpoint every fifth call."""

import unittest

from host import writer_summary


class Profile(unittest.TestCase):
    def setUp(self):
        digest = "34ab76f8946532e06d36b29c31d590f0ea880617378acb34d6e4b8328d1ca3cc"
        rows = []
        for i in range(10240):
            rev, phase = divmod(i, 5)
            point = i * 100_000
            hook = {
                "hook": [point + 2000, point + 1000],
                "pages": phase + 1,
                "checkpoint": None,
            }
            if phase == 4:
                hook["checkpoint"] = {
                    "begin": [point + 3000, point + 1500],
                    "end": [point + 73000, point + 2500],
                    "log": 5,
                    "copied": 5,
                }
            rows.append(
                [
                    rev,
                    phase,
                    [point, point],
                    hook,
                    [point + (75000 if phase == 4 else 5000), point + 3000],
                ]
            )
        self.data = {
            "samples": rows,
            "mode": "wal",
            "sync": [2, 2],
            "threshold": 5,
            "paired": 2048,
            "commands": 2048,
            "digest": digest,
            "sqlite": "fixture",
            "replay": {
                "state": {"room": 19, "heat": False, "target": 18},
                "digest": digest,
                "revision": 2048,
                "effects": 0,
            },
        }

    def test_separate_clocks_and_subintervals(self):
        result = writer_summary(self.data)
        self.assertEqual(result["ordinary"]["wall"]["count"], 8192)
        self.assertEqual(result["ordinary"]["wall"]["p95_us"], 5)
        self.assertEqual(result["includingCheckpoint"]["wall"]["count"], 2048)
        self.assertEqual(result["includingCheckpoint"]["wall"]["p95_us"], 75)
        self.assertEqual(result["checkpointOnly"]["wall"]["max_us"], 70)
        self.assertEqual(result["checkpointOnly"]["threadCPU"]["max_us"], 1)
        self.assertEqual(result["longestCall"]["row"], 4)

    def test_refuse_misaligned_or_incomplete_callback(self):
        rows = self.data["samples"]
        hook = rows[4][3]
        for obj, key, value in [
            (rows[1], 0, 1),
            (rows[2], 1, True),
            (rows[2], 2, [0, 1]),
            (rows[1][3], "pages", 1),
            (hook, "checkpoint", None),
            (hook["checkpoint"], "copied", 4),
            (hook["checkpoint"], "begin", [0, 0]),
            (hook["checkpoint"], "end", [474000, 500000]),
            (self.data, "sync", [2, 1]),
            (self.data, "paired", 2047),
            (self.data["replay"], "digest", "f" * 64),
            (self.data["replay"], "effects", 1),
        ]:
            with self.subTest(field=key):
                original = obj[key]
                obj[key] = value
                with self.assertRaises(ValueError):
                    writer_summary(self.data)
                obj[key] = original
        rows.pop()
        with self.assertRaises(ValueError):
            writer_summary(self.data)
