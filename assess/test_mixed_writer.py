"""Reject mismatched clocks, joins, checkpoint state and labels."""

import copy
import unittest

from mixed_writer import check, controls


class MixedWriter(unittest.TestCase):
    def setUp(self):
        self.trace = [
            [
                "op",
                2,
                0,
                60,
                [[70, 80, 90], [110, 120, 130], [150, 160, 170], [190, 200, 210]],
                240,
            ]
        ]
        self.record = {
            "settings": [["wal", 2, 1000]] * 2,
            "sqlite": "3.54.0",
            "initial": [996, 0],
            "writes": [
                ["op", i, t, t + 10, t + 30, t + 34, pages, copied, t + 17]
                for i, (t, pages, copied) in enumerate(
                    [
                        (20, 998, 0),
                        (80, 1000, 1000),
                        (120, 2, 0),
                        (160, 6, 0),
                        (200, 9, 0),
                    ]
                )
            ],
        }

    def test_boundary(self):
        report = check(self.record, self.trace, expected=1)
        self.assertEqual(report["copied"]["count"], 1)
        self.assertEqual(report["ordinary"]["count"], 4)
        self.assertEqual(report["longestStep"]["phase"], 1)
        self.assertTrue(report["longestStep"]["checkpoint"])
        self.assertEqual(report["longestStep"]["cpuNs"], 4)
        self.assertEqual(report["longestStep"]["wallNs"], 10)

    def test_join_and_frames(self):
        for i, column, bad in [
            (0, 0, "x"),
            (0, 1, True),
            (0, 2, -4),
            (0, 3, 61),
            (1, 2, 79),
            (1, 3, 91),
            (1, 4, 10),
            (1, 5, 100),
            (1, 6, 999),
            (1, 7, 0),
            (2, 7, 2),
            (2, 8, 162),
            (3, 6, 1),
            (4, 1, 3),
        ]:
            data = copy.deepcopy(self.record)
            data["writes"][i][column] = bad
            with (
                self.subTest(index=i, column=column, bad=bad),
                self.assertRaises(ValueError),
            ):
                check(data, self.trace, expected=1)

    def test_settings(self):
        for key, bad in [
            ("sqlite", "3.49.3"),
            ("settings", [["wal", 2, 1000], ["wal", 2, 0]]),
            ("initial", [996, 1]),
            ("writes", []),
        ]:
            with self.subTest(key=key), self.assertRaises(ValueError):
                check(dict(self.record, **{key: bad}), self.trace, expected=1)

    def test_controls(self):
        good = [
            ["sleep", 0, 25000000, 0, 900],
            ["busy", 27000000, 54000000, 1500, 25001500],
        ]
        self.assertTrue(controls(good))
        for i, column, bad in [
            (0, 0, "busy"),
            (0, 2, 20000000),
            (1, 4, 20001499),
            (1, 3, 0),
            (1, 1, 20),
        ]:
            data = copy.deepcopy(good)
            data[i][column] = bad
            with self.subTest(index=i, column=column), self.assertRaises(ValueError):
                controls(data)
