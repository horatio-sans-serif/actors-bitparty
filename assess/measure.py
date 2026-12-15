"""Measure the archived baseline separately from the current implementation."""

import json
import re
from pathlib import Path

from host import ROOT, fingerprint, native_source, source, ui_source
from test_rig import measure

base = Path(__file__).resolve().parent
logs = base / "evidence/f35cb7f"


def read(name):
    return (logs / f"{name}.txt").read_text()


def tests(name):
    output = read(name)
    if "test result: FAILED" in output:
        return 0
    return sum(
        map(
            int,
            re.findall(r"test result: ok\. (\d+) passed; 0 failed; 0 ignored;", output),
        )
    )


refs = read("machine").splitlines()[-3:]
metrics = {
    "all": tests("all") + tests("example-tests"),
    "minimal": tests("minimal"),
    "branch": int(
        refs
        == [
            "bandplan/two-song-proof",
            "f35cb7f60e19900121e6e6da6a347be7028981d5",
            "2bf32bfe2bf2bce3f048792c62e7fb0798ebc960",
        ]
    ),
    "examples": sum(
        expected in read(id)
        for id, expected in [
            ("ping_pong", "delivered 6 messages"),
            ("broadcast", "recipients: 2"),
            ("supervisor", "worker restarted once and is still registered"),
            ("bandplan", "2 delivery attempts, 1 committed receiver effect"),
        ]
    ),
    "webkit": int(
        "WebKit passed: edit, pinned chart, restart, stale and valid Advance."
        in read("webkit")
        and "2 attempts, 1 effect." in read("webkit")
    ),
}
for report in sorted((base / "evidence").glob("host-*/report.json"), reverse=True):
    result = json.loads(report.read_text())
    if result["fingerprint"] == source():
        if fingerprint([ROOT / f for f in result["artifacts"]]) == result["digest"]:
            metrics.update(result["results"])
        break
for report in sorted((base / "evidence").glob("ui-*/report.json"), reverse=True):
    result = json.loads(report.read_text())
    if result["fingerprint"] == source() and result["ui"] == ui_source():
        if (
            result["completed"]
            and fingerprint([ROOT / f for f in result["artifacts"]]) == result["digest"]
        ):
            metrics.update(result["results"])
        break
for report in sorted((base / "evidence").glob("native-*/report.json"), reverse=True):
    result = json.loads(report.read_text())
    if (
        result["fingerprint"] == source()
        and result["native"] == native_source()
        and result.get("ui") == ui_source()
    ):
        if (
            result["completed"]
            and fingerprint([ROOT / f for f in result["artifacts"]]) == result["digest"]
        ):
            metrics.update(result["results"])
        break
metrics.update(measure())
print(json.dumps(metrics))
