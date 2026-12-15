"""Independent arithmetic and corruption checks for the load observer."""

import unittest

from host import distribution, latency


class Timing(unittest.TestCase):
    def setUp(self):
        self.records, self.observed = [], []
        for i in range(10000):
            rev, actor = divmod(i, 100)
            start = i * 1_000_000
            end = start + 600_999
            hops = [
                [start + n, start + n + 10000, start + n + 30000]
                for n in [100000, 200000, 300000, 400000]
            ]
            self.records.append([actor, rev, str(i), 600])
            self.observed.append(
                [str(i), (2, 1, 3, 0)[actor % 4], start, start + 40000, hops, end]
            )

    def test_separate_commit_and_read(self):
        report = latency(self.records, self.observed[::-1])
        self.assertEqual(report["outcome"]["p95_us"], 430)
        self.assertEqual(report["receipt"]["max_us"], 600.999)
        self.assertEqual(report["afterCommit"]["p95_us"], 170.999)
        self.assertEqual(report["betweenSteps"]["p95_us"], 270)
        self.assertEqual(report["stepWork"]["p50_us"], 40)
        self.assertEqual(report["sqliteCommit"]["p50_us"], 80)
        self.assertEqual(report["lanes"]["stage"]["count"], 2500)

    def test_p95_and_count_straddle_limit(self):
        self.assertEqual(
            distribution([150000000] * 95 + [160000000] * 5)["p95_us"], 150000
        )
        self.assertEqual(
            distribution([150000000] * 94 + [160000000] * 6)["p95_us"], 160000
        )
        self.assertEqual(distribution([150000000, 150000001])["above150ms"], 1)

    def test_corrupt_observation(self):
        row = self.observed[0]
        for index, replacement in (
            (0, "1"),
            (1, 0),
            (1, True),
            (2, -1),
            (3, 120000),
            (4, row[4][:-1]),
            (5, 601000),
        ):
            with self.subTest(index=index, value=replacement):
                changed = row.copy()
                changed[index] = replacement
                with self.assertRaises(ValueError):
                    latency(self.records, [changed, *self.observed[1:]])
        self.records[0][1] = 1
        with self.assertRaises(ValueError):
            latency(self.records, self.observed)
