"""Recompute local selection timing from a completed Mac follow trace, in integer ns."""

import hashlib
import json

ROLES = ("guitar", "vocal", "mixer")


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def stamp(value):
    require(type(value) is int and value > 0, "invalid timestamp or identifier")
    return value


def distribution(values):
    require(len(values) == 100, "incomplete rehearsal")
    ordered = sorted(values)
    return {"p50": ordered[49], "p95": ordered[94], "max": ordered[99]}


def measure(bundle, trace):
    digest = hashlib.sha256(bundle["body"].encode()).hexdigest()
    require(digest == bundle["manifest"], "show digest")
    show = json.loads(bundle["body"])
    slots = [r["id"] for r in show["rows"]]
    require(len(slots) == len(set(slots)) == 3, "expected three distinct occurrences")
    epoch, revision = stamp(show["epoch"]), stamp(show["revision"])
    expected = ["ready", "clock"] + ["cue"] * 100 + ["clock"]
    require([r["step"] for r in trace[:103]] == expected, "missing cue or clock check")
    require(
        not any(r["step"] in expected for r in trace[103:]), "extra cue or clock check"
    )
    ready = trace[0]["reports"]
    require(set(ready) == set(ROLES), "incomplete warm-up")
    ids = {role: stamp(ready[role]["pid"]) for role in ROLES}
    require(len(set(ids.values())) == 3, "duplicate process")
    previous = max(stamp(r["read_ns"]) for r in ready.values())
    spans, control, observer, totals = [], [], [], []
    clock_checks = []
    for i, event in enumerate(trace[1:103]):
        step = event["step"]
        seq = min(i, 100)
        reports = event["reports"]
        require(set(reports) == set(ROLES), f"cue {seq} roles")
        start = stamp(event["start_ns"])
        require(start > previous, f"overlapping dispatch {seq}")
        begins, ends, reads = {}, {}, []
        for role, report in reports.items():
            require(
                report["action"] == step
                and report["role"] == role
                and stamp(report["pid"]) == ids[role]
                and report["manifest"] == digest
                and stamp(report["epoch"]) == epoch
                and stamp(report["revision"]) == revision
                and report["state"] == "Following Studio"
                and all(
                    type(report[k]) is int and report[k] == seq
                    for k in ("applied", "latest", "effectCue")
                )
                and report["slot"] == (slots[(seq - 1) % 3] if seq else ""),
                f"cue identity {seq} {role}",
            )
            read = stamp(report["read_ns"])
            reads.append(read)
            if step == "clock":
                require(
                    start <= stamp(report["uptime_ns"]) <= read,
                    f"uptime mismatch {role}",
                )
                clock_checks.append(read - start)
                continue
            begins[role] = stamp(report["begin_ns"])
            ends[role] = stamp(report["bound_ns"])
            require(
                start
                <= begins[role]
                <= stamp(report["selected_ns"])
                <= ends[role]
                <= read,
                f"invalid activation interval {seq} {role}",
            )
        previous = max(reads)
        if step == "clock":
            continue
        require(stamp(event["sequence"]) == seq, "cue sequence")
        collected = stamp(event["collected_ns"])
        require(
            collected >= previous
            and stamp(event["all_us"]) == (collected - start + 999) // 1000,
            "receipt time",
        )
        previous = collected
        # A change can happen anywhere inside its interval. Taking the outer
        # endpoints also covers a process that was paused during selection.
        last = max(ends.values())
        spans.append(last - min(begins.values()))
        control.append(last - start)
        observer.append(collected - last)
        totals.append(collected - start)
    result = {
        "wired": False,
        "transitions": len(control),
        "domain": "Mac monotonic uptime, prewarmed Swift models on loopback, one cue at a time",
        "clockChecks": len(clock_checks),
        "maxClockRoundTrip_ns": max(clock_checks),
        "skewUpper_ns": distribution(spans),
        "dispatchToBound_ns": distribution(control),
        "afterBinding_ns": distribution(observer),
        "dispatchToReport_ns": distribution(totals),
        "widestCue": spans.index(max(spans)) + 1,
        "slowestCue": control.index(max(control)) + 1,
    }
    result["withinSkew"] = result["skewUpper_ns"]["max"] <= 30_000_000
    result["withinLatency"] = result["dispatchToBound_ns"]["p95"] <= 150_000_000
    return result


def audit(folder, metrics):
    bundle = json.loads((folder / "show.json").read_text())
    trace = [
        json.loads(line) for line in (folder / "trace.ndjson").read_text().splitlines()
    ]
    stats = measure(bundle, trace)
    for key, aggregate in (("p95", "all_p95_us"), ("max", "all_max_us")):
        require(
            (stats["dispatchToReport_ns"][key] + 999) // 1000 == metrics[aggregate],
            aggregate,
        )
    return stats
