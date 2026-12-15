"""Check a paired run against both the test driver's order and the reopened journal."""

from collections import Counter
from itertools import groupby

from paired import check

PHASES = ("edge.inbox", "edge.outbox", "target.inbox", "committed")
LIMIT = 150_000_000


def batch_intervals(batch, steps, cursor, delivered, prior):
    # The first mark has no preceding interval in this batch. Do not charge
    # work between batches to an unrelated operation.
    size = len(batch)
    check(size > 0 and len(steps) == 4 * size, "Incorrect actor step count")
    by_id = {row[2]: row for row in batch}
    check(len(by_id) == size, "Duplicate operation")
    spans = []
    last = batch[0][4][0]
    best = None

    def mark(ts, kind, actor, where=None, phase=None):
        nonlocal best, last
        check(type(ts) is int and ts >= last, "Invalid paired step order")
        ns = ts - last
        if best is None or ns > best["end"] - best["start"]:
            best = {
                "segment": kind,
                "actor": actor,
                "cursor": where,
                "phase": phase,
                "start": last,
                "end": ts,
            }
        spans.append((kind, ns))
        last = ts

    check(type(last) is int and last >= prior, "Overlapping paired batches")
    for i, row in enumerate(batch):
        t = row[4]
        check(len(t) == 9 and all(type(v) is int for v in t), "Invalid delivery marks")
        if i:
            mark(t[0], "betweenAdmissions", row[0])
        mark(t[1], "admit", row[0])

    cursor += size  # one outbox row per successful admission
    seen = Counter()
    for step in steps:
        where, op, phase, start, committing, finished = step
        cursor += 1
        check(
            type(where) is int and where == cursor and op in by_id,
            "Unmatched trace cursor or operation",
        )
        row = by_id[op]
        check(seen[op] < 4 and phase == PHASES[seen[op]], "Missing or reordered hop")
        seen[op] += 1
        for ts, kind in (
            (start, "beforeStep"),
            (committing, "work"),
            (finished, "commit"),
        ):
            mark(ts, kind, row[0], where, phase)
        if phase == "committed":
            check(
                type(row[5]) is int and where == row[5] and finished == row[4][2],
                "Wrong event or finish",
            )
    check(len(seen) == size and set(seen.values()) == {4}, "Incomplete operation")
    for row in batch:
        mark(row[4][3], "read", row[0])
    for row in sorted(batch, key=lambda r: r[8]):
        delivered += 1
        check(type(row[8]) is int and row[8] == delivered, "Delivery order")
        for k, kind in enumerate(
            ("dispatch", "reserve", "claim", "receive", "confirm"), 4
        ):
            mark(row[4][k], kind, row[0])
    check(
        len(spans) == 20 * size - 1
        and sum(ns for _, ns in spans) == last - batch[0][4][0],
        "Incomplete partition",
    )
    late = []
    covered = []
    for point in (2, 8):
        waits = [r[4] for r in batch if r[4][point] - r[4][0] > LIMIT]
        late.append(len(waits))
        covered.append(
            sum(t[0] <= best["start"] and t[point] >= best["end"] for t in waits)
        )
    best.update(
        revision=batch[0][1], firstActor=batch[0][0], late=late, covered=covered
    )
    return best, spans


def analyze(raw, trace, stats):
    """Called only after paired.mixed validated the complete 100 by 100 fixture."""
    check(
        trace["schema"] == "paired-steps/1"
        and trace["unit"] == "ns"
        and trace["recipient"] == raw["recipient"]
        and len(trace["steps"]) == 40_000,
        "Wrong paired step capture",
    )
    winners = []
    offset = prior = count = 0
    totals = Counter()
    for _, group in groupby(raw["rows"], lambda r: (r[1], r[0] // 8)):
        batch = list(group)
        top, parts = batch_intervals(
            batch,
            trace["steps"][offset * 4 : (offset + len(batch)) * 4],
            offset * 5,
            offset,
            prior,
        )
        offset += len(batch)
        prior = max(r[4][-1] for r in batch)
        count += len(parts)
        for tag, ns in parts:
            totals[tag] += ns
        winners.append(top)
    check(
        offset == 10000 and len(winners) == 1300 and count == 198700,
        "Incorrect timeline length",
    )
    late = [sum(w["late"][i] for w in winners) for i in (0, 1)]
    check(
        late == [stats[k]["above150ms"] for k in ("outcome", "endToEnd")],
        "Wrong late totals",
    )
    return {
        "steps": len(trace["steps"]),
        "intervals": count,
        "batches": len(winners),
        "bySegment_ns": dict(totals),
        "elapsed_ns": sum(totals.values()),
        "late": late,
        "covered": [sum(w["covered"][i] for w in winners) for i in (0, 1)],
        "longest": max(winners, key=lambda w: w["end"] - w["start"]),
        "windows": [w for w in winners if w["late"][1]],
    }
