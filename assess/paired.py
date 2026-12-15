"""Check both durable boundaries against a separate thermostat and notice model."""

import hashlib
import json
from itertools import pairwise
from uuid import UUID


def check(value, message):
    if not value:
        raise ValueError(message)


def digest(value):
    return hashlib.sha256(
        json.dumps(value, sort_keys=True, separators=(",", ":")).encode()
    ).hexdigest()


def identity(value):
    return str(UUID(value)) == value and UUID(value).int != 0


def held_route(data):
    wait = data["wait"]
    first = str(UUID(int=1))
    delay = 200 + int(digest(["load", "room-0", first, 1])[:8], 16) % 200
    due = 2_000_000 + delay
    check(
        wait
        == {
            "reason": "Busy",
            "operation": first,
            "retry": 1,
            "observedMs": 2_000_000,
            "dueMs": due,
        }
        and data["clockMs"] == due - 1
        and data["releaseMs"] == due
        and data["before"] == 200
        and len(data["rows"]) == 202,
        "Invalid retry window",
    )
    routes = {}
    seen = set()
    for index, (scope, target, op, position, receipt, count) in enumerate(data["rows"]):
        route = (scope, target)
        actor = int(target.removeprefix("room-"))
        check(
            (
                (scope == "load" and 0 <= actor < 100)
                or (scope == "other" and actor == 0)
            )
            and target == f"room-{actor}"
            and (route == ("load", "room-0")) == (index >= 200)
            and count == 2
            and position in (1, 2)
            and position == routes.get(route, 0) + 1
            and op == str(UUID(int=actor * 2 + position))
            and identity(receipt)
            and receipt not in seen,
            "Wrong scope, order or receipt during wait",
        )
        routes[route] = position
        seen.add(receipt)
    check(len(routes) == 101 and set(routes.values()) == {2}, "Missing route")
    return {
        "deferredMs": delay,
        "routesBefore": 100,
        "receiptsBefore": 200,
        "receiptsAfter": len(seen),
    }


def notice(state, actor, rev, operation, recipient, event):
    new = state.copy()
    new["room" if rev % 2 else "target"] = 15 + (actor + rev) % 14
    new["heat"] = new["room"] < new["target"]
    changed = sorted(key for key in new if new[key] != state[key])
    return new, digest(
        {
            "schema": "ActorChanged/1",
            "scope": "load",
            "actor": f"room-{actor}",
            "operation": operation,
            "epoch": 1,
            "graph": 1,
            "event": event,
            "ordinal": rev + 1,
            "revision": rev + 1,
            "recipient": recipient,
            "changed": changed,
        }
    )


def mixed(data, distribution):
    rows = data["rows"]
    recipient = data["recipient"]
    check(len(rows) == 10_000 and identity(recipient), "Wrong workload or recipient")
    check(
        data["counters"] == sorted(["load", f"room-{i}", 100] for i in range(100)),
        "Missing or repeated recipient effect",
    )
    states = [{"room": 19, "target": 21, "heat": True} for _ in range(100)]
    retries = []
    seen = set()
    receipts = set()
    events = set()
    samples = []
    lanes = ("emergency", "stage", "interactive", "background")
    batches = []
    for index, row in enumerate(rows):
        (
            actor,
            rev,
            op,
            lane,
            times,
            cursor,
            state_hash,
            position,
            sequence,
            attempts,
            pin,
            receipt,
            stamp,
        ) = row
        check(
            (rev, actor) == divmod(index, 100)
            and lane == (2, 1, 3, 0)[actor % 4]
            and type(lane) is int
            and position == rev + 1
            and attempts == 1
            and identity(op)
            and op not in seen
            and identity(receipt)
            and receipt not in receipts
            and type(cursor) is int
            and 1 <= cursor <= 50_000
            and cursor not in events,
            "Wrong actor, lane, event, order or duplicate",
        )
        if rev % 10 == 0:
            retries.append(op)
        seen.add(op)
        receipts.add(receipt)
        events.add(cursor)
        state, expected = notice(states[actor], actor, rev, op, recipient, cursor)
        check(
            digest(state) == state_hash
            and expected == pin
            and digest([recipient, pin, receipt]) == stamp,
            "Mismatched actor state, notice or acknowledgement",
        )
        states[actor] = state
        check(
            len(times) == 9
            and all(type(t) is int and t >= 0 for t in times)
            and sorted(times) == times,
            "Invalid delivery timestamps",
        )
        begin, admitted, commit, read, entered, writing, claimed, received, ack = times
        if actor % 8 == 0:
            batches.append([])
        batches[-1].append((times, cursor, sequence))
        samples.append(
            {
                "id": op,
                "lane": lanes[lane],
                "admission": admitted - begin,
                "outcome": commit - begin,
                "read": read - begin,
                "queued": entered - commit,
                "reservation": writing - entered,
                "claim": claimed - writing,
                "receiver": received - claimed,
                "ack": ack - received,
                "dispatch": ack - entered,
                "afterCommit": ack - commit,
                "endToEnd": ack - begin,
            }
        )
    check(
        data["duplicates"] == retries and len(retries) == 1000,
        "Incomplete retry comparison",
    )
    last = 0
    delivered = 0
    for batch in batches:
        check(
            batch[0][0][0] >= last
            and all(a[0][1] <= b[0][0] for a, b in pairwise(batch))
            and max(row[0][1] for row in batch) <= min(row[0][2] for row in batch)
            and max(row[0][2] for row in batch) <= min(row[0][3] for row in batch),
            "Overlapping batches or early read",
        )
        last = max(row[0][3] for row in batch)
        ordered = sorted(batch, key=lambda row: row[1])
        check(
            [t[2] for t, _, _ in ordered] == sorted(t[2] for t, _, _ in batch),
            "Event order differs from commit order",
        )
        for t, _, sequence in sorted(batch, key=lambda row: row[2]):
            delivered += 1
            check(
                sequence == delivered and t[4] >= last,
                "Out of order or overlapping receiver calls",
            )
            last = t[8]
    check(len(batches) == 1300 and last > rows[0][4][0], "Batch count")
    elapsed = last - rows[0][4][0]
    return {
        "actors": 100,
        "duplicates": len(retries),
        "batches": len(batches),
        "receipts": len(receipts),
        "elapsed_ns": elapsed,
        "commands_per_second": round(len(rows) * 1e9 / elapsed, 2),
        "byLane": {
            name: {
                k: distribution(s[k] for s in samples if s["lane"] == name)
                for k in ("outcome", "endToEnd")
            }
            for name in lanes
        },
        "slowest_ns": max(samples, key=lambda row: row["endToEnd"]),
        **{
            k: distribution(s[k] for s in samples)
            for k in samples[0]
            if k not in {"id", "lane"}
        },
    }
