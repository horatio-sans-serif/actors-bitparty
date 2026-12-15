"""Execute the local conformance fixture. Keep the observed raw results by source hash."""

import datetime as dt
import hashlib
import json
import os
import platform
import re
import subprocess
from pathlib import Path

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
            ROOT / "examples/bandplan/editor.py",
        ]
    )


def native_source():
    folder = ROOT / "native"
    return fingerprint(
        [
            folder / "project.yml",
            *folder.glob("*.py"),
            *folder.rglob("*.swift"),
            ROOT / "assess/host.py",
            ROOT / "assess/rig.py",
        ]
    )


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
        "poison",
        "fault",
        "history",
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
            r"^test tests::" + case + r" \.\.\. .*?^(ok|FAILED)$",
            p.stdout,
            re.MULTILINE | re.DOTALL,
        )
        single = re.search(
            r"^test tests::" + case + r" \.\.\. (ok|FAILED)$", p.stdout, re.MULTILINE
        )
        if single or status:
            results[case] = int((single or status)[1] == "ok")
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
    else:
        times = []
    files = list(dest.glob("*"))
    report = {
        "commit": rev,
        "fingerprint": before,
        "started": stamp.isoformat(),
        "verified": dt.datetime.now(dt.UTC).isoformat(),
        "host": platform.platform(),
        "class": "macOS synthetic control",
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
