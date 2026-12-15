"""Independently reconstruct the committed states and audit both SQLite clocks."""

from bisect import bisect_right
from itertools import pairwise
from uuid import UUID

from paired import check, digest

COUNT = 2048


def operation(i):
    return str(UUID(int=0x60000 + i))


def replay(n):
    target = 15 + (n - 1) % 14
    state = {"room": 19, "target": target, "heat": target > 19}
    return {"state": state, "revision": n, "effects": 0, "digest": digest(state)}


def receipt(i):
    c = {
        "scope_id": "home",
        "target_actor_id": "room",
        "action": "SetTarget",
        "payload": {"degrees": 15 + i % 14},
        "operation_id": operation(i),
        "exchange_id": "home.exchange",
        "expected_revision": i,
        "graph_revision": 1,
        "authority_epoch": 1,
        "schema_version": 1,
    }
    return {
        "scope": "home",
        "target": "room",
        "status": "committed",
        "phase": "committed",
        "error": None,
        "input": digest(c),
        "digest": replay(i + 1)["digest"],
        "revision": i + 1,
        "operation_id": operation(i),
    }


def clocks(stamps):
    prev = [0, 0]
    for s in stamps:
        check(
            len(s) == 2 and all(type(t) is int and t >= p for t, p in zip(s, prev)),
            "Out-of-order clock",
        )
        prev = s


def copies(rows, count):
    check(rows and rows[-1][0] == count * 5, "Missing final checkpoint")
    ticket = 0
    clocks(point for row in rows for point in row[1:3])
    for i, begin, end, busy, frames, written in rows:
        check(
            all(type(n) is int for n in (i, busy, frames, written))
            and 0 < i <= count * 5
            and i >= ticket
            and begin[0] < end[0],
            "Invalid checkpoint interval",
        )
        check(
            busy in (0, 1)
            and (0 <= written <= frames or (busy == 1 and frames == written == -1)),
            "Invalid frame count",
        )
        ticket = i
    check(busy == 0 and frames == written and frames > 0, "Outstanding writes")


def run_summary(r, separate, expected, distribution):
    rows, work, pauses, end = r["readings"], r["copies"], r["pauses"], r["completed"]
    check(
        r["separate"] is separate
        and r["journal"] == "wal"
        and r["sync"] == [2, 2]
        and r["worker"] == (2 if separate else None)
        and r["threshold"] == 1000,
        "Changed SQLite settings or experiment order",
    )
    check(
        r["outcomes"] == expected and r["replay"] == replay(COUNT),
        "Command or projection mismatch",
    )
    check(
        len(rows) == COUNT and all(len(row) == 6 for row in rows), "Missing transaction"
    )
    clocks(point for row in [*rows, [end]] for point in row)
    starts = [row[0][0] for row in rows]
    finishes = [row[-1][0] for row in rows]
    times = [b - a for a, b in zip(starts, finishes)]
    check(
        min(times) > 0
        and pauses == sorted(set(pauses))
        and all(type(p) is int and 0 <= p < COUNT for p in pauses),
        "Invalid edit or pause",
    )
    result = {
        "separate": separate,
        "elapsed_us": (end[0] - starts[0]) / 1000,
        "pauses": len(pauses),
        "outcome": distribution(times),
        "transactions": distribution(
            b[0] - a[0] for row in rows for a, b in pairwise(row)
        ),
    }
    if not separate:
        check(work == [] and pauses == [], "Unexpected separate worker")
        return result
    copies(work, COUNT)
    overlaps = 0
    for ticket, begin, finish, busy, frames, written in work:
        cmd, step = divmod(ticket - 1, 5)
        check(
            rows[cmd][step][0] <= begin[0] < finish[0] <= end[0],
            "Copy outside run or before write",
        )
        # Omit waits on the harness fence. Count only useful copies that
        # intersect an actual foreground edit, excluding idle gaps.
        index = bisect_right(finishes, begin[0])
        if (
            index < COUNT
            and starts[index] < finish[0]
            and index not in pauses
            and busy == 0
            and written > 0
        ):
            overlaps += 1
    check(overlaps > 0 and work[-1][1][0] >= finishes[-1], "No overlap or final fence")
    result.update(
        overlaps=overlaps,
        copyWall=distribution(row[2][0] - row[1][0] for row in work),
        copyCpu=distribution(row[2][1] - row[1][1] for row in work),
    )
    return result


def compare(data, distribution):
    expected = digest([[operation(i), replay(i + 1)["digest"]] for i in range(COUNT)])
    order = (False, True, True, False)
    check(data["sqlite"] and len(data["runs"]) == 4, "Missing trial")
    return [
        run_summary(r, mode, expected, distribution)
        for r, mode in zip(data["runs"], order)
    ]


def pressure(data, killed):
    n, frames, ps = data["count"], data["frames"], data["pageBytes"]
    check(
        data["journal"] == "wal"
        and data["writer"] == data["worker"] == 2
        and data["threshold"] == 2000
        and data["pending"] == data["pinned"] == 0,
        "Invalid pinned reader",
    )
    check(
        type(n) is int
        and 1 <= n < 500
        and len(frames) == n
        and all(type(i) is int and i > 0 for i in frames)
        and all(a < b and a < 2000 for a, b in pairwise(frames))
        and 2000 <= frames[-1] <= 2500,
        "Unexpected admission boundary",
    )
    check(
        type(ps) is int
        and 512 <= ps <= 65536
        and ps & (ps - 1) == 0
        and data["bytes"] == [32 + (ps + 24) * frames[-1]] * 2,
        "WAL changed while held",
    )
    check(
        data["admitted"] == [receipt(i) for i in range(n)]
        and data["resumed"] == receipt(n),
        "Lost, duplicated or corrupted receipt",
    )
    check(
        data["rejections"]
        == [{"status": "rejected", "error": "QueueFull", "operation_id": operation(n)}]
        * 16,
        "Refused different request",
    )
    if killed:
        check(
            data["signal"] == 9
            and data["mainOnly"] == 0
            and data["recovered"] == data["admitted"]
            and data["replay"] == replay(n)
            and data["after"] == replay(n + 1),
            "Recovery was not from the WAL",
        )
    else:
        work = data["checkpoints"]
        copies(work, n + 1)
        covered = [
            (busy, log, written) for i, _, _, busy, log, written in work if i == n * 5
        ]
        check(
            covered
            and (0, frames[-1], 0) in covered[:-1]
            and covered[-1] == (0, frames[-1], frames[-1]),
            "No pinned backlog or catch-up",
        )
        check(
            0 < data["reset"] < 2000
            and work[-1][4] == data["reset"]
            and data["replay"] == replay(n + 1),
            "Log did not reset or retry diverged",
        )
    return {
        "committed": n,
        "frames": frames[-1],
        "walBytes": data["bytes"][0],
        "refused": len(data["rejections"]),
        "resumed": data["resumed"]["revision"],
    }
