"""Join the stock WAL counters to the exact timed calls in the mixed R2 run."""


def numbers(*values):
    if any(type(v) is not int or v < 0 for v in values):
        raise ValueError("Expected nonnegative integer clocks and counters")


def controls(rows):
    wall = cpu = 0
    result = {}
    for label, row in zip(("sleep", "busy"), rows, strict=True):
        name, start, end, a, b = row
        numbers(start, end, a, b)
        if name != label or not (wall <= start < end and cpu <= a <= b):
            raise ValueError("Invalid control clocks")
        elapsed, used = end - start, b - a
        if (elapsed - used if label == "sleep" else used) < 20_000_000:
            raise ValueError("Missing controlled delay")
        result[label] = {"wallNs": elapsed, "cpuNs": used}
        wall, cpu = end, b
    return result


def frames(pair):
    pages, copied = pair
    numbers(pages, copied)
    if copied != (pages if pages >= 1000 else 0):
        raise ValueError("Unexpected checkpoint coverage")
    return 0 if copied else pages


def summarize(items):
    if not items:
        raise ValueError("Missing WAL population")

    def stats(field):
        times = sorted(item[field] for item in items)
        return {"p95": times[(len(times) * 95 + 99) // 100 - 1], "maximum": times[-1]}

    return {
        "count": len(items),
        "wallNs": stats("wallNs"),
        "cpuNs": stats("cpuNs"),
        "above150ms": sum(item["wallNs"] > 150_000_000 for item in items),
    }


def check(data, timing, expected=10_000):
    # host.latency has already verified the order of each operation's steps.
    if (
        tuple(map(int, data["sqlite"].split("."))) < (3, 51, 0)
        or data["settings"] != [["wal", 2, 1000]] * 2
    ):
        raise ValueError("Unsupported SQLite version or changed journal settings")
    if len(timing) != expected or len(data["writes"]) != 5 * expected:
        raise ValueError("Incomplete write trace")
    operations = {}
    for index, (op, _, start, admitted, steps, _) in enumerate(timing, 1):
        if len(steps) != 4 or op in operations:
            raise ValueError("Missing step or repeated operation")
        operations[op] = (index, start, admitted, steps)
    previous = frames(data["initial"])
    wall = cpu = 0
    phases = dict.fromkeys(operations, 0)
    calls = []
    for op, phase, start, end, a, b, pages, copied, sampled in data["writes"]:
        numbers(phase, start, end, a, b, sampled)
        if (
            phase > 4
            or phases.get(op) != phase
            or not (wall <= start < end <= sampled and cpu <= a <= b)
        ):
            raise ValueError("Missing operation, repeated phase or nonmonotone clock")
        index, submitted, admitted, steps = operations[op]
        if phase == 0:
            if start < submitted or sampled > admitted:
                raise ValueError("Admission commit outside submit")
        elif [start, end] != steps[phase - 1][1:]:
            raise ValueError("Delivery time differs from timing.json")
        after = frames((pages, copied))
        if pages <= previous:
            raise ValueError("WAL failed to advance between consecutive commits")
        previous = after
        phases[op] += 1
        calls.append(
            {
                "command": index,
                "phase": phase,
                "wallNs": end - start,
                "cpuNs": b - a,
                "log": pages,
                "copied": copied,
                "checkpoint": bool(copied),
                "observerNs": sampled - end,
            }
        )
        wall, cpu = sampled, b
    return {
        "ordinary": summarize([x for x in calls if not x["checkpoint"]]),
        "copied": summarize([x for x in calls if x["checkpoint"]]),
        "longestStep": max((x for x in calls if x["phase"]), key=lambda x: x["wallNs"]),
        "longestAdmission": max(
            (x for x in calls if not x["phase"]), key=lambda x: x["wallNs"]
        ),
        "observationNs": sum(x["observerNs"] for x in calls),
        "maxObservationNs": max(x["observerNs"] for x in calls),
    }
