"""Independent cross-check on cfcced2. Execute from the proof checkout."""

import datetime as dt
import json
import subprocess
from pathlib import Path
from zoneinfo import ZoneInfo

fixtures = json.loads(
    Path("assess/evidence/ui-20261215T074748866917Z/gig.json").read_bytes()
)["final"]["venues"]
inputs = []
truth = []
for v in fixtures:
    z = ZoneInfo(v["zone"])
    for year in (2026, 2027, 2028):
        d = dt.date(year, 1, 1)
        while d.year == year:
            begin = dt.datetime.combine(d, dt.time(0, 0))
            change = (
                begin.replace(tzinfo=z).utcoffset()
                != (begin + dt.timedelta(days=1)).replace(tzinfo=z).utcoffset()
            )
            for minute in range(0, 360, 5) if change else [0, 675, 1439]:
                t = begin + dt.timedelta(minutes=minute)
                inputs.append([t.isoformat(timespec="minutes"), v["zone"]])
                truth.append(
                    sorted(
                        {
                            int(c.timestamp()) * 1000
                            for fold in (0, 1)
                            if (c := t.replace(fold=fold, tzinfo=z))
                            .astimezone(dt.UTC)
                            .astimezone(z)
                            .replace(tzinfo=None)
                            == t
                        }
                    )
                )
            d += dt.timedelta(days=1)
script = (
    Path("studio/web/gig.js").read_text()
    + """
import { readFileSync } from 'node:fs';
const inputs=JSON.parse(readFileSync(0,'utf8'));
console.log(JSON.stringify(inputs.map(([time,zone])=>instants(time,zone))));
"""
)
result = json.loads(
    subprocess.check_output(
        ["node", "--input-type=module", "-e", script], input=json.dumps(inputs).encode()
    )
)
print(
    "samples",
    len(inputs),
    "invalid",
    truth.count([]),
    "doubles",
    sum(len(row) == 2 for row in truth),
    "differences",
    sum(a != b for a, b in zip(result, truth, strict=True)),
)
assert result == truth
