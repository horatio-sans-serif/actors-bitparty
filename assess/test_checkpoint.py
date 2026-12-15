"""Reject fabricated evidence even when the reported revision looks right."""

import unittest

from checkpoint import compare, operation, pressure, receipt, replay
from host import distribution


def pressure_fixture():
    return {
        "count": 1,
        "frames": [2020],
        "threshold": 2000,
        "pageBytes": 4096,
        "bytes": [8322432] * 2,
        "pinned": 0,
        "pending": 0,
        "writer": 2,
        "worker": 2,
        "journal": "wal",
        "admitted": [receipt(0)],
        "rejections": [
            {"status": "rejected", "error": "QueueFull", "operation_id": operation(1)}
            for _ in range(16)
        ],
        "resumed": receipt(1),
        "replay": replay(2),
        "reset": 43,
        "checkpoints": [
            [5, [1, 1], [3, 2], 0, 2020, 0],
            [5, [4, 3], [7, 5], 0, 2020, 2020],
            [10, [8, 6], [12, 9], 0, 43, 43],
        ],
    }


class Checkpoint(unittest.TestCase):
    def test_pinned(self):
        data = pressure_fixture()
        self.assertEqual(pressure(data, False)["resumed"], 2)
        for change in (
            {"bytes": [8322432, 8322433]},
            {"threshold": 3000},
            {"checkpoints": data["checkpoints"][1:]},
            {"reset": 2020},
            {"resumed": receipt(0)},
            {"rejections": data["rejections"][:-1]},
        ):
            with self.assertRaises(ValueError):
                pressure(data | change, False)

    def test_kill(self):
        data = pressure_fixture() | {
            "signal": 9,
            "mainOnly": 0,
            "recovered": [receipt(0)],
            "replay": replay(1),
            "after": replay(2),
        }
        self.assertEqual(pressure(data, True)["committed"], 1)
        for change in (
            {"signal": 15},
            {"mainOnly": 1},
            {"recovered": []},
            {"admitted": [receipt(0) | {"input": ""}]},
            {"after": replay(2) | {"effects": 1}},
        ):
            with self.assertRaises(ValueError):
                pressure(data | change, True)

    def test_timing(self):
        rows = [[[10 * i + k, 10 * i + k] for k in range(6)] for i in range(2048)]
        a = {
            "sync": [2, 2],
            "worker": None,
            "journal": "wal",
            "separate": False,
            "threshold": 1000,
            "readings": rows,
            "completed": [20500, 20500],
            "copies": [],
            "pauses": [],
            "replay": replay(2048),
            "outcomes": "dbb0ad1feba0b0161ea75a78983699c119752f2188eed85a4ffcd49a281d1cf5",
        }
        final = [10240, [20481, 8], [20490, 17], 0, 121, 121]
        b = a | {
            "separate": True,
            "worker": 2,
            "copies": [[1000, [2000, 2], [2004, 5], 0, 1001, 1001], final],
        }

        def measure(candidate):
            return compare(
                {"sqlite": "test", "runs": [a, candidate, b, a]}, distribution
            )

        self.assertEqual(measure(b)[1]["overlaps"], 1)
        for change in (
            {"worker": 1},
            {"copies": [final]},
            {"outcomes": ""},
            {"readings": rows[1:]},
            {"copies": [b["copies"][0], final[:-1] + [120]]},
            {"pauses": [200]},
            {"copies": [[1000, [2000, 2], [2004, 1], 0, 1001, 1001], final]},
        ):
            with self.assertRaises(ValueError):
                measure(b | change)
