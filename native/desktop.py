"""Build the same SwiftUI screen for local offscreen review and optional Mac use."""

import hashlib
import json
import os
import plistlib
import shutil
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent


def review(run, work, app, dest, browser):
    product = work / "Brunch.app"
    mac = product / "Contents/MacOS"
    assets = product / "Contents/Resources"
    for directory in [mac, assets]:
        directory.mkdir(parents=True)
    props = {
        "CFBundleIdentifier": "local.goatwand.brunch.rehearsal.mac",
        "CFBundleName": "Brunch",
        "CFBundleExecutable": "Brunch",
        "CFBundlePackageType": "APPL",
        "CFBundleVersion": "1",
        "NSHighResolutionCapable": True,
        "LSMinimumSystemVersion": "14.0",
    }
    for name in ["show.json", "cues.json", "trusted.json"]:
        shutil.copy(app / name, assets)
        if (assets / name).read_bytes() != (dest / name).read_bytes():
            raise ValueError("Different show in desktop and iPad bundle")
    paired = ROOT / "target/studio-local/publisher.json"
    if paired.exists():
        shutil.copy(paired, assets)
        props["StudioPort"] = int(
            run(Path.home() / "projects/bin/portboard", "get", "goatwand-studio")
        )
    (product / "Contents/Info.plist").write_bytes(plistlib.dumps(props))
    export = dest / "browser"
    export.mkdir()
    for name in [
        "publisher.json",
        "show.json",
        "scene-publisher.json",
        "scene-show.json",
        "notes-publisher.json",
        "notes-show.json",
        "revision-loaded.json",
        "revision-incoming.json",
        "revision-publisher.json",
        "sections.json",
        "chords.json",
    ]:
        shutil.copy(browser / name, export)
    binary = mac / "Brunch"
    run(
        "xcrun",
        "--sdk",
        "macosx",
        "swiftc",
        "-target",
        "arm64-apple-macosx14.0",
        "-parse-as-library",
        "-warnings-as-errors",
        *sorted((work / "Stage").glob("*.swift")),
        *sorted((HERE / "desktop").glob("*.swift")),
        "-o",
        binary,
        log=dest / "desktop.log",
    )
    # Bind the Mac resources to this local build. "-" selects an ad hoc signature with no account.
    run("codesign", "--force", "--sign", "-", "--timestamp=none", product)
    run(
        "codesign",
        "--verify",
        "--strict",
        "--verbose=2",
        product,
        log=dest / "mac-signature.log",
    )
    shots = dest / "screens"
    trace = run(binary, "--review", shots, log=dest / "review.log")
    audit = json.loads(
        run("node", HERE / "audit_senders.mjs", binary, log=dest / "sender-audit.json")
    )
    if audit != {"frames": {"Guitar": 96, "Vocal": 96}, "refused": 8}:
        raise ValueError("Independent sender audit failed")
    senders = json.loads((dest / "senders.json").read_text())
    show = json.loads((dest / "show.json").read_text())
    pids = [senders["mixer"], *senders["senders"]]
    if (
        len(pids) != 3
        or len(set(pids)) != 3
        or min(pids) <= 0
        or senders["sources"] != ["A", "B"]
        or senders["manifest"] != show["manifest"]
        or senders["revision"] != json.loads(show["body"])["revision"]
        or senders["frames"] != 96
        or senders["bytes"] != [328, 328]
        or senders["peaks"] != [0.25, 0.5]
        or senders["master"] != 0
        or senders["afterRetry"] != "Armed"
        or senders["rejected"]
        != [
            "missing",
            "duplicate",
            "swapped",
            "crossed-packets",
            "corrupt",
            "same-peak",
            "publisher",
            "revision",
            "epoch",
            "manifest",
            "attempt",
            "wrong-child",
            "pending",
            "replay",
            "late",
            "wrong-result",
            "reassigned",
            "timeout",
        ]
    ):
        raise ValueError("Mac sender measurements disagree with the test fixture")
    states = [
        line.split("|")[:4] for line in trace.splitlines() if line.count("|") == 5
    ]
    if states != [
        ["01-start", "Guitar", "Prepared", "0"],
        ["26-effect-held", "Mixer", "Following controller", "104"],
        ["27-effect-ready", "Mixer", "Following controller", "104"],
        ["28-effect-applied", "Mixer", "Following controller", "92"],
        ["29-recorder", "Mixer", "Following controller", "92"],
        ["30-complete", "Mixer", "Following controller", "92"],
        ["31-gap", "Mixer", "Following controller", "92"],
        ["40-storage", "Mixer", "Following controller", "92"],
        ["41-space-held", "Mixer", "Following controller", "92"],
        ["42-restored", "Mixer", "Following controller", "92"],
        ["02-guitar", "Guitar", "Following controller", "92"],
        ["03-vocal", "Vocal", "Following controller", "92"],
        ["04-mixer", "Mixer", "Following controller", "92"],
        ["05-rejoin", "Guitar", "Local only", "104"],
        ["06-export", "Guitar", "Prepared", "0"],
        ["07-practice", "Mixer", "Studio • local practice", "92"],
        ["32-preset-held", "Mixer", "Prepared", "0"],
        ["08-connect", "Guitar", "Prepared", "0"],
        ["09-follow", "Mixer", "Studio", "92"],
        ["33-preset-local", "Mixer", "Studio", "104"],
        ["10-held", "Guitar", "Studio", "104"],
        ["11-changed", "Vocal", "Studio", "96"],
        ["12-waiting", "Vocal", "Studio", "0"],
        ["13-offline", "Guitar", "Studio", "92"],
        ["14-pending", "Mixer", "Studio", "92"],
        ["15-missing", "Mixer", "Studio", "92"],
        ["16-clip", "Mixer", "Studio", "92"],
        ["17-restored", "Mixer", "Studio", "96"],
        ["22-clock", "Mixer", "Studio", "96"],
        ["23-held", "Mixer", "Studio", "96"],
        ["24-check", "Mixer", "Studio", "96"],
        ["25-resume", "Mixer", "Studio", "96"],
        ["18-input", "Mixer", "Soundcheck", "0"],
        ["19-swapped", "Mixer", "Soundcheck", "0"],
        ["39-timeout", "Mixer", "Soundcheck", "0"],
        ["20-checked", "Guitar", "Soundcheck", "0"],
        ["21-stale", "Vocal", "Prepared", "0"],
        ["34-scene-show", "Mixer", "Studio • local practice", "96"],
        ["35-scene-copy", "Mixer", "Studio • local practice", "96"],
        ["36-scene-return", "Mixer", "Studio • local practice", "96"],
        ["37-scene-review", "Mixer", "Studio", "96"],
        ["38-scene-rejoined", "Mixer", "Studio", "96"],
    ]:
        raise RuntimeError("Unexpected rehearsal screen")
    expected = check_screens(shots, paired.exists(), storage=True)
    chords = dest / "chords"
    chord_result = check_chords(
        chords, run(binary,"--review-chords",chords,log=dest/"chords.log"),export
    )
    sections = dest / "sections"
    section_result = check_sections(
        sections,
        run(binary, "--review-sections", sections, log=dest / "sections.log"),
        export,
    )
    notes = dest / "notes"
    notes_trace = run(binary, "--review-notes", notes, log=dest / "notes.log")
    notes_result = check_notes(notes, notes_trace, export)
    revisions = dest / "revision"
    run(binary, "--review-revision", revisions, log=dest / "revision.log")
    revision_result = check_revision(revisions, export)
    from player_copy import pair

    # Pin a fresh copy to the disposable Studio issuer. Its process is already
    # gone. Verify that a cold launch accepts the matching signed offline show.
    pinned = work / "Paired.app"
    key_file = browser / "mail-link.json"
    public = json.loads(key_file.read_bytes())
    signed = json.loads((browser / "mail.json").read_bytes())["bundle"]
    (export / "mail-show.json").write_text(json.dumps(signed))
    pair(product, key_file, pinned)
    card = dest / "player"
    player_trace = run(pinned/"Contents/MacOS/Brunch","--review-player",card,log=dest/"player.log")
    seen = (card/"singer.txt").read_text()
    if (signed["publicKey"] != public["publisher"]
        or "Player export "+signed["manifest"] not in player_trace
        or plistlib.loads((pinned/"Contents/Info.plist").read_bytes())["StudioPort"] != public["port"]
        or "Private note" not in seen or "Sea Glass" not in seen
        or "Sunlit harbor" in seen or "Silver bridge" in seen):
        raise ValueError("Private player pairing or stage control mismatch")
    run("codesign","--verify","--strict",product)
    link = ROOT / "target/Brunch.app"
    if link.exists() and not link.is_symlink():
        raise FileExistsError(link)
    temp = link.with_name(f".brunch-{work.name}")
    temp.symlink_to(product.relative_to(link.parent), target_is_directory=True)
    os.replace(temp, link)
    return {
        "path": str(product.relative_to(ROOT)),
        "sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
        "resourcesMatch": True,
        "publisherPinned": paired.exists(),
        "playerExport": signed["manifest"],
        "studioPort": props.get("StudioPort"),
        "exportEvidence": str(browser.relative_to(ROOT)),
        "screens": states,
        "senders": senders,
        "senderAudit": audit,
        "checkedText": expected,
        "performerNotes": notes_result,
        "sections": section_result,
        "chords": chord_result,
        "revisionComparison": revision_result,
    }


def check_chords(folder, trace, browser):
    sample = json.loads((browser / "chords.json").read_bytes())
    doc = sample["incoming"]
    summary = "Chords in Dm · Am → Dm → Am → Dm → F → Dm"
    if (
        "Verified chords " + doc["manifest"] not in trace
        or hashlib.sha256(doc["body"].encode()).hexdigest() != doc["manifest"]
        or doc["publicKey"] != sample["trusted"]
        or sample["summary"] != summary
    ):
        raise ValueError("Wrong chord chart")

    def normalize(text):
        return " ".join(text.replace("•", " ").replace("·", " ").split())

    for role in ["guitar", "vocal"]:
        text = normalize((folder / (role + ".txt")).read_text())
        guitar = role == "guitar"
        if ("Chords in" in text) != guitar or ("Beat 2 Dm" in text) != guitar:
            raise ValueError("Wrong role on chord chart")
        expected = ["Sea Glass", "96 BPM / Dm"]
        if guitar:
            expected.append(normalize(summary))
        for i, mark in enumerate(["Am", "Am", "F"], 1):
            expected.append(str(i) + " Verse")
            if guitar:
                expected.append(mark)
            expected.append("Pale morning at the pier" if i < 3 else "Pale at the pier")
            expected.append("Bar 3 Beat 2 Dm Hold" if guitar else "Bar 3 Beat 2 Hold")
        expected.extend(["92 BPM", "Guitar 50%"])
        offset = 0
        for phrase in expected:
            pos = text.find(phrase, offset)
            if pos < 0:
                raise ValueError(f"Missing {role} chord chart text {phrase}")
            offset = pos + len(phrase)
        if not (folder / (role + ".png")).read_bytes().startswith(b"\x89PNG\r\n\x1a\n"):
            raise ValueError("No native chord image")
    return {
        "manifest": doc["manifest"],
        "roles": ["guitar", "vocal"],
        "summary": summary,
    }


def check_sections(folder, trace, browser):
    sample = json.loads((browser / "sections.json").read_bytes())
    doc = sample["incoming"]
    if (
        "Verified sections " + doc["manifest"] not in trace
        or hashlib.sha256(doc["body"].encode()).hexdigest() != doc["manifest"]
        or doc["publicKey"] != sample["trusted"]
    ):
        raise ValueError("Wrong arrangement in desktop player")
    for role in ("guitar", "vocal"):
        raw = (
            (folder / (role + ".txt"))
            .read_text()
            .translate(str.maketrans("Саро", "Capo"))
        )
        text = " ".join(raw.replace("•", " ").replace("·", " ").split())
        cue = "Bar 3 Beat 2 Dm Hold" if role == "guitar" else "Bar 3 Beat 2 Hold"
        expected = [
            "Sea Glass",
            "96 BPM",
            "1 Verse",
            "Pale blue at the pier",
            cue,
            "2 Chorus",
            "Bright, come home!",
            "3 Chorus",
            "Bright, come home!",
            "4 Chorus",
            "Light, come home!",
            "92 BPM",
            "Guitar 50%",
        ]
        offset = 0
        for phrase in expected:
            pos = text.find(phrase, offset)
            if pos < 0:
                raise ValueError(f"Missing or misplaced {role} text {phrase}")
            offset = pos + len(phrase)
        if (
            ("Capo 3" in text) != (role == "guitar")
            or ("Dm" in text) != (role == "guitar")
            or ("G" in raw.splitlines()) != (role == "guitar")
        ):
            raise ValueError("Role-specific chords or capo differ")
        if not (folder / (role + ".png")).read_bytes().startswith(b"\x89PNG\r\n\x1a\n"):
            raise ValueError("No native chart image")
    return {"manifest": doc["manifest"], "roles": ["guitar", "vocal"], "visits": 4}


def check_revision(shots, export):
    observations = json.loads((shots / "review.json").read_bytes())
    docs = [
        json.loads((export / ("revision-" + name + ".json")).read_bytes())
        for name in ["loaded", "incoming"]
    ]
    key = json.loads((export / "revision-publisher.json").read_bytes())
    for name, doc in zip(["loaded", "incoming"], docs):
        if (
            doc["publicKey"] != key
            or hashlib.sha256(doc["body"].encode()).hexdigest() != observations[name]
            or observations[name] != doc["manifest"]
        ):
            raise ValueError("A different revision reached the Mac")
    a, b = [json.loads(doc["body"]) for doc in docs]
    changes = observations["changes"]
    old, new = ([row["id"] for row in show["rows"]] for show in [a, b])
    if (
        a["revision"] != 5
        or b["revision"] != 17
        or old[:2] != ["slot-cedar", "slot-glass"]
        or new != [old[1], new[1], old[2]]
        or new[1] in old
        or [item["id"] for item in changes] != [*old, new[1]]
        or [item["orphan"] for item in changes] != [True, False, False, False]
        or observations["refused"]
        != [
            "armed",
            "armedReview",
            "live",
            "liveReview",
            "same",
            "selection",
            "publisher",
            "replay",
            "rollback",
        ]
    ):
        raise ValueError("Revision mismatch or invalid update accepted")
    expected = {
        "review": [
            "Review set revision",
            "1 removed",
            "1 added",
            "2 changed",
            "Orphaned",
            "mixer override",
            "Position 2",
            "Guitar settings changed",
            "Guitar mixer",
            "Singer cues changed",
            "No capo",
            "Apply revision",
            "Cancel",
        ],
        "orphan": [
            "Current slot removed",
            "Choose a song after applying",
            "current selection",
            "Apply revision",
        ],
        "applied": [
            "Slot 1",
            "Sea Glass",
            "108 BPM",
            "No capo",
            "Pale blue morning",
            "Review update",
        ],
        "copy": ["Slot 3", "Sea Glass", "96 BPM", "After four bars", "Review update"],
    }
    for name, labels in expected.items():
        text = " ".join(
            (shots / (name + ".txt"))
            .read_text()
            .translate(str.maketrans("АВРМ", "ABPM"))
            .split()
        )
        if missing := [label for label in labels if label not in text]:
            raise ValueError(f"Missing labels in {name} – {missing}")
        if not (shots / (name + ".png")).read_bytes().startswith(b"\x89PNG\r\n\x1a\n"):
            raise ValueError(name)
    return observations


def check_notes(shots, trace, export):
    signed = json.loads((export / "notes-show.json").read_text())
    body = json.loads(signed["body"])
    manifest = hashlib.sha256(signed["body"].encode()).hexdigest()
    if (
        signed["manifest"] != manifest
        or f"Verified notes {manifest}" not in trace
        or signed["publicKey"]
        != json.loads((export / "notes-publisher.json").read_text())
        or body["schema"] != "bandplan.show/3"
    ):
        raise ValueError("Imported performer show does not match Studio")
    expected = {
        "default": ["Capo 3", "Standard", "Steel-string acoustic"],
        "guitar": ["No capo", "Drop D", "Nylon-string acoustic"],
        "singer": ["After four bars", "Hold the last word"],
        "original": ["After two bars", "Hold the last word"],
        "mixer": [],
    }
    phrases = {phrase for row in expected.values() for phrase in row}
    for name, wanted in expected.items():
        text = " ".join((shots / (name + ".txt")).read_text().split())
        active = {"default": 1, "original": 3}.get(name, 2)
        shown = {phrase for phrase in phrases if phrase in text}
        if (
            "Studio • local practice" not in text
            or f"Slot {active}" not in text
            or ("Cedar Street" if active == 1 else "Sea Glass") not in text
            or shown != set(wanted)
            or (name == "mixer" and "test peak" not in text)
            or not (shots / (name + ".png"))
            .read_bytes()
            .startswith(b"\x89PNG\r\n\x1a\n")
        ):
            raise ValueError(f"Wrong performer notes in {name} – {shown}")
    refused = json.loads((shots / "refused.json").read_text())
    if refused != [
        "downgrade",
        "legacyScene",
        "emptyShow",
        "noProfile",
        "nullScene",
        "emptyRecord",
        "nullRecord",
        "emptyRole",
        "unknownRole",
        "nullField",
        "capo",
        "capoType",
        "tuning",
        "instrument",
        "ambiguous",
        "length",
        "control",
        "extra",
    ]:
        raise ValueError("Signed negative cases were skipped")
    return {"manifest": manifest, "shown": expected, "refused": refused}


def check_screens(shots, paired, *, storage=False):
    expected = {
        "01-start": [
            "Start soundcheck",
            "Cedar Street",
            "Sea Glass",
            "104 BPM",
            "92 BPM",
            "96 BPM",
            "50%",
            "15%",
        ],
        "02-guitar": [
            "Effects ready",
            "10 ms test fade",
            "Sea Glass",
            "92 BPM",
            "Pale morning at the pier",
            "96 BPM",
            "Guitar 15%",
            "Advance",
        ],
        "03-vocal": ["Sea Glass", "92 BPM", "Pale morning at the pier", "Preview next"],
        "04-mixer": [
            "Sea Glass",
            "Recovery drill",
            "92 BPM",
            "Reverb 50%",
            "Reverb 8%",
            "Master muted",
            "test peak",
        ],
        "05-rejoin": [
            "Local only",
            "Cedar Street",
            "104 BPM",
            "Controller",
            "Sea Glass",
            "96 BPM",
            "Rejoin",
        ],
    }
    if paired:
        expected["01-start"].extend(["Open Studio export", "Follow Studio"])
    expected["06-export"] = [
        "Review Studio export",
        "Load for practice",
        "Cancel",
        "50%",
        "15%",
    ]
    expected["07-practice"] = [
        "local practice",
        "96 BPM",
        "Sea Glass",
        "92 BPM",
        "Reverb 50%",
        "Reverb 8%",
        "Advance",
    ]
    expected.update(
        {
            "08-connect": [
                "Two Mac senders",
                "Review Studio connection",
                "Effects verified",
                "Simulated inputs",
                "Signal verified",
                "Join as Guitar",
                "92 BPM",
                "Cue 2",
                "50%",
            ],
            "09-follow": [
                "Checked cue 2",
                "Following Studio",
                "Sea Glass",
                "92 BPM",
                "Reverb 50%",
                "Reverb 8%",
                "Leave Studio",
            ],
            "10-held": [
                "Local only",
                "Cedar Street",
                "104 BPM",
                "Sea Glass",
                "96 BPM",
                "Rejoin",
            ],
            "11-changed": ["New show available", "Sea Glass", "96 BPM", "Leave Studio"],
            "12-waiting": [
                "Following Studio",
                "Choose a song and advance in Studio",
                "Leave Studio",
            ],
            "13-offline": [
                "Studio offline",
                "92 BPM",
                "Holding the current song",
                "Use locally",
            ],
        }
    )
    expected.update(
        {
            "14-pending": [
                "Studio offline",
                "Pending",
                "Mute pending",
                "Apply levels",
                "After fader",
                "Master muted",
            ],
            "15-missing": [
                "Studio offline",
                "Guitar missing",
                "After fader silent",
                "Master muted",
                "Holding the current song",
                "Reverb 8%",
            ],
            "16-clip": [
                "Review to rejoin",
                "Line muted",
                "Clip held",
                "Master muted",
                "92 BPM",
                "96 BPM",
                "Rejoin",
            ],
            "17-restored": [
                "Following Studio",
                "96 BPM",
                "Reverb 15%",
                "Reverb 8%",
                "After fader",
                "Master muted",
            ],
            "18-input": [
                "Simulated inputs",
                "Soundcheck",
                "r5",
                "Strip 1",
                "Strip 2",
                "Check lines",
                "Missing",
                "select B",
                "Arm rehearsal",
            ],
            "19-swapped": ["Wrong input", "select A", "select B", "Check lines"],
            "20-checked": [
                "Signal verified",
                "Two Mac senders",
                "master muted",
                "Arm rehearsal",
                "r5",
            ],
            "39-timeout": [
                "Input B timed out",
                "Check again",
                "Check lines",
                "Arm rehearsal",
                "r5",
            ],
            "21-stale": [
                "Effects verified",
                "Review Studio connection",
                "r114",
                "Old check",
                "r5",
                "Check lines",
                "Join as Vocal",
                "108 BPM",
            ],
        }
    )
    for name, action in {
        "22-clock": ["Input A", "+180 ppm", "Interrupt clock"],
        "23-held": ["Clock lost", "Held silent", "Check source", "restoring Guitar"],
        "24-check": [
            "Source verified",
            "Held silent",
            "+180 ppm",
            "Confirm Guitar on input A",
            "Restore Guitar",
        ],
        "25-resume": ["Restored", "+180 ppm", "Interrupt clock"],
    }.items():
        expected[name] = [
            "Clock recovery",
            "test tones",
            "Guitar",
            "Vocal",
            "Input B",
            "In sync",
            "-150 ppm",
            "After fader",
            "Master muted",
            "Back to levels",
            *action,
        ]
    for name, state in {
        "26-effect-held": ["Effects held", "Retry preview"],
        "27-effect-ready": ["Effects ready", "10 ms test fade"],
    }.items():
        expected[name] = [
            "Cedar Street",
            "104 BPM",
            "Reverb 15%",
            "Reverb 8%",
            "Master muted",
            "Next",
            "Sea Glass",
            "92 BPM",
            "Guitar 50%",
            "Preview next",
            *state,
        ]
    expected["28-effect-applied"] = [
        "Recorder test",
        "Sea Glass",
        "92 BPM",
        "Reverb 50%",
        "Reverb 8%",
        "Checked cue 2",
        "Master muted",
    ]
    expected["37-scene-review"] = [
        "Review to rejoin",
        "Slot 2",
        "Slot 3",
        "96 BPM",
        "Sea Glass",
        "Master muted",
        "Guitar -18.0 dB muted",
        "Rejoin",
        "Cue 104",
        "Cue 105",
    ]
    expected["38-scene-rejoined"] = [
        "Following Studio",
        "Slot 3",
        "96 BPM",
        "Sea Glass",
        "Master muted",
        "Line muted",
        "-18.0 dB",
        "After fader silent",
        "Cue 105",
    ]
    for name in ("34-scene-show", "35-scene-copy", "36-scene-return"):
        copy = name == "35-scene-copy"
        expected[name] = [
            "Sea Glass",
            "Master muted",
            "Recall scene",
            "Safe",
            "Occurrence" if copy else "Show",
            "0.0 dB" if copy else "-18.0 dB",
            "After fader" if copy else "Line muted",
        ]
    recorder = [
        "Recorder test",
        "generated audio",
        "Connection loss",
        "Full buffer",
        "Run test",
        "Back to levels",
    ]
    expected["29-recorder"] = [*recorder, "Choose a test", "stays on this device"]
    for name, status in {
        "30-complete": [
            "Master muted",
            "Archive complete",
            "15 seconds verified",
            "Peak silent",
        ],
        "31-gap": [
            "Master active",
            "Missing 5 to 10 seconds",
            "10 seconds verified",
            "dBFS",
        ],
    }.items():
        expected[name] = [
            *recorder,
            "Queued",
            "Free",
            "Confirmed",
            "During outage",
            "Reconnected",
            "Final check",
            *status,
        ]
    expected["32-preset-held"] = [
        "Guitar reverb 50% failed",
        "Retry effects",
        "Join as Mixer",
        "Signal verified",
    ]
    expected["33-preset-local"] = [
        "Checked locally",
        "Local only",
        "Cedar Street",
        "Reverb 15%",
        "Reverb 8%",
        "Rejoin",
    ]
    if storage:
        planning = [
            *recorder,
            "20 minutes of generated audio",
            "Assumed upload",
            "Sealed audio 345.61 MB",
            "With reserve 414.73 MB",
        ]
        expected["40-storage"] = [
            *planning,
            "Space checked",
            "Estimated catch-up 17 min 6 s",
            "Nothing uploads",
        ]
        expected["41-space-held"] = [
            *planning,
            "Not enough space",
            "Cannot catch up while recording",
            "Check again",
        ]
        expected["42-restored"] = [
            *recorder,
            "20 minutes of generated audio",
            "Archive complete",
            "1,200 seconds verified",
            "1,195 s",
            "Low",
            "Ready",
            "dBFS",
        ]
    for name, required in expected.items():
        # The recognizer can choose lookalike Cyrillic letters in A, B and BPM.
        words = (
            (shots / (name + ".txt"))
            .read_text()
            .translate(str.maketrans("АВРМ", "ABPM"))
        )
        text = " ".join(words.split())
        if name == "41-space-held" and (
            "Space checked" in text or "Archive complete" in text
        ):
            raise ValueError(
                "An unavailable volume cannot show a successful recorder check"
            )
        if name == "42-restored" and (
            "Missing" in text or "Full" not in words.splitlines()
        ):
            raise ValueError(
                "The archive must show a full queue during the outage and no gap"
            )
        if name == "32-preset-held" and "Effects verified" in text:
            raise ValueError("Failed Studio effect marked as verified")
        if name == "33-preset-local" and "Checked cue" in text:
            raise ValueError("Manual selection shown as a signed cue")
        if name in ("29-recorder", "31-gap") and "Archive complete" in text:
            raise ValueError(f"Unverified recording shown as complete in {name}")
        if name == "30-complete" and "Missing" in text:
            raise ValueError("Complete recording shown as damaged")
        if name == "26-effect-held" and (
            "Effects ready" in text or "Checked cue" in text
        ):
            raise ValueError("Refused preview reported as ready")
        if name == "37-scene-review" and "Line muted" in text:
            raise ValueError("The proposed mute was applied before confirmation")
        if name == "38-scene-rejoined" and ("Rejoin" in text or "Cue 104" in text):
            raise ValueError("The previous cue is still displayed")
        if name == "35-scene-copy" and ("Line muted" in text or "-18.0 dB" in text):
            raise ValueError("The copy retained the original mute or gain")
        if name == "28-effect-applied" and "Reverb 15%" in text:
            raise ValueError("Previous guitar preset still shown after application")
        if name in ("08-connect", "20-checked") and text.count("Signal verified") != 2:
            raise ValueError(f"Both lines must be verified in {name}")
        if (
            name in ("18-input", "19-swapped", "21-stale", "39-timeout")
            and "Signal verified" in text
        ):
            raise ValueError(f"Incorrect readiness in {name}")
        if name == "23-held" and "Restore Guitar" in text:
            raise ValueError("A lost clock must not offer a direct restore")
        if name in ("22-clock", "25-resume") and (
            "Held silent" in text or text.count("After fader") != 2
        ):
            raise ValueError(f"Expected both strips in {name}")
        if name in ("14-pending", "17-restored") and any(
            term in text for term in ["Guitar missing", "Line muted", "Clip held"]
        ):
            raise ValueError(f"Unexpected committed signal warning in {name}")
        if missing := [term for term in required if term not in text]:
            raise ValueError(f"Missing rendered text in {name}: {missing}")
        if not (shots / (name + ".png")).read_bytes().startswith(b"\x89PNG\r\n\x1a\n"):
            raise ValueError(name)
    return expected
