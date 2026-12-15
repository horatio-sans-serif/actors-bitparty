"""End-to-end synthetic Studio owner, browser Guitar and encrypted Swift Vocal profile."""

import base64
import hashlib
import json
import os
import secrets
import sqlite3
import subprocess
import tempfile
import uuid
from contextlib import closing
from pathlib import Path

from playwright.sync_api import expect

ROOT = Path(__file__).resolve().parents[1]
STAGE = ROOT / "native/Stage"
PATH = "/v1/workspaces/brunch/commands"
READ = "/v1/gigs/brunch/"
VOICE = "Sunlit harbor · enter on four"
STRINGS = "Silver bridge · capo three"


def compile_reader(folder):
    env = os.environ.copy()
    dev = Path("/Volumes/VAULT/Developer/Xcode/Xcode.app/Contents/Developer")
    if dev.is_dir():
        env.setdefault("DEVELOPER_DIR", str(dev))
    binary = folder / "reader"
    subprocess.run(
        [
            "xcrun",
            "--sdk",
            "macosx",
            "swiftc",
            "-target",
            "arm64-apple-macosx14.0",
            "-parse-as-library",
            "-warnings-as-errors",
            *sorted(f for f in STAGE.glob("*.swift") if f.name != "Rehearsal.swift"),
            ROOT / "native/PrivateProbe.swift",
            ROOT / "native/desktop/ReviewText.swift",
            "-o",
            binary,
        ],
        env=env,
        check=True,
    )
    return binary


def digest(s):
    return hashlib.sha256(s.encode()).hexdigest()


def secret():
    return base64.b64encode(secrets.token_bytes(32)).decode()


def check(browser, service, out, report, binary=None):
    pages = []
    errors = []
    traffic = []
    receipts = []
    denials = {}
    for width in [1280, 375]:
        ctx = browser.new_context(
            viewport={"width": width, "height": 832}, reduced_motion="reduce"
        )
        p = ctx.new_page()
        p.set_default_timeout(7000)
        p.on("pageerror", lambda e: errors.append(str(e)))
        p.on("request", lambda r: traffic.append(r.post_data or ""))
        pages.append(p)
    owner, guitar = pages

    def click(page, label):
        page.get_by_role("button", name=label, exact=True).click()

    def title(page, label):
        expect(page.locator("#change")).to_have_text(label, timeout=12000)

    def start(page, role):
        route = url + "/#brunch/Rehearsal"
        if page.url == route:
            page.reload()
        else:
            page.goto(route)
        page.evaluate("navigator.serviceWorker.ready.then(()=>true)")
        page.wait_for_function("navigator.serviceWorker.controller!==null")
        click(page, role)
        click(page, "Private notes")

    def enroll(page, role):
        start(page, role)
        title(page, "Pair this browser")
        click(page, "Review pairing")
        click(page, "Create key")
        if role == "Mixer":
            title(page, "Pair performers")
        else:
            title(page, "Player pairing")
            code = page.locator("#player-code").input_value()
            click(page, "Close")
            return code

    def get(path):
        r = owner.request.get(url + path, headers={"X-Studio": "1"})
        assert r.ok, r.status
        return r.json()

    def command(action, **payload):
        uid = str(uuid.uuid4())
        c = {
            "operation_id": uid,
            "scope_id": "brunch",
            "target_actor_id": "set",
            "exchange_id": "brunch.exchange",
            "graph_revision": 1,
            "authority_epoch": 1,
            "schema_version": 1,
            "action": action,
            "expected_revision": get("/v1/workspaces/brunch/actors/set")["revision"],
            "payload": payload,
        }
        r = owner.request.post(
            url + PATH,
            data={"op": "send", "command": c},
            headers={"Origin": url, "X-Studio": "1"},
        )
        assert r.ok and r.json()["status"] == "committed"
        return uid

    def invoke(
        action,
        *,
        slot="slot-glass",
        role="Vocal",
        key=None,
        show=None,
        screen=None,
        directory=None,
    ):
        data = {
            "bundle": show or bundle,
            "trust": trust,
            "slot": slot,
            "role": role,
            "action": action,
            "port": port,
            "unlock": key or unlock,
            "screen": str(out / ("mail-" + screen + ".png")) if screen else None,
        }
        result = subprocess.run(
            [binary],
            input=json.dumps(data).encode(),
            cwd=directory or player,
            capture_output=True,
            check=False,
            timeout=120 if screen else 15,
        )
        if result.returncode != 0:
            raise RuntimeError(f"Swift player process exited {result.returncode}")
        return json.loads(result.stdout)

    def deny(case, reason, action="offline", **kwargs):
        result = invoke(action, **kwargs)
        assert result == {"denied": reason}, (case, list(result), result.get("denied"))
        denials[case] = reason

    def review(role, line):
        title(owner, "Private note")
        owner.locator("#private-player").select_option(role)
        owner.locator("#private-slot").select_option("slot-glass")
        owner.locator("#private-text").fill(line)
        click(owner, "Review note")
        title(owner, "Review private note")
        expect(owner.locator("#diff")).to_contain_text("2 / Sea Glass")

    def lose(route):
        r = route.fetch()
        assert r.ok
        receipts.append(r.json())
        route.abort()

    with tempfile.TemporaryDirectory() as temp:
        base = Path(temp)
        binary = binary or compile_reader(base)
        player, other, store = base / "player", base / "other", base / "worker"
        for directory in [player, other, store]:
            directory.mkdir()
        approved = base / "grants.json"
        unlock = secret()
        other_code = secret()
        link = out / "mail-link.json"
        with service(store, player_link=link) as url:
            port = int(url.rsplit(":", 1)[1])
            repeat = command("Duplicate", slot="slot-glass")
            command("Publish", profile="brunch.synthetic/1")
            bundle = get(READ + "bundle")
            trust = get("/v1/key")
            assert json.loads(link.read_bytes()) == {
                "schema": "brunch.player-link/1",
                "port": port,
                "publisher": trust,
            }
            pin = bundle["manifest"]
            command("Cue", manifest=pin, sequence=0, preview=2, slot="slot-glass")
            stage = READ + "stage?challenge=" + str(uuid.uuid4())
            before = get(stage)["snapshot"]
            pairing = invoke("enroll", screen="pair")
            assert "fingerprint" in pairing, list(pairing)
            assert invoke("pair")["code"] == pairing["code"]
            assert invoke("enroll").get("fileError") == 516
            assert (
                invoke("enroll", directory=other, key=other_code)["code"]
                != pairing["code"]
            )
            deny("missing", "identity", "live")
            legacy = enroll(guitar, "Guitar")
            enroll(owner, "Mixer")
            owner.locator("#player-codes").fill(legacy + "\n" + pairing["code"])
            click(owner, "Review players")
            title(owner, "Review players")
            expect(owner.locator("#diff")).to_contain_text("Native player")
            expect(owner.locator("#diff")).to_contain_text(pairing["fingerprint"])
            owner.screenshot(path=out / "mail-owner.png", full_page=True)
            with owner.expect_download() as saved:
                click(owner, "Save public file")
            saved.value.save_as(approved)
            grant = json.loads(approved.read_bytes())
            assert grant["schema"] == "brunch.grants/2" and grant["players"] == [
                json.loads(legacy),
                json.loads(pairing["code"]),
            ]
        with service(store, port, note_grants=approved) as url:
            start(owner, "Mixer")
            review("Vocal", VOICE)
            expect(owner.locator("#diff")).to_contain_text(pairing["fingerprint"])
            owner.route("**" + PATH, lose, times=1)
            click(owner, "Send note")
            title(owner, "Check delivery")
        with service(store, port, note_grants=approved) as url:
            start(owner, "Mixer")
            title(owner, "Check delivery")
            with owner.expect_response(url + PATH) as retry:
                click(owner, "Retry delivery")
            title(owner, "Private note saved")
            receipts.append(retry.value.json())
            assert receipts[0] == receipts[1]
            click(owner, "Close")
            click(owner, "Private notes")
            review("Guitar", STRINGS)
            with owner.expect_response(url + PATH) as browser_write:
                click(owner, "Send note")
            title(owner, "Private note saved")
            receipts.append(browser_write.value.json())
            click(owner, "Close")
            assert get(READ + "bundle") == bundle and get(stage)["snapshot"] == before
            start(guitar, "Guitar")
            expect(guitar.locator(".private-line")).to_have_text(STRINGS)
            assert VOICE not in guitar.locator("body").text_content()
            click(guitar, "Close")
            deny("otherProfile", "identity", "live", directory=other, key=other_code)
            live = invoke("live", screen="live")
            assert live.get("digest") == digest(VOICE) and not live["offline"], (
                list(live),
                live.get("denied"),
                live.get("networkError"),
            )
            duplicate = invoke("live", slot=repeat, screen="repeat")
            assert duplicate["digest"] == "empty"
            assert live["copy"]["approval"] == get(READ + "note-grant")
        offline = invoke("offline", screen="offline")
        assert offline["offline"] and live["pid"] != offline["pid"]
        assert offline["copy"] == live["copy"] and offline["digest"] == digest(VOICE)
        assert invoke("offline", slot=repeat)["digest"] == "empty"
        deny("expired", "identity", "expired")
        deny("unlock", "encrypted profile", key=secret())
        deny("wrongView", "identity", role="Mixer")
        assert invoke("offline", role="Guitar").get("fileError") == 260
        forged = {**bundle, "body": bundle["body"] + " "}
        deny("forged", "signature", show=forged)
        (profile,) = (player / "profile").glob("*.sealed")
        assert profile.stat().st_mode & 0o777 == 0o600
        raw = profile.read_bytes()
        assert all(
            s.encode() not in raw for s in [VOICE, unlock, STRINGS, pairing["code"]]
        )
        profile.write_bytes(raw[:-1] + bytes([raw[-1] ^ 1]))
        deny("modified", "encrypted profile")
        profile.write_bytes(raw)
        with service(store, port, note_grants=approved) as url:
            command("SetTempo", slot="slot-glass", bpm=108)
            command("Publish", profile="brunch.synthetic/1", basedOn=pin)
            incoming = get(READ + "candidate")
            command("Rebase", loaded=pin, incoming=incoming["manifest"], sequence=1)
            assert get(READ + "bundle") == incoming
            deny("publication", "identity", show=incoming)
            deny("revoked", "identity", "live")
            deny("cleared", "slot")
        writes = [json.loads(x)["command"] for x in traffic if "SealNote" in x]
        assert len(writes) == 3 and writes[0] == writes[1] and writes[1] != writes[2]
        assert (
            writes[0]["payload"]["format"] == "brunch.sealed/2"
            and "format" not in writes[2]["payload"]
        )
        markers = ["Sunlit harbor", "Silver bridge", unlock, other_code]
        assert not any(k in s for k in markers for s in traffic)
        for path in store.glob("*.sqlite*"):
            raw = path.read_bytes()
            assert not any(k.encode() in raw for k in markers)
        with closing(sqlite3.connect(store / "studio.sqlite")) as db:
            assert db.execute("SELECT rev FROM actors WHERE id='mail'").fetchone() == (
                2,
            )
            assert db.execute(
                "SELECT count(*) FROM events WHERE target='mail'"
            ).fetchone() == (2,)
            counts = db.execute(
                "SELECT state,count(*) FROM feed_outbox WHERE target='mail' GROUP BY state"
            ).fetchall()
            assert counts == [("confirmed", 2)]
        for p in pages:
            p.context.close()
        assert not errors
        views = {
            k: v["visible"]
            for k, v in [
                ("pair", pairing),
                ("live", live),
                ("repeat", duplicate),
                ("offline", offline),
            ]
        }
        evidence = {
            "before": before,
            "bundle": bundle,
            "next": incoming,
            "trust": trust,
            "sibling": repeat,
            "fingerprint": pairing["fingerprint"],
            "commands": writes,
            "receipts": receipts,
            "effects": counts,
            "denied": denials,
            "views": views,
            "live": live,
            "offline": offline,
            "duplicate": duplicate,
        }
        encoded = json.dumps(evidence, indent=2)
        assert unlock not in encoded and other_code not in encoded
        (out / "mail.json").write_text(encoded + "\n")
        assert all(s in " ".join(views["pair"]) for s in ("Vocal", "public code"))
        for key in ["live", "offline", "repeat"]:
            text = " ".join(views[key])
            assert "Vocal" in text and "Sea Glass" in text
            assert ("Sunlit harbor" in text) == (key != "repeat")
            assert ("Offline copy" in text) == (key == "offline")
            assert ("No private note" in text) == (key == "repeat")
        report["results"].update(
            mail_pair=1, mail_receive=1, mail_offline=1, mail_display=1
        )
