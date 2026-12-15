"""Build the physical-target app unsigned. Run only synthetic tests on macOS."""

import datetime as dt
import hashlib
import json
import os
import platform
import plistlib
import shutil
import subprocess
import sys
from pathlib import Path

from desktop import review
from fixture import ROOT, capture

sys.path.insert(0, str(ROOT / "assess"))
from host import fingerprint, native_source, source, ui_source

HERE = ROOT / "native"
APP = "BrunchRehearsal"
XCODE = "/Volumes/VAULT/Developer/Xcode/Xcode.app/Contents/Developer"
RUST = Path.home() / ".rustup/toolchains/stable-aarch64-apple-darwin/bin"
env = {
    **os.environ,
    "CARGO_PROFILE_RELEASE_STRIP": "none",
    "PATH": f"{RUST}:{os.environ['PATH']}",
}
if "DEVELOPER_DIR" not in env and Path(XCODE).is_dir():
    env["DEVELOPER_DIR"] = XCODE


def run(*cmd, cwd=ROOT, log=None):
    p = subprocess.run(
        cmd,
        cwd=cwd,
        env=env,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        check=False,
    )
    if log:
        log.write_text(p.stdout)
    if p.returncode:
        lines = [line for line in p.stdout.splitlines() if "error:" in line]
        print(*lines[:8], sep="\n")
        print(p.stdout[-800:])
        p.check_returncode()
    return p.stdout.strip()


def build(work, dest):
    run(
        "cargo",
        "build",
        "--locked",
        "--offline",
        "--release",
        "--manifest-path",
        "studio/Cargo.toml",
        log=dest / "rust.log",
    )
    capture(dest)
    shutil.copytree(HERE / "Stage", work / "Stage")
    shutil.copy(HERE / "project.yml", work)
    files = ["show.json", "cues.json", "trusted.json"]
    fixtures = work / "Fixtures"
    fixtures.mkdir()
    for name in files:
        shutil.copy(dest / name, fixtures)
    run("xcodegen", "generate", cwd=work)
    cmd = [
        "xcodebuild",
        "-project",
        f"{APP}.xcodeproj",
        "-scheme",
        APP,
        "-configuration",
        "Release",
        "-destination",
        "generic/platform=iOS",
        "-derivedDataPath",
        str(work.parent / "DerivedData"),
        "CODE_SIGNING_ALLOWED=NO",
        "CODE_SIGNING_REQUIRED=NO",
        "build",
    ]
    log = run(*cmd, cwd=work, log=work / "build.log")
    app = work.parent / "DerivedData/Build/Products/Release-iphoneos" / f"{APP}.app"
    info = plistlib.loads((app / "Info.plist").read_bytes())
    arch = run("xcrun", "lipo", "-archs", app / APP)
    if (
        info["UIDeviceFamily"] != [2]
        or info["DTPlatformName"] != "iphoneos"
        or arch != "arm64"
        or "** BUILD SUCCEEDED **" not in log
        or (app / "_CodeSignature").exists()
        or any((app / f).read_bytes() != (dest / f).read_bytes() for f in files)
    ):
        raise RuntimeError(
            "Wrong device, architecture, signing, resources or build state"
        )
    summary = {
        "compiler": run("xcodebuild", "-version"),
        "sdk": info["DTSDKName"],
        "arch": arch,
        "platform": info["DTPlatformName"],
        "deviceFamily": info["UIDeviceFamily"],
        "command": cmd,
        "app": str(app.relative_to(ROOT)),
        "unsigned": True,
        "embedded": files,
        "executableSha256": hashlib.sha256((app / APP).read_bytes()).hexdigest(),
        "buildNotes": [
            line
            for line in log.splitlines()
            if "warning:" in line or "BUILD SUCCEEDED" in line
        ],
    }
    (dest / "build.json").write_text(json.dumps(summary, indent=2) + "\n")
    return app


def follow(work, dest):
    probe = work / "probe"
    run(
        "xcrun",
        "--sdk",
        "macosx",
        "swiftc",
        "-parse-as-library",
        "-warnings-as-errors",
        "-O",
        work / "Stage/Show.swift",
        work / "Stage/Readiness.swift",
        work / "Stage/Media.swift",
        work / "Stage/StudioLink.swift",
        HERE / "FollowProbe.swift",
        "-o",
        probe,
        log=dest / "probe.log",
    )
    runner = os.environ.get(
        "PLAYWRIGHT_PYTHON", Path.home() / "projects/Local-Codex/.venv/bin/python"
    )
    run(
        runner,
        "-B",
        HERE / "test_follow.py",
        probe,
        dest / "follow",
        log=dest / "follow.log",
    )
    measurements = json.loads((dest / "follow/data.json").read_text())
    if measurements["deliveries"] != 300 or measurements["all_p95_us"] > 150_000:
        raise ValueError(measurements)
    return measurements


def recorder(work, dest):
    probe = work / "recorder-probe"
    run(
        "xcrun",
        "--sdk",
        "macosx",
        "swiftc",
        "-parse-as-library",
        "-warnings-as-errors",
        "-O",
        "-D",
        "SPOOL_CRASH_TESTS",
        work / "Stage/Show.swift",
        work / "Stage/Readiness.swift",
        work / "Stage/Media.swift",
        work / "Stage/StudioLink.swift",
        work / "Stage/Spool.swift",
        HERE / "SpoolCrash.swift",
        "-o",
        probe,
        log=dest / "recorder-compile.log",
    )
    log = dest / "process-recovery.ndjson"
    run(
        sys.executable,
        "-B",
        HERE / "test_spool.py",
        probe,
        log,
        log=dest / "recorder-test.log",
    )
    records = [json.loads(line) for line in log.read_text().splitlines()]
    if [r["phase"] for r in records] != [
        "save",
        "staged",
        "published",
        "confirmed",
    ] or any(
        r["remaining"]
        or r["secondOpenPending"]
        or r["bytes"] != 4320000
        or r["exit"] != -9
        for r in records
    ):
        raise ValueError("Incomplete process recovery")
    return records


def main():
    stamp = dt.datetime.now(dt.UTC)
    uid = stamp.strftime("%Y%m%dT%H%M%S%fZ")
    dest = ROOT / "assess/evidence" / ("native-" + uid)
    dest.mkdir()
    work = ROOT / "target/native-verify" / uid
    work.mkdir(parents=True)
    report = {
        "commit": run("git", "rev-parse", "HEAD"),
        "fingerprint": source(),
        "native": native_source(),
        "ui": ui_source(),
        "started": stamp.isoformat(),
        "host": platform.platform(),
        "hardware": run("sysctl", "-n", "hw.model"),
        "command": "python3.12 -B native/verify.py",
        "class": "Synthetic Mac software including loopback control. No iPad execution, live route, physical network, S3 or hardware measurements.",
        "completed": False,
        "results": {},
    }
    print(dest, flush=True)
    try:
        app = build(work, dest)
        report["results"]["ipad"] = 1
        shared = sorted(
            p for p in (work / "Stage").glob("*.swift") if p.name != "Rehearsal.swift"
        )
        run(
            "xcrun",
            "--sdk",
            "macosx",
            "swiftc",
            "-parse-as-library",
            "-warnings-as-errors",
            "-O",
            *shared,
            HERE / "Checks.swift",
            HERE / "StreamChecks.swift",
            HERE / "ClockChecks.swift",
            HERE / "RecoveryChecks.swift",
            HERE / "EffectChecks.swift",
            HERE / "ControllerChecks.swift",
            HERE / "ProgramChecks.swift",
            "-o",
            work / "checks",
            log=dest / "swift.log",
        )
        raw = run(work / "checks", app, log=dest / "measurements.ndjson")
        cases = [json.loads(line) for line in raw.splitlines() if line.startswith("{")]
        if [c["case"] for c in cases] != [
            "signedInputs",
            "inputProbe",
            "inputGuard",
            "checkBinding",
            "cues",
            "signedCues",
            "reconnect",
            "handoff",
            "media",
            "mix",
            "streamOrder",
            "streamGuard",
            "streamLoss",
            "streamReturn",
            "clockEstimate",
            "clockAlign",
            "clockBuffer",
            "clockHold",
            "rejoinIdentity",
            "rejoinIsolation",
            "rejoinTiming",
            "rejoinRamp",
            "previewBinding",
            "previewHold",
            "previewFade",
            "previewSteady",
            "reverb",
            "archive",
            "program",
            "programLevels",
            "playback",
            "deskLoss",
            "deskMute",
            "deskClip",
        ]:
            raise RuntimeError("Missing or unexpected measurements")
        if source() != report["fingerprint"] or native_source() != report["native"]:
            raise RuntimeError("Sources changed during verification")
        report["results"].update({case["case"]: 1 for case in cases})
        browser = next(
            p.parent
            for p in sorted(
                (ROOT / "assess/evidence").glob("ui-*/report.json"), reverse=True
            )
            if (p.parent / "publisher.json").is_file()
        )
        observed = json.loads((browser / "report.json").read_text())
        if (
            not observed["completed"]
            or observed["fingerprint"] != source()
            or observed["ui"] != ui_source()
            or observed["digest"]
            != fingerprint([ROOT / name for name in observed["artifacts"]])
        ):
            raise RuntimeError(
                "Refresh the verified browser export with studio/test_ui.py"
            )
        report["processRecovery"] = recorder(work, dest)
        report["results"].update(saveCrash=1, uploadCrash=1, restartBytes=1)
        report["follow"] = follow(work, dest)
        report["results"].update(fanout=1, hold=1, pin=1, browserFollow=1)
        report["desktop"] = review(run, work, app, dest, browser)
        if (
            source() != report["fingerprint"]
            or native_source() != report["native"]
            or ui_source() != report["ui"]
        ):
            raise RuntimeError("Sources changed during desktop review")
        report["results"].update(
            package=1,
            roles=1,
            manual=1,
            browserImport=1,
            badImport=1,
            practice=1,
            screenFollow=1,
            deskDisplay=1,
            pinGuard=1,
            inputDisplay=1,
            rejoinDisplay=1,
            previewScreen=1,
        )
        report["completed"] = True
        print(report["follow"])
        print(raw)
    finally:
        files = sorted(
            p for p in dest.rglob("*") if p.is_file() and p.name != "report.json"
        )
        report.update(
            artifacts=[str(p.relative_to(ROOT)) for p in files],
            digest=fingerprint(files),
            finished=dt.datetime.now(dt.UTC).isoformat(),
        )
        (dest / "report.json").write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
