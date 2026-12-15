"""Independent hand-timed batches for the paired control trace."""

import unittest

from paired_steps import LIMIT, PHASES, batch_intervals


class Steps(unittest.TestCase):
    def setUp(self):
        # Two requests, first actor finishes after the second one.
        self.batch = [
            [0, 0, "a", 2, [1, 2, 28, 29, 36, 37, 38, 39, 40], 10, None, 1, 2],
            [1, 0, "b", 1, [3, 4, 25, 30, 31, 32, 33, 34, 35], 9, None, 1, 1],
        ]
        self.steps = [
            [3 + i, op, PHASES[i // 2], 5 + 3 * i, 6 + 3 * i, 7 + 3 * i]
            for i, op in enumerate("babababa")
        ]

    def result(self):
        return batch_intervals(self.batch, self.steps, 0, 0, 0)

    def extend(self, ts, n):
        for row in self.steps + self.batch:
            marks = row[4] if isinstance(row[4], list) else row
            for i in range(0 if marks is not row else 3, len(marks)):
                if marks[i] >= ts:
                    marks[i] += n

    def test_first_maximum_and_complete_partition(self):
        best, spans = self.result()
        self.assertEqual((best["segment"], best["start"], best["end"]), ("admit", 1, 2))
        self.assertEqual(best["late"], [0, 0])
        self.assertEqual(sum(n for _, n in spans), 39)
        self.assertEqual(len(spans), 39)

    def test_commit_pause(self):
        self.extend(16, LIMIT + 1)
        best, _ = self.result()
        self.assertEqual(
            best,
            {
                "firstActor": 0,
                "revision": 0,
                "actor": 0,
                "cursor": 6,
                "phase": "edge.outbox",
                "segment": "commit",
                "start": 15,
                "end": 16 + LIMIT + 1,
                "late": [2, 2],
                "covered": [2, 2],
            },
        )

    def test_threshold(self):
        self.extend(40, LIMIT - 39)
        best, _ = self.result()
        self.assertEqual(best["late"], [0, 0])
        self.batch[0][4][-1] += 1
        best, _ = self.result()
        self.assertEqual((best["segment"], best["covered"]), ("confirm", [0, 1]))

    def test_unrelated_wait(self):
        self.extend(40, LIMIT + 20)
        self.extend(25, LIMIT + 10)
        best, _ = self.result()
        self.assertEqual(best["late"], [2, 2])
        self.assertEqual(best["covered"], [0, 1])

    def test_no_early_attribution(self):
        self.extend(34, LIMIT + 5)
        self.extend(2, LIMIT + 10)
        best, _ = self.result()
        self.assertEqual(best["late"], [1, 2])
        self.assertEqual(best["covered"], [1, 1])

    def test_equal_clock_ticks(self):
        self.steps[2][3] = 10
        self.batch[0][4][4] = 35
        self.assertEqual(self.result()[0]["start"], 10)

    def test_corruption(self):
        for row, index, bad in (
            (self.steps[0], 1, "c"),
            (self.steps[0], 0, 4),
            (self.steps[1], 1, "b"),
            (self.steps[1], 2, "committed"),
            (self.steps[2], 3, 9),
            (self.steps[2], 4, 10),
            (self.steps[3], 5, True),
            (self.steps[0], 3, 3),
            (self.steps[6], 5, 27),
            (self.batch[1], 5, 10),
            (self.batch[1][4], 3, 28),
            (self.batch[0][4], 4, 34),
            (self.batch[0][4], 2, 27),
            (self.batch[0][4], 0, -1),
            (self.batch[0][4], 7, 39.5),
        ):
            with self.subTest(index=index, bad=bad):
                old = row[index]
                try:
                    row[index] = bad
                    with self.assertRaises(ValueError):
                        self.result()
                finally:
                    row[index] = old

    def test_omitted_or_extra(self):
        self.steps.append(self.steps[-1])
        with self.assertRaises(ValueError):
            self.result()
        self.steps = self.steps[:-2]
        with self.assertRaises(ValueError):
            self.result()
