"""Falsify the paired timing and order checks without running a worker."""

import unittest
from uuid import UUID

from host import distribution
from paired import digest, held_route, mixed, notice


class Pairs(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        recipient = str(UUID(int=1234567))
        states = [{"room": 19, "target": 21, "heat": True} for _ in range(100)]
        rows = []
        for index in range(10000):
            rev, actor = divmod(index, 100)
            cursor = index * 5 + 5
            op, receipt = (str(UUID(int=n)) for n in (index + 1, index + 10001))
            new, pin = notice(states[actor], actor, rev, op, recipient, cursor)
            states[actor] = new
            batch = (rev * 13 + actor // 8) * 1000
            inside = actor % 8
            first = batch + inside * 2
            commit = batch + 20 + inside
            start = batch + 60 + inside * 10
            spans = [
                first,
                first + 1,
                commit,
                batch + 40 + inside,
                *range(start, start + 5),
            ]
            rows.append(
                [
                    actor,
                    rev,
                    op,
                    (2, 1, 3, 0)[actor % 4],
                    spans,
                    cursor,
                    digest(new),
                    rev + 1,
                    index + 1,
                    1,
                    pin,
                    receipt,
                    digest([recipient, pin, receipt]),
                ]
            )
        cls.data = {
            "recipient": recipient,
            "rows": rows,
            "duplicates": [r[2] for r in rows if r[1] % 10 == 0],
            "counters": sorted(["load", f"room-{i}", 100] for i in range(100)),
        }

    def test_compare_timepoints(self):
        result = mixed(self.data, distribution)
        self.assertEqual(result["receipts"], 10000)
        self.assertEqual(result["outcome"]["max_us"], 0.020)
        self.assertEqual(result["endToEnd"]["max_us"], 0.120)
        self.assertEqual(result["byLane"]["emergency"]["outcome"]["count"], 2500)

    def test_reject_mutation(self):
        first, second = self.data["rows"][:2]
        for obj, k, value in [
            (first, 3, 0),
            (second, 2, first[2]),
            (first, 6, "wrong"),
            (first, 7, 2),
            (first, 9, 2),
            (second, 11, first[11]),
            (first, 10, "wrong"),
            (first, 12, "wrong"),
            (first[4], 4, 39),
            (first[4], 6, 64),
            (self.data["counters"][0], 2, 99),
            (self.data["duplicates"], 0, "foreign"),
            (second, 8, 1),
        ]:
            with self.subTest(field=k):
                old = obj[k]
                try:
                    obj[k] = value
                    with self.assertRaises(ValueError):
                        mixed(self.data, distribution)
                finally:
                    obj[k] = old

    def test_delayed_route_is_scoped(self):
        rows = []
        for scope, actor in [
            ("other", 0),
            *(("load", i) for i in range(1, 100)),
            ("load", 0),
        ]:
            for position in (1, 2):
                rows.append(
                    [
                        scope,
                        f"room-{actor}",
                        str(UUID(int=actor * 2 + position)),
                        position,
                        str(UUID(int=300 + len(rows))),
                        2,
                    ]
                )
        sample = {
            "rows": rows,
            "before": 200,
            "clockMs": 2000268,
            "releaseMs": 2000269,
            "wait": {
                "reason": "Busy",
                "operation": str(UUID(int=1)),
                "retry": 1,
                "observedMs": 2000000,
                "dueMs": 2000269,
            },
        }
        self.assertEqual(held_route(sample)["receiptsAfter"], 202)
        for obj, k, value in [
            (rows[0], 0, "load"),
            (rows[0], 3, 2),
            (rows[1], 4, rows[0][4]),
            (sample, "clockMs", 2000269),
            (sample, "before", 199),
            (sample["wait"], "dueMs", 2000300),
        ]:
            with self.subTest(field=k):
                old = obj[k]
                try:
                    obj[k] = value
                    with self.assertRaises(ValueError):
                        held_route(sample)
                finally:
                    obj[k] = old
