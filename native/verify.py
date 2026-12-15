"""Build the physical-target app unsigned. Run only synthetic tests on macOS."""

import base64
import datetime as dt
import hashlib
import json
import os
import platform
import plistlib
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from activation import audit
from desktop import review
from fixture import ROOT, capture

sys.path.insert(0, str(ROOT / "assess"))
from host import fingerprint, native_source, source, ui_source
from rig import archive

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
        work / "Stage/Sections.swift",
        work / "Stage/Revision.swift",
        work / "Stage/Readiness.swift",
        work / "Stage/Media.swift",
        work / "Stage/StudioLink.swift",
        work / "Stage/Effects.swift",
        work / "Stage/Offline.swift",
        work / "Stage/Desk.swift",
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
    scenes = json.loads((dest / "follow/scenes/data.json").read_text())
    if (
        measurements["deliveries"] != 300
        or measurements["all_p95_us"] > 150_000
        or measurements["verifiedResponses"] != 600
        or measurements["preparedPresets"] != 9
        or scenes["deliveries"] != 300
        or scenes["sceneChecks"] != 300
        or scenes["rendered"] != 100
        or scenes["muted"] != 33
        or scenes["all_p95_us"] > 150_000
        or scenes["verifiedResponses"] != 600
        or scenes["preparedPresets"] != 9
        or scenes["holdChecked"] is not True
    ):
        raise ValueError((measurements, scenes))
    measurements["activation"] = audit(dest / "follow", measurements)
    scenes["activation"] = audit(dest / "follow/scenes", scenes)
    measurements["scenes"] = scenes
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
        work / "Stage/Sections.swift",
        work / "Stage/Revision.swift",
        work / "Stage/Readiness.swift",
        work / "Stage/Media.swift",
        work / "Stage/StudioLink.swift",
        work / "Stage/Effects.swift",
        work / "Stage/Offline.swift",
        work / "Stage/Desk.swift",
        work / "Stage/Spool.swift",
        work / "Stage/Archive.swift",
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
        "finalized",
    ] or any(
        r["remaining"]
        or r["secondOpenPending"]
        or r["bytes"] != 4320000
        or r["exit"] != -9
        for r in records
    ):
        raise ValueError("Incomplete process recovery")
    return records


def inspect_archives(root, dest):
    manifest = json.loads((dest / "show.json").read_bytes())["manifest"]
    observed = {}
    for name, count, gaps in [
        ("complete", 240, []),
        ("gap", 3, [[240000, 480000]]),
    ]:
        folder = root / name
        trace = json.loads((folder / "index.json").read_bytes())
        if trace["manifest"] != manifest or len(trace["segments"]) != count:
            raise ValueError("Unexpected recording")
        measurement = archive(trace, folder)
        if (
            measurement["frames"] != count * 240000
            or measurement["gaps"] != gaps
            or measurement["within_numeric_limits"] != (name == "complete")
        ):
            raise ValueError("Independent readback disagrees")
        observed[name] = measurement
    (dest / "archive-audit.json").write_text(json.dumps(observed, indent=2) + "\n")
    return observed


def recall(checks, app, dest):
    # A fresh process must reproduce both direct channels. Only generated
    # states pass through this temporary folder. Keep the measurements.
    show = json.loads((app / "show.json").read_text())
    identity = [int.from_bytes(k, "big") for k in (b"aufx", b"mrev", b"appl")]
    with tempfile.TemporaryDirectory() as folder:

        def invoke(mode):
            text = run(checks, app, folder, mode, log=dest / f"hall-{mode}.ndjson")
            return [
                json.loads(line) for line in text.splitlines() if line.startswith("{")
            ]

        (direct,) = invoke("save")
        reopened, guard = invoke("reopen")
        original = direct["values"]
        restored = reopened["values"]
        rows = original["presets"]
        if (
            [direct["case"], reopened["case"], guard["case"]]
            != ["direct", "reopened", "guard"]
            or original["process"] == restored["process"]
            or original["manifest"] != show["manifest"]
            or restored["manifest"] != show["manifest"]
            or [p["wet"] for p in rows] != [8, 15, 50]
            or rows != restored["presets"]
            or len({p["version"] for p in rows}) != 1
            or len({p["state"] for p in rows}) != 3
        ):
            raise ValueError("Different show, effect, or response after restart")
        for channel in ("left", "right"):
            if (
                len({bytes.fromhex(p[channel]) for p in rows if len(p[channel]) == 64})
                != 3
            ):
                raise ValueError("Expected three distinct 48,000-frame responses")
        for row in rows:
            saved = json.loads((Path(folder) / f"hall-{row['wet']}.json").read_text())
            blob = base64.b64decode(saved["state"], validate=True)
            content = plistlib.loads(blob, fmt=plistlib.FMT_BINARY)
            if (
                not 0 < len(blob) <= 65536
                or len(blob) != row["bytes"]
                or hashlib.sha256(blob).hexdigest() != saved["digest"]
                or saved["digest"] != row["state"]
                or saved["wet"] != row["wet"]
                or saved["label"] != content["name"]
                or row["component"] != identity
                or [content[k] for k in ("type", "subtype", "manufacturer")] != identity
                or row["version"] != saved["component"]["version"]
                or row["version"] <= 0
                or (row["label"], row["rate"], row["channels"], row["frames"])
                != ("Medium Hall", 48000, 2, 48000)
                or not 0 <= row["reportedDelayFrames"] <= 96
            ):
                raise ValueError("Effect state failed independent readback")
        if guard["values"] != {
            "cue": 1,
            "heldWet": [15, 8],
            "delayRejected": 4,
            "refused": [
                "type",
                "subtype",
                "manufacturer",
                "version",
                "label",
                "wet",
                "rate",
                "channels",
                "size",
                "digest",
                "malformed",
                "other-preset",
            ],
        }:
            raise ValueError("Invalid preset did not hold the prior cue")
    return {"saved": original, "reopened": restored, "guard": guard["values"]}


def outage_metrics(cases):
    # Independent integer calculation from the actual pending file lengths.
    data = {case["case"]: case["values"] for case in cases}
    sealed, floor = data["sealedCapacity"], data["storageFloor"]
    measured = sealed["fileBytes"]
    total = sum(measured)
    spare = (total + 4) // 5
    if (
        measured != [5 * 48_000 * 2 * 3 + 28] * 240
        or total != sealed["pendingBytes"]
        or sealed["watermarks"] != ["Full", "Low", "Ready"]
        or sealed["partialSlots"] != 0
        or floor["spare"] != spare
        or floor["required"] != total + spare
        or not all(
            floor[key] is True
            for key in (
                "bothReadings",
                "lateIgnored",
                "refusedAfterOne",
                "refusedBeforeWrite",
            )
        )
    ):
        raise ValueError("Recording sizes or preflight disagree with the sealed format")
    capture_bits = total * 8
    rate = data["drainEstimate"]
    if rate["bitsPerSecond"] != [
        0,
        1_000_000,
        2_304_044,
        2_304_045,
        3_000_000,
        5_000_000,
    ]:
        raise ValueError("Missing transfer boundary")
    for speed, estimate in zip(rate["bitsPerSecond"], rate["seconds"], strict=True):
        net = speed * 1200 - capture_bits
        if net <= 0:
            if estimate != -1:
                raise ValueError("Backlog cannot shrink at this rate")
        elif not (estimate - 1) * net < capture_bits * 1200 <= estimate * net:
            raise ValueError("Wrong time to clear the backlog during capture")
    final = data["longRecording"]
    if (
        final["frames"] != 1200 * 48_000
        or final["distinctSegments"] != 240
        or final["gaps"] != 0
        or final["peak"] <= 0
        or final["queued"] != [1200, 1195, 0]
        or final["confirmed"] != [0, 5, 1200]
    ):
        raise ValueError("20-minute generated archive failed verification")
    return {
        "sealedBytes": total,
        "plannedFreeBytes": total + spare,
        "bitsPerSecond": capture_bits / 1200,
        "assumedRates": rate,
        "simulated": True,
    }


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
            HERE / "RecallChecks.swift",
            HERE / "ArchiveChecks.swift",
            HERE / "RecorderChecks.swift",
            HERE / "ControllerChecks.swift",
            HERE / "AssignmentChecks.swift",
            HERE / "MetadataChecks.swift",
            HERE / "SectionChecks.swift",
            HERE / "ProgramChecks.swift",
            "-o",
            work / "checks",
            log=dest / "swift.log",
        )
        report["recall"] = recall(work / "checks", app, dest)
        report["results"].update(unitPreset=1, unitRestart=1, unitGuard=1)
        with tempfile.TemporaryDirectory() as audit:
            raw = run(work / "checks", app, audit, log=dest / "measurements.ndjson")
            report["archiveAudit"] = inspect_archives(Path(audit), dest)
            report["results"]["finalAudit"] = 1
        cases = [json.loads(line) for line in raw.splitlines() if line.startswith("{")]
        if [c["case"] for c in cases] != [
            "signedInputs",
            "inputProbe",
            "inputGuard",
            "checkBinding",
            "studioPreflight",
            "studioBinding",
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
            "recorderStart",
            "recorderQueue",
            "recorderLoss",
            "recorderMaster",
            "storageFloor",
            "drainEstimate",
            "sealedCapacity",
            "longRecording",
            "reverb",
            "archive",
            "finalRead",
            "finalGap",
            "finalGuard",
            "program",
            "programLevels",
            "playback",
            "deskLoss",
            "deskMute",
            "deskClip",
            "sceneGuard",
            "sceneLevels",
        ]:
            raise RuntimeError("Missing or unexpected measurements")
        if source() != report["fingerprint"] or native_source() != report["native"]:
            raise RuntimeError("Sources changed during verification")
        report["outage"] = outage_metrics(cases)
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
        routing = run(
            work / "checks",
            browser / "inputs.json",
            "--assignments",
            log=dest / "inputs.ndjson",
        )
        records = [json.loads(row) for row in routing.splitlines()]
        if [row["case"] for row in records] != [
            "assignment_native",
            "assignment_rejoin",
        ]:
            raise RuntimeError("Missing input soundcheck")
        export = json.loads((browser / "inputs.json").read_bytes())
        pins = records[0]["values"]
        if (
            pins["shared"] != export["shared"]["manifest"]
            or pins["split"] != export["split"]["manifest"]
            or pins["set"] != export["show"]["manifest"]
            or pins["invalidSignedPlans"] != 18
        ):
            raise RuntimeError("Mismatched input soundcheck")
        report["results"].update(assignment_native=1, assignment_rejoin=1)
        song = json.loads(
            run(
                work / "checks",
                browser / "metadata.json",
                "--metadata",
                log=dest / "metadata.ndjson",
            )
        )
        sample = json.loads((browser / "metadata.json").read_bytes())
        if (
            song["case"] != "metadata_native"
            or sample["before"] != sample["after"]
            or song["values"]["loaded"] != sample["before"]["show"]["manifest"]
            or song["values"]["next"] != sample["candidate"]["manifest"]
            or song["values"]["invalid"] != 10
        ):
            raise RuntimeError("Mismatched song revisions")
        report["results"]["metadata_native"] = 1
        sections = json.loads(
            run(
                work / "checks",
                browser / "sections.json",
                "--sections",
                log=dest / "sections.ndjson",
            )
        )
        if (
            sections["case"] != "section_native"
            or sections["values"]["manifest"]
            != json.loads((browser / "sections.json").read_bytes())["incoming"][
                "manifest"
            ]
            or len(sections["values"]["invalid"]) != 12
        ):
            raise RuntimeError("Missing native section validation")
        report["results"]["section_native"] = 1
        chords = json.loads(
            run(
                work / "checks",
                browser / "chords.json",
                "--chords",
                log=dest / "chords.ndjson",
            )
        )
        authored = json.loads((browser / "chords.json").read_bytes())
        if (
            chords["case"] != "chord_native"
            or chords["values"]["manifest"] != authored["incoming"]["manifest"]
            or chords["values"]["summary"] != authored["summary"]
            or len(chords["values"]["invalid"]) != 13
        ):
            raise RuntimeError("Missing native chord validation")
        report["results"]["chord_native"] = 1
        report["processRecovery"] = recorder(work, dest)
        report["results"].update(
            saveCrash=1, uploadCrash=1, restartBytes=1, finalRetry=1
        )
        report["follow"] = follow(work, dest)
        timings = [
            run_data["activation"]
            for run_data in (report["follow"], report["follow"]["scenes"])
        ]
        report["results"].update(
            activationIdentity=1,
            activationClock=1,
            activationSkew=int(all(t["withinSkew"] for t in timings)),
            activationLatency=int(all(t["withinLatency"] for t in timings)),
        )
        report["results"].update(studioResponses=1, studioHolds=1)
        report["results"].update(sceneFanout=1, sceneOutput=1, sceneHold=1)
        report["results"].update(fanout=1, hold=1, pin=1, browserFollow=1)
        report["desktop"] = review(run, work, app, dest, browser)
        report["results"].update(notesNative=1, notesInvalid=1, section_display=1, chord_display=1)
        report["results"].update(revisionNative=1, revisionGuard=1, mail_bundle=1)
        report["results"].update(
            peerSignals=1, peerIdentity=1, peerRetry=1, peerDisplay=1
        )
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
            recorderScreen=1,
            storageScreen=1,
            studioEffectDisplay=1,
            sceneDisplay=1,
            sceneReview=1,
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
