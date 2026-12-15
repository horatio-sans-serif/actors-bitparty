"""Exercise exact timing boundaries without running Studio or trusting a saved score."""

import hashlib
import json
import unittest

from native.activation import measure


def fixture():
    body = json.dumps({"epoch": 1, "revision": 9, "rows": [{"id": s} for s in "abc"]})
    manifest = hashlib.sha256(body.encode()).hexdigest()
    trace = []
    for i, step in enumerate(["ready", "clock"] + 100 * ["cue"] + ["clock"]):
        seq = min(100, max(0, i - 1))
        start = (i + 1) * 1_000_000_000
        event = {"step": step, "reports": {}, "start_ns": start}
        if step == "cue":
            event.update(sequence=seq, collected_ns=start + 500_000_000, all_us=500_000)
        for pid, role in enumerate(("guitar", "vocal", "mixer"), 10):
            report = {
                "action": step,
                "role": role,
                "pid": pid,
                "epoch": 1,
                "revision": 9,
                "manifest": manifest,
                "state": "Following Studio",
                "applied": seq,
                "latest": seq,
                "effectCue": seq,
                "slot": "abc"[(seq - 1) % 3] if seq else "",
                "read_ns": start + 400_000_000,
            }
            if step == "cue":
                report.update(
                    begin_ns=start + 120_000_000,
                    selected_ns=start + 130_000_000,
                    bound_ns=start + 150_000_000,
                )
            elif step == "clock":
                report.update(uptime_ns=start + 50)
            event["reports"][role] = report
        trace.append(event)
    return {"body": body, "manifest": manifest}, trace


class TestActivation(unittest.TestCase):
    def test_observer_does_not_set_selection_times(self):
        stats = measure(*fixture())
        self.assertEqual(stats["clockChecks"], 6)
        self.assertIs(stats["wired"], False)
        self.assertTrue(stats["withinSkew"] and stats["withinLatency"])
        self.assertEqual(stats["dispatchToBound_ns"]["p95"], 150_000_000)
        self.assertEqual(stats["skewUpper_ns"]["max"], 30_000_000)
        self.assertEqual(stats["afterBinding_ns"]["p95"], 350_000_000)
        self.assertEqual(stats["dispatchToReport_ns"]["p95"], 500_000_000)

    def test_one_late_peer_and_percentile_boundary(self):
        show, trace = fixture()
        for i in range(6):
            trace[2 + i]["reports"]["vocal"]["bound_ns"] += 1
            stats = measure(show, trace)
            self.assertFalse(stats["withinSkew"])
            self.assertEqual(stats["withinLatency"], i < 5)
            self.assertEqual(stats["widestCue"], 1)
        self.assertEqual(stats["dispatchToBound_ns"]["p95"], 150_000_001)

    def test_wrong_selection_or_reused_process(self):
        for field, value in {
            "role": "vocal",
            "pid": 11,
            "epoch": True,
            "revision": 8,
            "slot": "b",
            "manifest": "x",
            "applied": 2,
            "latest": 2,
            "effectCue": True,
            "state": "Local only",
        }.items():
            with self.subTest(field=field), self.assertRaises(ValueError):
                show, trace = fixture()
                trace[2]["reports"]["guitar"][field] = value
                measure(show, trace)

    def test_time_alignment_or_coverage(self):
        for index, field, delta in [
            (1, "uptime_ns", -1),
            (-1, "uptime_ns", 500_000_000),
            (2, "begin_ns", -1),
            (2, "selected_ns", 151_000_000),
            (2, "read_ns", 149_999_999),
            (2, "bound_ns", 123.12),
        ]:
            with self.subTest(field=field, index=index), self.assertRaises(ValueError):
                show, trace = fixture()
                trace[index]["reports"]["guitar"][field] = (
                    trace[index]["start_ns"] + delta
                )
                measure(show, trace)
        for corrupt in (
            lambda t: t.pop(5),
            lambda t: t.append(t[3]),
            lambda t: t[3]["reports"].pop("mixer"),
            lambda t: t[5].update(sequence=3),
            lambda t: t[6].update(all_us=1),
            lambda t: t[9].update(start_ns=t[8]["collected_ns"]),
        ):
            with self.subTest(case=corrupt), self.assertRaises(ValueError):
                show, trace = fixture()
                corrupt(trace)
                measure(show, trace)
