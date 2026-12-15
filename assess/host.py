"""Execute the local conformance fixture. Keep the observed raw results by source hash."""

import datetime as dt
import hashlib
import json
import os
import platform
import re
import subprocess
from itertools import pairwise
from pathlib import Path

import checkpoint
import mixed_writer
import paired
import paired_steps

ROOT = Path(__file__).resolve().parents[1]
STUDIO = ROOT / "studio"


def fingerprint(files):
    return hashlib.sha256(
        json.dumps(
            {
                str(p.relative_to(ROOT)): hashlib.sha256(p.read_bytes()).hexdigest()
                for p in sorted(files)
                if p.is_file()
            },
            sort_keys=True,
        ).encode()
    ).hexdigest()


def source():
    return fingerprint(
        [
            *STUDIO.glob("Cargo.*"),
            ROOT / "assess/paired.py",
            ROOT / "assess/paired_steps.py",
            ROOT / "assess/checkpoint.py",
            ROOT / "assess/mixed_writer.py",
            *(STUDIO / "src").glob("*"),
            *ROOT.glob("Cargo.*"),
            *(ROOT / "src").rglob("*.rs"),
        ]
    )


def ui_source():
    return fingerprint(
        [
            *(STUDIO / "web").glob("*"),
            STUDIO / "serve.py",
            STUDIO / "test_ui.py",
            ROOT / "native/InputsMain.swift",
            ROOT / "native/PrivateProbe.swift",
            ROOT / "native/desktop/ReviewText.swift",
            STUDIO / "private_player.py",
            STUDIO / "handler_test.py",
            STUDIO / "state_test.py",
            *(ROOT / "native/Stage").glob("*.swift"),
            ROOT / "examples/bandplan/editor.py",
        ]
    )


def native_source():
    folder = ROOT / "native"
    return fingerprint(
        [
            folder / "project.yml",
            *folder.glob("*.py"),
            *folder.glob("*.mjs"),
            *folder.rglob("*.swift"),
            ROOT / "assess/host.py",
            ROOT / "assess/rig.py",
        ]
    )


LANES = ("emergency", "stage", "interactive", "background")
TIMING_CASES = ("commitTiming", "batchTiming", "laneTiming")


def distribution(ns):
    values = sorted(ns)
    n = len(values)

    def percentile(p):
        return values[(p * n + 99) // 100 - 1] / 1000

    return {
        "count": n,
        "p50_us": percentile(50),
        "p95_us": percentile(95),
        "p99_us": percentile(99),
        "max_us": values[-1] / 1000,
        "above150ms": sum(v > 150_000_000 for v in values),
    }


def latency(records, raw):
    """Verify monotonic timestamps in ns before converting to microseconds."""
    if len(raw) != 10_000 or len(records) != 10_000:
        raise ValueError("Expected 10,000 matched commands")
    times = {}
    transactions = []
    for op, lane, start, admitted, hops, observed in raw:
        if op in times or len(hops) != 4 or any(len(step) != 3 for step in hops):
            raise ValueError("Duplicate command or missing hop")
        instants = [start, admitted, *(t for step in hops for t in step), observed]
        if (
            any(type(t) is not int or t < 0 for t in instants)
            or instants != sorted(instants)
            or type(lane) is not int
            or lane not in range(4)
        ):
            raise ValueError("Invalid lane or timestamps")
        transactions.extend((begin, end) for begin, _, end in hops)
        times[op] = lane, start, admitted, hops, observed
    transactions.sort()
    if any(a[1] > b[0] for a, b in pairwise(transactions)):
        raise ValueError("Overlapping single-writer steps")
    commands = []
    by_lane = {k: [] for k in LANES}
    for offset, (actor, revision, op, elapsed) in enumerate(records):
        if (revision, actor) != divmod(offset, 100) or op not in times:
            raise ValueError("Missing operation or out-of-order actor revision")
        lane, start, admitted, hops, observed = times.pop(op)
        if lane != (2, 1, 3, 0)[actor % 4]:
            raise ValueError("Incorrect service lane")
        committed = hops[-1][2]
        until_commit = committed - start
        after = observed - committed
        if (until_commit + after) // 1000 != elapsed:
            raise ValueError("Receipt duration differs from command trace")
        by_lane[LANES[lane]].append(until_commit)
        commands.append(
            {
                "id": op,
                "lane": LANES[lane],
                "admission": admitted - start,
                "outcome": until_commit,
                "afterCommit": after,
                "receipt": observed - start,
                "stepWork": sum(mid - begin for begin, mid, end in hops),
                "sqliteCommit": sum(end - mid for begin, mid, end in hops),
                "betweenSteps": committed
                - admitted
                - sum(end - begin for begin, mid, end in hops),
            }
        )
    if times or any(len(group) != 2500 for group in by_lane.values()):
        raise ValueError("Incomplete lane coverage")
    summary = {
        key: distribution(c[key] for c in commands)
        for key in (
            "admission",
            "outcome",
            "afterCommit",
            "receipt",
            "stepWork",
            "sqliteCommit",
            "betweenSteps",
        )
    }
    summary["lanes"] = {lane: distribution(values) for lane, values in by_lane.items()}
    summary["slowestReceipt_ns"] = max(commands, key=lambda c: c["receipt"])
    summary["slowestOutcome_ns"] = max(commands, key=lambda c: c["outcome"])
    return summary


def writer_summary(data):
    """Check the isolated WAL fixture from its ordered raw readings."""
    rows = data["samples"]
    threshold = data["threshold"]
    final = {"heat": False, "room": 19, "target": 15 + 2047 % 14}
    digest = hashlib.sha256(
        json.dumps(final, sort_keys=True, separators=(",", ":")).encode()
    ).hexdigest()
    if (
        data["mode"] != "wal"
        or data["sync"] != [2, 2]
        or type(threshold) is not int
        or threshold <= 0
        or len(rows) != 10240
        or data["paired"] != 2048
        or data["commands"] != 2048
        or data["digest"] != digest
        or data["replay"]
        != {"revision": 2048, "state": final, "digest": digest, "effects": 0}
    ):
        raise ValueError("Writer fixture count, durability or replay mismatch")
    ordinary, with_checkpoint, checkpoints = [], [], []
    previous = [0, 0]
    pages = 0
    longest = None
    for index, (revision, phase, begin, wal, end) in enumerate(rows):
        if (
            type(revision) is not int
            or type(phase) is not int
            or divmod(index, 5) != (revision, phase)
        ):
            raise ValueError("Missing transaction or incorrect phase")
        count = wal["pages"]
        if type(count) is not int or count <= pages:
            raise ValueError("Missing or reordered WAL frames")
        cp = wal["checkpoint"]
        if (count >= threshold) != (cp is not None):
            raise ValueError("Checkpoint at wrong page count")
        pages = 0 if cp is not None else count
        stamps = [begin, wal["hook"]]
        if cp is not None:
            if cp["log"] != count or cp["copied"] != count:
                raise ValueError("Incomplete checkpoint")
            stamps.extend([cp["begin"], cp["end"]])
        for mark in [*stamps, end]:
            if len(mark) != 2 or any(
                type(x) is not int or x < y for x, y in zip(mark, previous, strict=True)
            ):
                raise ValueError("Writer clocks out of order")
            previous = mark

        def duration(a, b):
            return [b[0] - a[0], b[1] - a[1]]

        wall, cpu = duration(begin, end)
        if cp is not None:
            checkpoints.append(duration(cp["begin"], cp["end"]))
            with_checkpoint.append([wall, cpu])
        else:
            ordinary.append([wall, cpu])
        if longest is None or wall > longest["wall_ns"]:
            longest = {
                "row": index,
                "wall_ns": wall,
                "thread_ns": cpu,
                "checkpoint_ns": checkpoints[-1][0] if cp is not None else 0,
            }

    def describe(pairs):
        if not pairs:
            raise ValueError("Missing checkpoint comparison")
        return {
            label: distribution(pair[k] for pair in pairs)
            for k, label in enumerate(("wall", "threadCPU"))
        }

    return {
        "fixture": "Separate single writer with a measured passive checkpoint hook",
        "sqlite": data["sqlite"],
        "threshold": threshold,
        "ordinary": describe(ordinary),
        "includingCheckpoint": describe(with_checkpoint),
        "checkpointOnly": describe(checkpoints),
        "longestCall": longest,
    }


def main():
    stamp = dt.datetime.now(dt.UTC)
    dest = ROOT / "assess/evidence" / ("host-" + stamp.strftime("%Y%m%dT%H%M%S%fZ"))
    dest.mkdir()
    trace = dest / "load.json"
    cmd = [
        "cargo",
        "test",
        "--release",
        "--locked",
        "--offline",
        "--",
        "--nocapture",
        "--test-threads=1",
    ]
    env = {
        **os.environ,
        "STUDIO_LOAD_TRACE": str(trace),
        "CARGO_PROFILE_RELEASE_STRIP": "none",
    }
    rev = subprocess.check_output(
        ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True
    ).strip()
    before = source()
    p = subprocess.run(
        cmd,
        check=False,
        cwd=STUDIO,
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    raw = dest / "cargo.txt"
    raw.write_text(p.stdout)
    assert before == source()
    results = {}
    expected = [
        "quota_count",
        "notes_fields",
        "notes_pin",
        "notes_guard",
        "chord_target",
        "chord_repeat",
        "chord_guard",
        "annotation_target",
        "annotation_copy",
        "annotation_guard",
        "setnote_target",
        "setnote_repair",
        "setnote_guard",
        "mail_format",
        "sealed_actor",
        "sealed_guard",
        "sealed_restart",
        "gignote_target",
        "gignote_guard",
        "gignote_undo",
        "section_order",
        "section_repeat",
        "section_guard",
        "metadata_patch",
        "metadata_guard",
        "metadata_history",
        "assignment_routes",
        "assignment_guard",
        "assignment_replay",
        "directory_roles",
        "directory_venue",
        "directory_scope",
        "directory_history",
        "gig_plan",
        "gig_guard",
        "gig_replay",
        "revision_hold",
        "revision_apply",
        "quota_bytes",
        "quota_reserve",
        "quota_stage",
        "quota_notice",
        "checkpoint_abba",
        "checkpoint_reader",
        "checkpoint_kill",
        "paired_load",
        "paired_wait",
        "feed_commit",
        "retry_busy",
        "retry_budget",
        "retry_expiry",
        "feed_crash",
        "feed_order",
        "feed_guard",
        "feed_replay",
        "snapshot_count",
        "snapshot_age",
        "snapshot_tail",
        "snapshot_refusal",
        "snapshot_atomic",
        "writer_profile",
        "mixed_controls",
        "expiry_boundary",
        "expiry_restart",
        "expiry_wait",
        "poison",
        "fault",
        "history",
        "pinned_change",
        "reject_change",
        "logic_state",
        "logic_rollback",
        "logic_interrupt",
        "logic_paths",
        "logic_guards",
        "logic_journal",
        "undo_draft",
        "undo_guard",
        "undo_fields",
        "atomic",
        "authority",
        "load",
        "replay",
        "lanes",
        "domain",
        "scenes",
        "receipt_binding",
        "condition",
        "assertions",
    ]
    for case in expected:
        status = re.search(
            r"^test tests::" + case + r" \.\.\. (?:(?!^test ).)*?^(ok|FAILED)$",
            p.stdout,
            re.MULTILINE | re.DOTALL,
        )
        single = re.search(
            r"^test tests::" + case + r" \.\.\. (ok|FAILED)$", p.stdout, re.MULTILINE
        )
        if single or status:
            results[case] = int((single or status)[1] == "ok")
    diagnostics = {}
    delivery = {}
    metrics = (
        "pairedCommit",
        "pairedOrder",
        "pairedDuplicates",
        "pairedTimes",
        "pairedWait",
        "pairedSteps",
        "pairedTimeline",
        "pairedWindows",
    )
    expected.extend(metrics)
    results.update(dict.fromkeys(metrics, 0))
    try:
        if results.get("paired_load") == 1:
            raw_paired = json.loads((dest / "paired.json").read_bytes())
            delivery = paired.mixed(raw_paired, distribution)
            results.update(
                pairedCommit=int(delivery["outcome"]["p95_us"] <= 150_000),
                pairedOrder=int(delivery["receipts"] == 10_000),
                pairedDuplicates=int(delivery["duplicates"] == 1000),
                pairedTimes=int(delivery["endToEnd"]["count"] == 10_000),
            )
            delivery["turns"] = turns = paired_steps.analyze(
                raw_paired,
                json.loads((dest / "paired-steps.json").read_bytes()),
                delivery,
            )
            results.update(
                pairedSteps=int(turns["steps"] == 40_000),
                pairedTimeline=int(
                    turns["batches"] == 1300 and turns["intervals"] == 198700
                ),
                pairedWindows=int(
                    sum(w["late"][1] for w in turns["windows"])
                    == delivery["endToEnd"]["above150ms"]
                ),
            )
        if results.get("paired_wait") == 1:
            delivery["heldRoute"] = paired.held_route(
                json.loads((dest / "paused-route.json").read_bytes())
            )
            results["pairedWait"] = 1
    except (ValueError, TypeError, KeyError, OSError) as error:
        print("Paired delivery evidence unavailable", error)
    checkpoint_stats = {}
    metrics = (
        "checkpointComparison",
        "checkpointCopy",
        "checkpointPressure",
        "checkpointKill",
    )
    expected.extend(metrics)
    results.update(dict.fromkeys(metrics, 0))
    for case in ("abba", "reader", "kill"):
        if results.get("checkpoint_" + case) != 1:
            continue
        try:
            record = json.loads((dest / f"checkpoint-{case}.json").read_bytes())
            if case == "abba":
                checkpoint_stats["runs"] = checkpoint.compare(record, distribution)
                results.update(checkpointComparison=1, checkpointCopy=1)
            else:
                checkpoint_stats[case] = checkpoint.pressure(record, case == "kill")
                results[
                    "checkpointKill" if case == "kill" else "checkpointPressure"
                ] = 1
        except (ValueError, TypeError, KeyError, OSError, IndexError) as error:
            print(f"Checkpoint evidence unavailable for {case}", error)
    expected.extend(("writerClock", "writerWal"))
    results.update(writerClock=0, writerWal=0)
    writer = {}
    try:
        writer = writer_summary(json.loads((dest / "writer.json").read_text()))
    except (ValueError, TypeError, KeyError, OSError) as error:
        print("Writer readings unavailable", error)
    else:
        results.update(writerClock=1, writerWal=1)
    expected.extend(TIMING_CASES)
    results.update(dict.fromkeys(TIMING_CASES, 0))
    if trace.is_file():
        records = json.loads(trace.read_text())
        times = sorted(row[-1] for row in records)
        results["load"] = int(
            results.get("load") == 1
            and len(records) == 10000
            and len({x[2] for x in records}) == 10000
            and len({x[0] for x in records}) == 100
            and times[9499] <= 150000
        )
        try:
            diagnostics = latency(
                records, json.loads((dest / "timing.json").read_text())
            )
        except (ValueError, TypeError, KeyError, OSError) as error:
            print("Timing evidence unavailable", error)
        else:
            results.update(
                commitTiming=int(diagnostics["outcome"]["p95_us"] <= 150_000),
                batchTiming=1,
                laneTiming=1,
            )
    else:
        times = []
    mixed = {}
    expected.extend(("mixedClocks", "mixedCheckpoint", "mixedControls"))
    results.update(mixedClocks=0, mixedCheckpoint=0, mixedControls=0)
    try:
        if results.get("batchTiming") == 1:
            mixed = mixed_writer.check(
                json.loads((dest / "mixed-writer.json").read_bytes()),
                json.loads((dest / "timing.json").read_bytes()),
            )
            results.update(mixedClocks=1, mixedCheckpoint=1)
        if results.get("mixed_controls") == 1:
            mixed["controls"] = mixed_writer.controls(
                json.loads((dest / "mixed-controls.json").read_bytes())
            )
            results["mixedControls"] = 1
    except (ValueError, TypeError, KeyError, OSError) as error:
        print("Mixed writer evidence unavailable", error)
    files = list(dest.glob("*"))
    report = {
        "commit": rev,
        "fingerprint": before,
        "started": stamp.isoformat(),
        "verified": dt.datetime.now(dt.UTC).isoformat(),
        "host": platform.platform(),
        "class": "macOS synthetic control",
        "writer": writer,
        "mixedWriter": mixed,
        "paired": delivery,
        "checkpointing": checkpoint_stats,
        "command": "python3.12 -B assess/host.py",
        "results": results,
        "exit": p.returncode,
        "artifacts": [str(f.relative_to(ROOT)) for f in files],
        "digest": fingerprint(files),
        "cases": [
            {
                "id": case,
                "actual": value,
                "threshold": 1,
                "result": "pass" if value else "fail",
            }
            for case, value in results.items()
        ],
    }
    if len(times) == 10000:
        report["timing"] = diagnostics
        report["load"] = {
            "count": len(times),
            "actors": 100,
            "p50_us": times[4999],
            "p95_us": times[9499],
            "max_us": times[-1],
            "p95_limit_us": 150000,
        }
    (dest / "report.json").write_text(json.dumps(report, indent=2) + "\n")
    print(dest, results, report.get("load"))
    if p.returncode or set(results) != set(expected) or not all(results.values()):
        print(p.stdout[-1300:])
        raise SystemExit(1)


if __name__ == "__main__":
    main()
