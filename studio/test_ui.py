"""Use Chromium and a real Bitparty worker with a fresh synthetic workspace."""

import datetime as dt
import hashlib
import json
import os
import sqlite3
import subprocess
import sys
import tempfile
import time
import uuid
from contextlib import closing, contextmanager
from pathlib import Path

import handler_test
import private_player
import state_test
from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "assess"))
from host import fingerprint, source, ui_source

HERE = ROOT / "studio"
flags = [
    "--use-mock-keychain",
    "--password-store=basic",
    "--disable-background-timer-throttling",
    "--disable-backgrounding-occluded-windows",
    "--disable-renderer-backgrounding",
]


@contextmanager
def service(
    storage,
    port=0,
    *,
    directory_owner=False,
    venue_history=False,
    note_grants=None,
    player_link=None,
):
    proc = subprocess.Popen(
        [
            sys.executable,
            "-B",
            str(HERE / "serve.py"),
            "--store",
            storage,
            "--port",
            str(port),
            *(["--note-grants", str(note_grants)] if note_grants else []),
            *(["--player-link", str(player_link)] if player_link else []),
            *(["--directory-owner"] if directory_owner else []),
            *(["--venue-history"] if venue_history else []),
        ],
        stdout=subprocess.PIPE,
        text=True,
        cwd=ROOT,
    )
    try:
        url = proc.stdout.readline().strip()
        assert url.startswith("http://127.0.0.1:"), url
        yield url
    finally:
        proc.terminate()
        proc.wait(timeout=5)
        proc.stdout.close()


def held_cue(page, state, shot, click, text):
    """Hold a real committed response. The two consecutive mixes can sound identical."""
    replies = []
    before = state()

    def hold(route):
        replies.append(route)
        page.evaluate("window.cueRequestHeld = true")

    page.route("**/commands", hold, times=1)
    click("Advance")
    page.wait_for_function("() => window.cueRequestHeld === true")
    (route,) = replies
    response = route.fetch()
    try:
        command = route.request.post_data_json["command"]
        receipt = response.json()
        assert (
            response.ok
            and command["action"] == "Cue"
            and receipt["status"] == "committed"
        )
        assert receipt["operation_id"] == command["operation_id"]
        saved = state()
        assert saved["revision"] == before["revision"] + 1 == receipt["revision"]
        assert saved["state"]["show_seq"] == before["state"]["show_seq"] + 1
        assert (
            saved["state"]["active"]["slot"]["id"]
            == command["payload"]["slot"]
            == "slot-glass"
        )
        previews = page.locator("#inspect button[data-slot]")
        assert previews.count() == 3
        assert previews.evaluate_all("(items)=>items.every(b=>b.disabled)")
        assert page.get_by_role("button", name="Advance", exact=True).is_disabled()
        text("#status", "Advancing")
        text("#revision", "r" + str(before["revision"]) + " /")
        shot("scene-pending")
    finally:
        route.fulfill(response=response)
    text("#status", "Cue committed at r" + str(saved["revision"]))
    text("#inspect", "Controller sequence" + str(saved["state"]["show_seq"]))
    expect(page.get_by_role("button", name="Advance", exact=True)).to_have_count(0)
    assert previews.evaluate_all(
        "(items)=>items.length===3 && items.every(b=>!b.disabled)"
    )
    assert state()["revision"] == saved["revision"]
    return {
        "before": before["revision"],
        "after": saved["revision"],
        "sequence": saved["state"]["show_seq"],
        "slot": command["payload"]["slot"],
        "receipt": receipt,
        "blockedPreviews": 3,
    }


def run(browser, store, out, report):
    stack = []
    context = browser.new_context(
        viewport={"width": 1320, "height": 856}, reduced_motion="reduce"
    )
    page = context.new_page()
    page.set_default_timeout(4500)
    page.on("pageerror", lambda e: stack.append(str(e)))
    page.on(
        "console",
        lambda m: stack.append(m.text) if "Content Security Policy" in m.text else None,
    )

    def click(title):
        page.get_by_role("button", name=title, exact=True).click()

    def shot(name):
        page.screenshot(path=out / (name + ".png"), full_page=True)

    def state(scope="brunch", target="set"):
        response = page.request.get(
            f"{url}/v1/workspaces/{scope}/actors/{target}", headers={"X-Studio": "1"}
        )
        assert response.ok
        return response.json()

    def text(selector, value):
        expect(page.locator(selector)).to_contain_text(value)

    def apply(title):
        before = page.locator("#revision").text_content()
        click(title)
        expect(page.locator("#review")).to_be_visible()
        click("Apply")
        expect(page.locator("#review")).to_be_hidden()
        page.wait_for_function(
            "rev=>document.querySelector('#revision').textContent!==rev", arg=before
        )
        assert "error" not in (page.locator("#status").get_attribute("class") or "")

    def passed(name, facts):
        report["results"][name] = 1
        report["observations"][name] = facts
        print(name, facts, flush=True)

    def compare_song(tab):
        expect(tab.locator("#mode")).to_have_text("Read only")
        expect(tab.locator("#inspect h2")).to_have_text("Sea Glass")
        expect(tab.locator("#slot")).to_have_text(copy)
        values = tab.locator("tr").evaluate_all(
            "rows=>rows.map(row=>Array.from(row.cells,cell=>cell.textContent))"
        )
        assert values[:4] == [
            ["Revision", "r2", "r3"],
            ["Position", "2", "2"],
            ["Guitar reverb", "15%", "50%"],
            ["Vocal reverb", "8%", "8%"],
        ], values
        assert not tab.locator("input,dialog,#retry").count()
        return values

    try:
        with service(store) as url:
            port = int(url.rsplit(":", 1)[1])
            page.goto(url)
            text("#inspect", "Sea Glass")
            page.evaluate("navigator.serviceWorker.ready.then(()=>true)")
            page.wait_for_function("navigator.serviceWorker.controller !== null")
            assert state()["revision"] == 0
            publisher = page.request.get(url + "/v1/key", headers={"X-Studio": "1"})
            assert publisher.status == 200 and len(publisher.json()) == 32
            (out / "publisher.json").write_text(json.dumps(publisher.json()))
            shot("01-start")
            click("Duplicate")
            text("#diff", "Live changes")
            assert state()["revision"] == 0
            click("Cancel")
            apply("Duplicate")
            copies = state()["state"]["rows"]
            copy = copies[2]["id"]
            assert copies[1]["id"] != copy
            assert copies[1]["pin"] == copies[2]["pin"]
            apply("Move up")
            assert state()["state"]["rows"][1]["id"] == copy
            click("Trace")
            click("Set breakpoint")
            text("#mode", "Breakpoint armed")
            click("Structure")
            page.locator(f'[data-node="{copy}"]').click()
            page.fill("#wet", "50")
            apply("Review mix")
            text("#mode", "Paused")
            click("Trace")
            text("#inspect", "target.inbox")
            v = state()
            assert v["pending"] == 1 and v["state"]["rows"][1]["guitar"] == 15
            assert [e["step"] for e in v["trace"][-4:]] == [
                "outbox",
                "edge.inbox",
                "edge.outbox",
                "target.inbox",
            ]
            assert state("home", "room")["paused"] is False
            expect(page.locator(".history-link")).to_have_count(0)
            shot("02-breakpoint")
            click("Step")
            text("#inspect", "committed")
            v = state()
            guitar = [r["guitar"] for r in v["state"]["rows"]]
            assert guitar == [15, 50, 15] and all(
                r["vocal"] == 8 for r in v["state"]["rows"]
            )
            assert v["pending"] == 0 and v["paused"] and v["revision"] == 3
            click("Replay")
            text("#replay", "External effects")
            text("#replay", "50%")
            shot("03-replay")
            with context.expect_page() as opened:
                page.locator(".history-link").click()
            saved = opened.value
            edit_link = saved.url
            assert "/history.html#brunch/set/" in edit_link
            song_fields = compare_song(saved)
            saved.screenshot(path=out / "24-edited-copy.png", full_page=True)
            saved.close()
            assert state() == v
            click("Resume")
            text("#mode", "Local sandbox")
            click("Tests")
            text("#inspect", "Matched")
            page.locator(f'[data-node="{copy}"]').click()
            click("Run assertion")
            text("#assertion", "Passed")
            shot("04-assertion")
            click("Structure")
            page.locator(f'[data-node="{copy}"]').click()
            shot("05-mix")
            passed(
                "duplicate",
                {
                    "order": [r["id"] for r in v["state"]["rows"]],
                    "guitar": guitar,
                    "vocal": 8,
                    "applied_revision": v["revision"],
                    "trace": v["trace"][-5:],
                },
            )
            apply("Publish show")
            first_plan = state()["state"]["published"]["body"]["inputs"]
            assert first_plan["profile"] == "brunch.synthetic/1"
            assert [
                (line["id"], line["source"], line["strip"])
                for line in first_plan["lines"]
            ] == [("brunch.guitar", "A", 1), ("brunch.vocal", "B", 2)]
            click("Rehearsal")
            click("Preview 1 / Cedar Street")
            click("Advance")
            text("#surface", "Current / show r4")
            click("Preview 2 / Sea Glass")
            text("#surface", "96 BPM")
            click("Structure")
            page.locator(f'[data-node="{copy}"]').click()
            click("Open chart")
            page.fill("#tempo", "92")
            apply("Set tempo")
            click("Brunch")
            apply("Publish show")
            click("Rehearsal")
            text("#inspect", "Stale preview")
            click("Advance")
            text("#status", "Revision changed")
            assert state()["state"]["active"]["slot"]["bpm"] == 104
            shot("06-stale")
            apply("Review revision")
            click("Preview 2 / Sea Glass")
            text("#surface", "92 BPM")
            with page.expect_download() as download:
                click("Export show")
            download.value.save_as(out / "show.json")
            signed = json.loads((out / "show.json").read_text())
            assert signed["publicKey"] == publisher.json()
            pinned = json.loads(signed["body"])
            assert pinned["inputs"] == first_plan
            assert [r["guitar"] for r in pinned["rows"]] == [15, 50, 15]
            assert [r["bpm"] for r in pinned["rows"]] == [104, 92, 96]
            context.set_offline(True)
            page.reload()
            text("#mode", "Offline")
            text("#surface", "92 BPM")
            text("#inspect", "Verified show")
            expect(page.get_by_role("button", name="Advance")).to_be_disabled()
            shot("07-offline")
            page.evaluate("""() => {
                const record = JSON.parse(localStorage.getItem('studio/1/bundle'));
                record.body=record.body.replace('Sea Glass','Bad Chart');
                localStorage.setItem('studio/1/bundle',JSON.stringify(record));
            }""")
            page.reload()
            text("#mode", "Unverified")
            text("#status", "Invalid show signature")
            expect(page.locator("#surface")).to_be_empty()
            page.evaluate(
                "r=>localStorage.setItem('studio/1/bundle',JSON.stringify(r))", signed
            )
            page.reload()
            text("#mode", "Offline")
        # Reopen the real worker using the same store, then reconcile the offline preview.
        with service(store, port) as url:
            context.set_offline(False)
            click("Reconnect")
            text("#mode", "Local sandbox")
            click("Advance")
            text("#surface", "Current / show r7")
            v = state()["state"]
            assert v["active"]["slot"]["id"] == copy
            assert (
                v["active"]["slot"]["bpm"] == 92 and v["active"]["slot"]["guitar"] == 50
            )
            assert v["active"]["manifest"] == signed["manifest"]
            assert v["active"]["revision"] == pinned["revision"]
            live = state()
            historical = browser.new_page()
            requests = []
            historical.on("pageerror", lambda e: stack.append(str(e)))
            historical.on("request", lambda req: requests.append((req.method, req.url)))
            historical.goto(edit_link)
            assert compare_song(historical) == song_fields
            historical.locator('[data-node="before"]').click()
            expect(historical.locator("table")).not_to_contain_text("50%")
            historical.locator('[data-node="after"]').click()
            expect(historical.locator("table")).not_to_contain_text("15%")
            historical.keyboard.press("j")
            assert compare_song(historical) == song_fields
            historical.close()
            assert live == state() and live["revision"] > 3
            assert all(
                method == "GET" and path.startswith(url + "/")
                for method, path in requests
            )
            assert sum("/history/" in path for _, path in requests) == 1
            passed(
                "compareView",
                {
                    "fields": song_fields,
                    "live": live["revision"],
                    "requests": len(requests),
                    "writes": 0,
                },
            )
            shot("08-mixer")
            click("Guitar")
            text("#surface", "morning")
            click("Vocal")
            text("#surface", "Pale morning")
            click("Mixer")
            click("Preview 3 / Sea Glass")
            click("Advance")
            text("#surface", "Guitar 15%")
            assert state()["state"]["show_seq"] == 3
            passed(
                "pinned",
                {
                    "show": pinned["revision"],
                    "manifest": signed["manifest"],
                    "sequence": 3,
                    "active_bpms": [104, 92, 96],
                    "stale_applied": False,
                },
            )
            click("Structure")
            page.locator('[data-node="slot-glass"]').click()
            click("Open chart")
            page.fill("#word", "blue")
            apply("Insert word")
            v = state()["state"]
            chart = v["charts"]["glass"]
            assert chart["words"][2] == {"id": "glass.w1", "text": "morning"}
            assert chart["chords"] == {"glass.w1": "G"}
            apply("Delete word")
            text("#inspect", "needs a new anchor")
            shot("09-orphan")
            v = state()["state"]
            assert v["orphans"] == [{"chord": "G", "id": "glass.w1", "song": "glass"}]
            assert (
                v["published"]["body"] == pinned
                and v["active"]["slot"] == pinned["rows"][2]
            )
            apply("Reattach G")
            assert state()["state"]["orphans"] == []
            passed(
                "anchors",
                {
                    "word": "glass.w1",
                    "chord": "G",
                    "orphan_detected": True,
                    "reattached": True,
                },
            )
            click("Brunch")
            page.locator('[data-node="root"]').click()
            apply("Add song")
            apply("Remove from set")
            assert len(state()["state"]["rows"]) == 3
            page.select_option("#scope", "home")
            text("#inspect", "Studio thermostat")
            page.fill("#degrees", "23")
            apply("Review target")
            assert state("home", "room")["state"]["target"] == 23
            click("Tests")
            click("Run assertion")
            text("#assertion", "Passed")
            click("Handler")
            for kind in ["Input", "Double", "Return"]:
                click("Add actor")
                apply(kind)
            expect(page.locator("[data-node]")).to_have_count(3)
            for src, dest in [("Input", "Double"), ("Double", "Return")]:
                for selector, name in [("#from", src), ("#to", dest)]:
                    opt = page.locator(selector + " option").filter(has_text=name).first
                    page.select_option(selector, opt.get_attribute("value"))
                apply("Connect")
            click("Test draft")
            text("#result", "Draft result 10")
            apply("Publish handler")
            apply("Run published")
            text("#result", "Saved result 10")
            shot("10-logic")
            click("Structure")
            click("List")
            page.keyboard.press("j")
            expect(page.locator("[data-node][aria-pressed=true]")).to_have_count(1)
            click("Scene")
            shot("11-home")
            passed(
                "shared",
                {
                    "roots": 2,
                    "nodes": 3,
                    "edges": 2,
                    "input": 5,
                    "published_result": 10,
                    "reduced_motion": True,
                },
            )
            expect(page.locator("#monitor")).not_to_be_checked()
            page.locator("#monitor").click()
            click("Apply")
            click("Test a lower target")
            text("#diff", "Live changes")
            assert state("home", "room")["state"]["target"] == 23
            click("Dismiss")
            page.reload()
            expect(page.locator("#monitor")).to_be_checked()
            expect(
                page.get_by_role("button", name="Test a lower target")
            ).to_have_count(0)
            page.fill("#degrees", "24")
            apply("Review target")
            click("Test a lower target")
            second = context.new_page()
            second.goto(url + "/#home/Structure")
            second.fill("#degrees", "25")
            second.get_by_role("button", name="Review target").click()
            second.get_by_role("button", name="Apply").click()
            expect(second.locator("#status")).to_contain_text("committed")
            second.close()
            click("Apply")
            text("#status", "Revision changed")
            assert state("home", "room")["state"]["target"] == 25
            page.locator("#monitor").click()
            click("Apply")
            page.reload()
            expect(page.locator("#monitor")).not_to_be_checked()
            body = {
                "op": "test",
                "target": "room",
                "command": {"action": "SetTarget", "capability": "administration"},
            }
            resp = page.request.post(
                url + "/v1/workspaces/home/commands",
                headers={"X-Studio": "1", "Origin": url},
                data=body,
            )
            assert resp.status == 400
            resp = page.request.post(
                url + "/v1/workspaces/home/commands",
                headers={"X-Studio": "1", "Origin": "https://invalid.example"},
                data=body,
            )
            assert resp.status == 403
            passed(
                "proposal",
                {
                    "dismissed": True,
                    "drift_rejected": True,
                    "persisted_opt_out": True,
                    "unknown_grant_rejected": True,
                },
            )
            click("Trace")
            link = page.locator(".history-link")
            # The most recent target edit was rejected. Only a committed change
            # from the earlier commands list can have a before/after link.
            text("#inspect", "VersionConflict")
            expect(link).to_have_count(0)
            click("SetTarget / committed / r3")
            expect(link).to_be_visible()
            thermostat = link.evaluate("a=>a.href")
            assert "/history.html#home/room/" in thermostat
            live = state("home", "room")
            small = browser.new_page(
                viewport={"width": 375, "height": 812}, reduced_motion="reduce"
            )
            small.on("pageerror", lambda e: stack.append(str(e)))
            small.goto(thermostat)
            expect(small.locator("table")).to_contain_text("24 °C")
            expect(small.locator("table")).to_contain_text("25 °C")
            small.get_by_role("button", name="List", exact=True).click()
            small.keyboard.press("j")
            expect(small.locator("table")).not_to_contain_text("25 °C")
            small.keyboard.press("k")
            expect(small.locator("table")).to_contain_text("25 °C")
            assert small.evaluate("document.documentElement.scrollWidth<=375")
            small.screenshot(path=out / "25-room-comparison.png", full_page=True)

            def unavailable():
                expect(small.locator("#inspect h2")).to_have_text("Change unavailable")
                expect(small.locator("#workspace")).to_be_hidden()
                assert not small.locator(
                    "button,dialog,table,input,[data-node]"
                ).count()

            for bad_link in (
                thermostat.replace("home/room", "brunch/set"),
                thermostat[:-1] + ("1" if thermostat.endswith("0") else "0"),
                thermostat + "/extra",
            ):
                small.goto("about:blank")
                small.goto(bad_link)
                unavailable()

            def substitute(route):
                original = route.fetch()
                data = original.json()
                data["after"]["target"] = 26
                route.fulfill(response=original, json=data)

            small.route("**/history/**", substitute)
            small.goto("about:blank")
            small.goto(thermostat)
            unavailable()
            small.screenshot(path=out / "26-mismatched-comparison.png", full_page=True)
            small.close()
            assert live == state("home", "room")
            passed(
                "compareGuard",
                {"before": 24, "after": 25, "invalid": 4, "width": 375, "writes": 0},
            )
            page.select_option("#scope", "brunch")
            text("#inspect", "Sea Glass")
            # Keep the signed export and the 104/96/92 regression on their original revisions.
            page.locator(f'[data-node="{copy}"]').click()
            click("Trace")
            page.fill("#break-value", "50")
            click("Set breakpoint")
            text("#track", "SetReverb=50")
            click("Structure")
            page.locator(f'[data-node="{copy}"]').click()
            page.fill("#wet", "49")
            apply("Review mix")
            before = state()
            assert before["state"]["rows"][1]["guitar"] == 49 and not before["paused"]
            assert before["breakpoint"] == "SetReverb=50"
            page.fill("#wet", "50")
            apply("Review mix")
            text("#mode", "Paused")
            click("Trace")
            text("#inspect", "target.inbox")
            expect(page.locator("#break-value")).to_have_value("50")
            paused = state()
            assert paused["revision"] == before["revision"] and paused["pending"] == 1
            assert (
                paused["state"] == before["state"]
                and paused["trace"][-1]["step"] == "target.inbox"
            )
            shot("13-condition")
            click("Step")
            text("#inspect", "committed")
            click("Resume")
            text("#mode", "Local sandbox")
            done = state()
            assert done["revision"] == before["revision"] + 1 and done["pending"] == 0
            assert done["state"]["rows"][1]["guitar"] == 50
            passed(
                "breakDisplay",
                {
                    "condition": paused["breakpoint"],
                    "earlier": before["revision"],
                    "after": done["revision"],
                    "trace": done["trace"][-5:],
                },
            )
            click("Tests")
            page.locator(f'[data-node="{copy}"]').click()
            text("#assertion", "Earlier revision")
            page.fill("#test-expected", "49")
            click("Run assertion")
            text("#assertion", "Failed")
            failure = state()["assertion"]
            assert (failure["actual"], failure["expected"], failure["result"]) == (
                50,
                49,
                "fail",
            )
            # A new browser profile cannot inherit this page's cache or latest-change object.
            new = browser.new_page()
            try:
                new.goto(url + "/#brunch/Tests")
                new.locator(f'[data-node="{copy}"]').click()
                expect(new.locator("#assertion")).to_contain_text("Failed")
                new.evaluate("""() => localStorage.setItem('studio/1/brunch/set/test/assertion',
                    JSON.stringify({pass:true,actual:49,expected:49,cmd:{operation_id:'invented'}}))""")
                new.reload()
                new.locator(f'[data-node="{copy}"]').click()
                expect(new.locator("#assertion")).to_contain_text("Failed")
                new.screenshot(path=out / "14-failure.png", full_page=True)
            finally:
                new.close()
            page.fill("#test-expected", "50")
            text("#assertion", "Values changed")
            click("Run assertion")
            text("#assertion", "Passed")
            result = state()
            assert (
                result["assertion"]["effects"] == 0
                and result["assertion"]["result"] == "pass"
            )
            assert {k: v for k, v in result.items() if k != "assertion"} == {
                k: v for k, v in done.items() if k != "assertion"
            }
            fresh = browser.new_page()
            try:
                fresh.goto(url + "/#brunch/Tests")
                expect(fresh.locator("#assertion")).to_contain_text("Other slot")
                fresh.locator(f'[data-node="{copy}"]').click()
                expect(fresh.locator("#assertion")).to_contain_text("Passed")
                fresh.locator("#assertion summary").click()
                expect(fresh.locator("#assertion")).to_contain_text(
                    result["assertion"]["operation"]
                )
                fresh.screenshot(path=out / "15-persisted.png", full_page=True)
            finally:
                fresh.close()
            passed(
                "recoverTests",
                {
                    "earlier": done["assertion"],
                    "failed": failure,
                    "passed": result["assertion"],
                    "revision": done["revision"],
                    "newProfiles": 2,
                },
            )
            click("Structure")
            page.set_viewport_size({"width": 390, "height": 850})
            shot("12-mobile")
            assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
            assert not stack, stack
            # Stop the disposable worker before damaging a single accepted row.
            page.set_viewport_size({"width": 1320, "height": 856})
            click("Trace")
            click("Pause")
            text("#mode", "Paused")
            click("Structure")
            page.locator(f'[data-node="{copy}"]').click()
            page.fill("#wet", "46")
            click("Review mix")
            click("Apply")
            text("#status", "Queued.")
            pending = state()
            assert pending["pending"] == 1 and pending["state"] == done["state"]
            op = pending["trace"][-1]["operation_id"]
        database = sqlite3.connect(
            (Path(store) / "studio.sqlite").as_uri() + "?mode=rw", uri=True
        )
        try:
            with database:
                command = json.loads(
                    database.execute(
                        "SELECT input FROM work WHERE op=? AND phase=0", (op,)
                    ).fetchone()[0]
                )
                assert command["payload"]["wet"] == 46
                damaged = json.dumps(command, separators=(",", ":")).replace(
                    '"wet":46', '"wet":91'
                )
                assert json.loads(damaged)["payload"]["wet"] == 91
                assert (
                    database.execute(
                        "UPDATE work SET input=? WHERE op=? AND phase=0", (damaged, op)
                    ).rowcount
                    == 1
                )
        finally:
            database.close()
        with service(store, port) as url:
            page.goto(url + "/#brunch/Trace")
            page.reload()
            text("#mode", "Paused")
            click("Resume")
            text("#quarantine", "The saved command was damaged.")
            text("#revision", "0 pending / 1 quarantined")
            text('[data-node="outbox"]', "PoisonedInput")
            for phase in ("edge.inbox", "edge.outbox", "target.inbox"):
                text(f'[data-node="{phase}"]', "Skipped")
            shot("16-rejected")
            text("#quarantine", op)
            text("#status", "The saved command was damaged.")
            text("#mode", "Local sandbox")
            receipt = page.request.get(
                url + "/v1/receipts/" + op + "?scope=brunch", headers={"X-Studio": "1"}
            )
            assert (
                receipt.ok
                and receipt.json()["status"] == "rejected"
                and receipt.json()["error"] == "PoisonedInput"
            )
            first = state()
            assert first["pending"] == 0 and first["state"] == done["state"]
            assert first["revision"] == done["revision"]
            assert first["trace"][-1]["error"] == "PoisonedInput"
            assert "quarantine" not in state("home", "room")
            click("Structure")
            page.locator(f'[data-node="{copy}"]').click()
            page.fill("#wet", "47")
            apply("Review mix")
            click("Trace")
            page.reload()
            text("#quarantine", op)
            text("#inspect", "committed")
            after = state()
            assert (
                after["revision"] == done["revision"] + 1
                and after["state"]["rows"][1]["guitar"] == 47
            )
            assert (
                after["quarantine"] == first["quarantine"]
                and after["quarantine"]["count"] == 1
            )
            assert not stack, stack
            shot("17-isolated")
            passed(
                "faultDisplay",
                {
                    "original": 46,
                    "altered": 91,
                    "held": 50,
                    "reviewed": 47,
                    "quarantine": after["quarantine"],
                },
            )
        # Age only an accepted operation in a stopped disposable store. There
        # is no runtime clock switch, API override or change to the system clock.
        with tempfile.TemporaryDirectory() as temp:
            with service(temp) as url:
                test_port = int(url.rsplit(":", 1)[1])
                page.goto(url)
                text("#inspect", "Sea Glass")
                click("Trace")
                click("Pause")
                text("#mode", "Paused")
                click("Structure")
                page.locator('[data-node="slot-glass"]').click()
                page.fill("#wet", "58")
                apply("Review mix")
                text("#status", "Queued.")
                queued = state()
                assert queued["pending"] == 1 and queued["revision"] == 0
                expired_op = queued["trace"][-1]["operation_id"]
            database = sqlite3.connect(
                (Path(temp) / "studio.sqlite").as_uri() + "?mode=rw", uri=True
            )
            try:
                with database:
                    original, admitted = database.execute(
                        "SELECT input,admitted_ms FROM work WHERE scope='brunch' AND op=? AND phase=0",
                        (expired_op,),
                    ).fetchone()
                    command = json.loads(original)
                    assert command["payload"]["wet"] == 58 and admitted > 600_000
                    assert (
                        database.execute(
                            "UPDATE work SET admitted_ms=admitted_ms-600000 WHERE scope='brunch' AND op=? AND phase=0",
                            (expired_op,),
                        ).rowcount
                        == 1
                    )
            finally:
                database.close()
            with service(temp, test_port) as url:
                page.goto(url + "/#brunch/Trace")
                page.reload()
                text("#mode", "Paused")
                click("Resume")
                text("#quarantine", "The ten-minute limit passed.")
                text("#quarantine", expired_op)
                text("#status", "Review the change again.")
                text("#revision", "0 pending / 1 quarantined")
                text('[data-node="outbox"]', "Expired")
                for phase in ("edge.inbox", "edge.outbox", "target.inbox"):
                    text(f'[data-node="{phase}"]', "Skipped")
                shot("30-expired")
                r = page.request.get(
                    url + "/v1/receipts/" + expired_op + "?scope=brunch",
                    headers={"X-Studio": "1"},
                )
                receipt = r.json()
                assert (
                    r.ok
                    and receipt["status"] == receipt["phase"] == "expired"
                    and receipt["error"] == "Expired"
                    and receipt["digest"] is None
                )
                before_retry = state()
                assert (
                    before_retry["state"] == queued["state"]
                    and before_retry["revision"] == 0
                )
                retry = page.request.post(
                    url + "/v1/workspaces/brunch/commands",
                    headers={"X-Studio": "1", "Origin": url},
                    data={"op": "send", "command": command},
                )
                assert (
                    retry.status == 409
                    and retry.json() == receipt
                    and state() == before_retry
                )
                click("Structure")
                page.locator('[data-node="slot-glass"]').click()
                page.fill("#wet", "39")
                apply("Review mix")
                fresh = state()
                assert (
                    fresh["revision"] == 1
                    and fresh["state"]["rows"][1]["guitar"] == 39
                    and fresh["trace"][-1]["operation_id"] != expired_op
                    and fresh["quarantine"] == before_retry["quarantine"]
                )
                passed(
                    "expiryDisplay",
                    {
                        "receipt": receipt,
                        "agedByMs": 600_000,
                        "prior": queued["state"]["rows"][1]["guitar"],
                        "held": before_retry["state"]["rows"][1]["guitar"],
                        "fresh": 39,
                        "retryStatus": retry.status,
                        "retryChanged": False,
                    },
                )
        # A separate key, database and browser origin keep the original show unchanged.
        with tempfile.TemporaryDirectory() as temp, service(temp) as url:
            page.goto(url)
            text("#inspect", "Sea Glass")
            page.evaluate("navigator.serviceWorker.ready.then(()=>true)")
            page.wait_for_function("navigator.serviceWorker.controller !== null")
            assert state()["revision"] == 0
            publisher = page.request.get(url + "/v1/key", headers={"X-Studio": "1"})
            assert publisher.ok and len(publisher.json()) == 32
            (out / "scene-publisher.json").write_text(json.dumps(publisher.json()))
            apply("Duplicate")
            copy = state()["state"]["rows"][2]["id"]
            click("Mixer scene")
            text("#inspect", "Safe default")
            page.select_option("#mix-layer", "show")
            page.fill("#mix-gain", "-18")
            click("Review gain")
            text("#diff", "Show default · Guitar · -18.0 dB")
            assert state()["revision"] == 1
            click("Cancel")
            apply("Review gain")
            page.select_option("#mix-mute", "true")
            apply("Review mute")
            page.select_option("#mix-layer", "slot")
            text("#inspect", "Show-18.0 dB")
            text("#inspect", "ShowMuted")
            page.fill("#mix-gain", "0")
            click("Review gain")
            text("#diff", "Occurrence 3 · Sea Glass · Guitar · 0.0 dB")
            click("Cancel")
            apply("Review gain")
            page.select_option("#mix-mute", "false")
            apply("Review mute")
            text("#inspect", "OccurrenceUnmuted")
            text("#inspect", "Occurrence0.0 dB")
            shot("18-override")
            apply("Reset gain")
            text("#inspect", "Show-18.0 dB")
            text("#inspect", "OccurrenceUnmuted")
            shot("19-inherit")
            apply("Reset mute")
            text("#inspect", "ShowMuted")
            assert "mix" not in state()["state"]["slots"][2]
            page.fill("#mix-gain", "0")
            apply("Review gain")
            page.select_option("#mix-mute", "false")
            apply("Review mute")
            page.select_option("#mix-line", "brunch.vocal")
            text("#inspect", "Safe default-12.0 dB")
            text("#inspect", "Safe defaultUnmuted")
            page.reload()
            page.locator(f'[data-node="{copy}"]').click()
            click("Mixer scene")
            text("#inspect", "Occurrence0.0 dB")
            text("#inspect", "OccurrenceUnmuted")
            click("Back to song")
            apply("Publish show")
            click("Rehearsal")
            click("Preview 2 / Sea Glass")
            advancing = held_cue(page, state, shot, click, text)
            text("#surface", "Guitar · -18.0 dB · Muted")
            click("Preview 3 / Sea Glass")
            click("Advance")
            text("#surface", "Guitar · 0.0 dB · Unmuted")
            duplicate = state()
            assert duplicate["state"]["show_seq"] == advancing["sequence"] + 1
            assert duplicate["state"]["active"]["slot"]["id"] == copy
            assert duplicate["revision"] == advancing["after"] + 1
            passed("scenePending", {**advancing, "duplicate": copy})
            with page.expect_download() as download:
                click("Export show")
            download.value.save_as(out / "scene-show.json")
            signed = json.loads((out / "scene-show.json").read_text())
            assert signed["publicKey"] == publisher.json()
            body = json.loads(signed["body"])
            assert body["schema"] == "bandplan.show/2"
            assert body["mix"] == {
                "defaults": {"brunch.guitar": {"gainTenthsDb": -180, "mute": True}},
                "slots": {copy: {"brunch.guitar": {"gainTenthsDb": 0, "mute": False}}},
            }
            context.set_offline(True)
            page.reload()
            text("#surface", "Guitar · 0.0 dB · Unmuted")
            text("#surface", "Vocal · -12.0 dB · Unmuted")
            shot("20-scene-offline")
            assert not stack, stack
            passed(
                "sceneEditor",
                {"manifest": signed["manifest"], "copy": copy, "mix": body["mix"]},
            )
            context.set_offline(False)
            click("Reconnect")
            text("#mode", "Local sandbox")
            click("Structure")
            text("#inspect", "Sea Glass")
            expect(page.get_by_role("button", name="Undo last edit")).to_have_count(0)
            base = state()
            assert base["state"]["active"]["slot"]["id"] == copy
            page.locator(f'[data-node="{copy}"]').click()
            page.fill("#wet", "50")
            apply("Review mix")
            edited = state()
            assert edited["state"]["rows"][2]["guitar"] == 50
            page.reload()
            click("Undo last edit")
            text("#diff", "3 · Sea Glass")
            text("#diff", "50% → 15%")
            text("#diff", copy)
            text("#diff", "Occurrence → Gig default")
            text("#diff", "published show and current cue stay unchanged")
            shot("27-undo-review")
            click("Cancel")
            assert state() == edited
            apply("Undo last edit")
            page.reload()
            text("#inspect", "Sea Glass")
            expect(page.get_by_role("button", name="Undo last edit")).to_have_count(0)
            restored = state()
            assert restored["state"] == base["state"]
            assert restored["revision"] == base["revision"] + 2
            assert restored["trace"][-1]["action"] == "UndoDraft"
            assert restored["trace"][-1]["step"] == "committed"
            click("Trace")
            with context.expect_page() as comparison:
                page.locator(".history-link").click()
            history = comparison.value
            expect(history.locator("#slot")).to_have_text(copy)
            row = history.locator("tr").filter(has_text="Guitar reverb")
            expect(row.locator("td")).to_have_text(["50%", "15%"])
            history.screenshot(path=out / "28-undo-comparison.png", full_page=True)
            history.close()
            assert state() == restored
            passed(
                "undoReview",
                {
                    "original": edited["undo"]["operation"],
                    "reversal": restored["trace"][-1]["operation_id"],
                    "show": restored["state"]["published"]["manifest"],
                    "slot": copy,
                    "sequence": restored["state"]["show_seq"],
                    "guitar": [
                        edited["state"]["rows"][2]["guitar"],
                        restored["state"]["rows"][2]["guitar"],
                    ],
                    "cancelled": True,
                },
            )
            click("Structure")
            page.locator(f'[data-node="{copy}"]').click()
            page.fill("#wet", "46")
            apply("Review mix")
            click("Undo last edit")
            text("#diff", "46% → 15%")
            peer = browser.new_page()
            peer.goto(url + "/#brunch/Structure")
            peer.locator('[data-node="slot-glass"]').click()
            peer.fill("#wet", "31")
            peer.get_by_role("button", name="Review mix").click()
            peer.get_by_role("button", name="Apply").click()
            expect(peer.locator("#status")).to_contain_text("SetReverb committed")
            peer.close()
            changed = state()
            click("Apply")
            text("#status", "Revision changed")
            after = state()
            assert (
                after["state"] == changed["state"]
                and after["revision"] == changed["revision"]
            )
            assert after["undo"] == changed["undo"]
            guitar = [r["guitar"] for r in after["state"]["rows"]]
            assert guitar == [15, 31, 46]
            assert after["state"]["active"] == base["state"]["active"]
            assert after["state"]["published"] == base["state"]["published"]
            assert after["trace"][-1]["error"] == "VersionConflict"
            shot("29-undo-conflict")
            passed(
                "undoRace",
                {
                    "guitar": guitar,
                    "revision": after["revision"],
                    "held": True,
                    "error": after["trace"][-1]["error"],
                },
            )
        context.set_offline(False)
        # Interrupt only the test browser's requests. The worker has no fault HTTP API.
        attempts = []
        outcomes = []
        mode = "lost"

        def intercept(route):
            obj = route.request.post_data_json
            if obj["op"] != "send":
                return route.continue_()
            attempts.append(obj)
            if mode == "missing":
                return route.abort()
            if mode == "lost":
                response = route.fetch()
                outcomes.append(response.json())
                return route.abort()
            route.continue_()

        def lose_gain(value):
            page.fill("#mix-gain", str(value))
            click("Review gain")
            click("Apply")
            text("#status", "No receipt")
            expect(page.locator("#retry")).to_be_visible()

        def pending():
            return page.evaluate(
                "JSON.parse(localStorage.getItem('studio/1/brunch/set/pending'))"
            )

        def missing_route(route):
            route.fulfill(status=404, json={"error": "NoRoute"})

        def other_edit():
            other = browser.new_page()
            try:
                other.goto(url)
                other.get_by_role("button", name="Duplicate", exact=True).click()
                other.get_by_role("button", name="Apply", exact=True).click()
                expect(other.locator("#status")).to_contain_text("committed")
            finally:
                other.close()

        with tempfile.TemporaryDirectory() as scratch:
            with service(scratch) as url:
                reuse = int(url.rsplit(":", 1)[1])
                page.goto(url)
                page.route("**/commands", intercept)
                click("Mixer scene")
                lose_gain(-18)
                assert len(attempts) == 1 and outcomes[0]["status"] == "committed"
                original = pending()
                assert original["cmd"] == attempts[0]["command"]
                assert original["input"] == outcomes[0]["input"]
                assert state()["revision"] == 1
                shot("21-lost")
            with service(scratch, reuse) as url:
                page.reload()
                expect(page.locator("#retry")).to_be_visible()
                page.route(
                    "**/receipts/**",
                    lambda route: route.fulfill(
                        json={**outcomes[0], "digest": "0" * 64}
                    ),
                    times=1,
                )
                click("Reconcile")
                text("#status", "Receipt mismatch")
                assert pending() == original and len(attempts) == 1
                page.route("**/actors/set", missing_route, times=1)
                click("Reconcile")
                text("#status", "SaveScene committed. Refresh")
                expect(page.locator("#retry")).to_be_hidden()
                assert len(attempts) == 1 and pending() is None
                assert state()["revision"] == 1
                page.reload()
                click("Mixer scene")
                text("#inspect", "Occurrence-18.0 dB")
                passed(
                    "lostReply",
                    {
                        "attempts": len(attempts),
                        "restart": True,
                        "refresh404": True,
                        "wrongOutputHeld": True,
                        "receipt": outcomes[0],
                    },
                )

                mode = "missing"
                lose_gain(-15)
                missing = pending()
                assert state()["revision"] == 1
                page.reload()
                click("Reconcile")
                text("#diff", missing["cmd"]["operation_id"])
                text("#diff", "-15.0 dB")
                assert len(attempts) == 2 and pending() == missing
                shot("22-retry")
                click("Cancel")
                assert state()["revision"] == 1
                mode = "normal"
                click("Reconcile")
                click("Retry original")
                text("#status", "SaveScene committed at r2")
                assert (
                    pending() is None
                    and len(attempts) == 3
                    and attempts[1] == attempts[2]
                )
                assert (
                    state()["state"]["slots"][1]["mix"]["brunch.guitar"]["gainTenthsDb"]
                    == -150
                )

                # A later edit from a separate client invalidates an absent save.
                mode = "missing"
                click("Mixer scene")
                lose_gain(-12)
                other_edit()
                click("Reconcile")
                text("#status", "original revision changed")
                assert (
                    state()["revision"] == 3
                    and pending() is None
                    and len(attempts) == 4
                )
                passed(
                    "missingReply",
                    {
                        "sameRequest": attempts[1] == attempts[2],
                        "operation": missing["cmd"]["operation_id"],
                        "staleRejected": True,
                    },
                )

                # Use an actual competing write between review and commit. Lose the
                # terminal conflict response, then return unrelated lookup failures.
                page.reload()
                click("Mixer scene")
                page.fill("#mix-gain", "-14")
                click("Review gain")
                expect(page.locator("#review")).to_be_visible()
                other_edit()
                mode = "lost"
                click("Apply")
                text("#status", "No receipt")
                conflict = pending()
                assert (
                    outcomes[-1]["status"] == "rejected"
                    and outcomes[-1]["error"] == "VersionConflict"
                )
                assert outcomes[-1]["input"] == conflict["input"]
                page.route("**/receipts/**", missing_route, times=1)
                click("Reconcile")
                text("#status", "No route")
                assert pending() == conflict and len(attempts) == 5
                page.route(
                    "**/receipts/**",
                    lambda route: route.fulfill(
                        json={**outcomes[-1], "input": "0" * 64}
                    ),
                    times=1,
                )
                click("Reconcile")
                text("#status", "Receipt mismatch")
                assert pending() == conflict and len(attempts) == 5
                shot("23-wrong-receipt")
                click("Reconcile")
                text("#status", "Revision changed")
                assert (
                    pending() is None
                    and len(attempts) == 5
                    and state()["revision"] == 4
                )
                assert (
                    state()["state"]["slots"][1]["mix"]["brunch.guitar"]["gainTenthsDb"]
                    == -150
                )
                mode = "missing"
                page.reload()
                click("Mixer scene")
                lose_gain(-22)
                click("Reconcile")
                click("Drop retry")
                text("#status", "Local retry removed")
                assert (
                    pending() is None
                    and len(attempts) == 6
                    and state()["revision"] == 4
                )
                assert not stack, stack
                passed(
                    "heldReply",
                    {
                        "route404": True,
                        "wrongDigest": True,
                        "dropAfterRecheck": True,
                        "receipt": outcomes[-1],
                        "revision": 4,
                    },
                )
    except Exception:
        shot("failed")
        print(page.locator("body").inner_text()[:900], stack, flush=True)
        raise
    finally:
        context.close()


def check_proposals(browser, out, report):
    """Two tabs share only the simulated room preference on one origin."""
    with tempfile.TemporaryDirectory() as tmp:
        context = browser.new_context(
            viewport={"width": 1280, "height": 832}, reduced_motion="reduce"
        )
        page = context.new_page()
        peer = context.new_page()
        errors = []
        for tab in (page, peer):
            tab.set_default_timeout(4000)
            tab.on("pageerror", lambda error: errors.append(str(error)))
        suggestion = "Test a lower target"

        def click(tab, title):
            tab.get_by_role("button", name=title, exact=True).click()

        def opt(tab):
            tab.locator("#monitor").click()
            click(tab, "Apply")

        def hidden(tab):
            expect(tab.get_by_role("button", name=suggestion)).to_have_count(0)

        def read():
            uri = (Path(tmp) / "studio.sqlite").as_uri() + "?mode=ro"
            db = sqlite3.connect(uri, uri=True)
            try:
                rev, raw = db.execute(
                    "SELECT rev,state FROM actors WHERE scope='home' AND id='room'"
                ).fetchone()
                counts = [
                    db.execute(f"SELECT count(*) FROM {table}").fetchone()[0]
                    for table in ("work", "trace", "events", "intents")
                ]
                other = db.execute(
                    "SELECT rev,state FROM actors WHERE scope='brunch' AND id='set'"
                ).fetchone()
                return rev, json.loads(raw), counts, other
            finally:
                db.close()

        def save(tab, title):
            rev = read()[0]
            click(tab, title)
            click(tab, "Apply")
            expect(tab.locator("#revision")).to_contain_text(f"r{rev + 1} /")
            assert read()[0] == rev + 1

        def record(name, **fields):
            report["observations"][name] = fields
            report["results"][name] = 1
            print(name, fields, flush=True)

        with service(tmp) as url:
            address = url + "/#home/Structure"
            port = int(url.rsplit(":", 1)[1])
            page.goto(address)
            peer.goto(address)
            expect(page.locator("#monitor")).not_to_be_checked()
            expect(peer.locator("#monitor")).not_to_be_checked()
            initial = read()
            opt(page)
            expect(peer.locator("#monitor")).to_be_checked()
            click(page, suggestion)
            expect(page.locator("#room-preview")).to_be_visible()
            click(peer, suggestion)
            click(page, "Dismiss")
            expect(peer.locator("#review")).to_be_hidden()
            hidden(peer)
            assert read() == initial
            # ReadSensor commits an identical reading but changes the actor revision.
            save(page, "Set reading")
            page.reload()
            expect(page.locator("#monitor")).to_be_checked()
            hidden(page)
            assert read()[1] == initial[1]
            assert read()[0] == 1
            page.fill("#sensor", "18")
            save(page, "Set reading")
            expect(page.get_by_role("button", name=suggestion)).to_be_visible()
            record(
                "proposalCause",
                initial=19,
                unchanged=19,
                changed=read()[1]["room"],
                heldAt=1,
                returnedAt=2,
            )
            page.fill("#sensor", "19")
            save(page, "Set reading")
            page.fill("#degrees", "20")
            save(page, "Review target")
            baseline = read()
            assert baseline[1] == {"room": 19, "target": 20, "heat": True}
            click(page, suggestion)
            expected = ["Current", "20 °C", "Heat on", "Proposed", "19 °C", "Heat off"]
            expect(page.locator("#room-preview")).to_be_visible()
            assert (
                page.locator("#room-preview > div > *").all_text_contents() == expected
            )
            for width, height in [(1280, 832), (375, 812)]:
                page.set_viewport_size({"width": width, "height": height})
                assert page.locator("#review").evaluate("""dialog=> {
                    const r=dialog.getBoundingClientRect();
                    return r.left>=0 && r.right<=innerWidth && r.top>=0 && r.bottom<=innerHeight &&
                      dialog.scrollWidth<=dialog.clientWidth;
                }""")
                page.screenshot(path=out / f"room-proposal-{width}.png")
            page.locator("#proposal-path summary").click()
            hops = page.locator("#proposal-path li").all_text_contents()
            assert hops == [
                "outbox",
                "edge.inbox",
                "edge.outbox",
                "target.inbox",
                "would commit",
            ]
            assert read() == baseline
            record(
                "proposalDiff",
                fields=expected,
                hops=hops,
                revision=baseline[0],
                changes=0,
            )
            opt(peer)
            expect(page.locator("#review")).to_be_hidden()
            expect(page.locator("#monitor")).not_to_be_checked()
            hidden(page)
            assert read() == baseline
            opt(peer)

            # Hold the response after the real actor has computed it. Stop and
            # restart the subscription before allowing the response through.
            def late(route):
                response = route.fetch()
                opt(peer)
                opt(peer)
                route.fulfill(response=response)

            page.route("**/commands", late, times=1)
            with page.expect_response(lambda r: r.url.endswith("/commands")) as delayed:
                click(page, suggestion)
            assert delayed.value.json()["status"] == "tested"
            expect(page.locator("#status")).to_have_text(
                "Suggestion closed. Nothing sent."
            )
            expect(page.locator("#review")).to_be_hidden()
            assert read() == baseline
            # Even a button retained by the page cannot post on a revoked subscription.
            click(page, suggestion)
            expect(page.locator("#room-preview")).to_be_visible()
            page.evaluate("""() => {
                localStorage.setItem('studio/1/home/observe','false');
                document.querySelector('#actions .solid').click();
            }""")
            expect(page.locator("#review")).to_be_hidden()
            expect(page.locator("#status")).to_have_text(
                "Suggestion closed. Nothing sent."
            )
            page.reload()
            expect(page.locator("#monitor")).not_to_be_checked()
            assert read() == baseline
            peer.close()

        with service(tmp, port) as again:
            assert again == url
            page.reload()
            expect(page.locator("#monitor")).not_to_be_checked()
            hidden(page)
            assert read() == baseline
            record(
                "proposalRevoke",
                openClosed=True,
                lateHeld=True,
                disabledAcrossRestart=True,
                writes=0,
            )
            opt(page)

            def corrupt(route):
                response = route.fetch()
                data = response.json()
                data["state"]["target"] = 25
                route.fulfill(response=response, json=data)

            page.route("**/commands", corrupt, times=1)
            click(page, suggestion)
            expect(page.locator("#status")).to_contain_text(
                "does not match the proposal"
            )
            expect(page.locator("#review")).to_be_hidden()
            assert read() == baseline
            with page.expect_response(
                lambda r: (
                    r.url.endswith("/commands")
                    and r.request.post_data_json["op"] == "test"
                )
            ) as tested:
                click(page, suggestion)
            preview = tested.value.json()
            expect(page.locator("#room-preview")).to_be_visible()
            assert read() == baseline
            with page.expect_response(
                lambda r: (
                    r.url.endswith("/commands")
                    and r.request.post_data_json["op"] == "send"
                )
            ) as sent:
                click(page, "Apply")
            expect(page.locator("#status")).to_contain_text("committed at r5")
            receipt = sent.value.json()
            assert (
                tested.value.request.post_data_json["command"]
                == sent.value.request.post_data_json["command"]
            )
            assert (
                receipt["input"] == preview["input"]
                and preview["digest"] == receipt["digest"]
            )
            assert (
                receipt["operation_id"]
                == sent.value.request.post_data_json["command"]["operation_id"]
            )
            end = read()
            assert (
                end[1] == preview["state"] == {"room": 19, "target": 19, "heat": False}
            )
            assert [b - a for a, b in zip(baseline[2], end[2], strict=True)] == [
                1,
                5,
                1,
                1,
            ]
            assert end[3] == initial[3]
            hidden(page)
            assert not errors, errors
            record(
                "proposalApply",
                id=receipt["operation_id"],
                digest=receipt["digest"],
                before=baseline[1],
                after=end[1],
                rejectedChangedResult=True,
                commands=1,
                events=1,
                intents=1,
            )
        context.close()


def check_delivery(browser, out, report):
    """Observe the editor, both journals and the stopped-store recovery command."""
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        context = browser.new_context(
            viewport={"width": 1280, "height": 832}, reduced_motion="reduce"
        )
        page = context.new_page()
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.set_default_timeout(4000)

        def click(title):
            page.get_by_role("button", name=title, exact=True).click()

        def post(op, expected=200, **fields):
            r = page.request.post(
                url + "/v1/workspaces/home/commands",
                headers={"X-Studio": "1", "Origin": url},
                data=dict(target="room", op=op, **fields),
            )
            assert r.status == expected, (op, r.status, r.text())
            return r.json()

        def state():
            r = page.request.get(
                url + "/v1/workspaces/home/actors/room", headers={"X-Studio": "1"}
            )
            assert r.ok
            return r.json()

        def command(rev):
            v = state()
            assert v["revision"] == rev
            return {
                "operation_id": str(uuid.uuid4()),
                "scope_id": "home",
                "target_actor_id": "room",
                "exchange_id": "home.exchange",
                "graph_revision": v["graph"],
                "authority_epoch": v["epoch"],
                "expected_revision": rev,
                "schema_version": 1,
                "action": "SetTarget",
                "payload": {"degrees": 19 + rev},
            }

        def ledger(name, sql):
            uri = (root / (name + ".sqlite")).as_uri() + "?mode=ro"
            with closing(sqlite3.connect(uri, uri=True)) as db:
                return db.execute(sql).fetchall()

        def counters(sent, received, attempts):
            rows = ledger(
                "studio",
                "SELECT scope,target,op,ordinal,body,digest,receipt,stamp,state,attempts FROM feed_outbox ORDER BY ordinal",
            )
            saved = ledger(
                "local-changes",
                "SELECT scope,actor,op,ordinal,body,digest,receipt,stamp FROM received ORDER BY ordinal",
            )
            assert len(rows) == sent and len(saved) == received
            assert [r[9] for r in rows] == attempts
            for table in ("intents", "events"):
                assert ledger("studio", f"SELECT count(*) FROM {table}") == [(sent,)]
            assert ledger("local-changes", "SELECT * FROM counters") == [
                ("home", "room", received)
            ]
            for pos, notice in enumerate(saved, 1):
                assert rows[pos - 1][:8] == notice and rows[pos - 1][8] == "confirmed"
                scope, actor, op, ordinal, raw, digest, ack, stamp = notice
                assert (scope, actor, ordinal) == ("home", "room", pos)
                assert hashlib.sha256(raw.encode()).hexdigest() == digest
                doc = json.loads(raw)
                assert doc["operation"] == op and doc["ordinal"] == pos
                assert "payload" not in doc and "state" not in doc
                signed = json.dumps(
                    [doc["recipient"], digest, ack], separators=(",", ":")
                )
                assert hashlib.sha256(signed.encode()).hexdigest() == stamp
                assert uuid.UUID(ack).int
            return rows

        def inspect(row, name=None):
            details = page.locator("#local-delivery")
            expect(details.locator("summary")).to_contain_text("Received")
            if details.get_attribute("open") is None:
                details.locator("summary").click()
            expect(details.locator("code")).to_have_text(row[6])
            expect(details).to_contain_text("Position" + str(row[3]))
            expect(details).to_contain_text(", ".join(json.loads(row[4])["changed"]))
            details.scroll_into_view_if_needed()
            if name:
                page.screenshot(path=out / name, full_page=True)

        with service(tmp) as url:
            port = int(url.rsplit(":", 1)[1])
            page.goto(url + "/#home/Structure")
            page.fill("#degrees", "19")
            click("Review target")
            click("Apply")
            expect(page.locator("#status")).to_contain_text("committed at r1")
            click("Trace")
            expect(page.locator("#local-delivery")).to_contain_text("Received")
            (first,) = counters(1, 1, [1])
            assert json.loads(first[4])["changed"] == ["heat", "target"]
            inspect(first, "local-receipt.png")
            click("Replay")
            expect(page.locator("#replay")).to_contain_text("External effects0")
            page.reload()
            inspect(first)
            for op in ("deliver", "redrive"):
                assert post(op, 400)["error"] == "BadSchema"
            assert counters(1, 1, [1]) == [first]
            post("control", mode="pause")
            second = command(1)
            post("send", command=second)
            for _ in range(4):
                post("control", mode="step")
            assert state()["trace"][-1]["delivery"]["state"] == "queued"
            assert counters(2, 1, [1, 0])[1][8] == "queued"
            page.reload()
            expect(page.locator("#local-delivery")).to_contain_text("Waiting")
            post("control", mode="resume")
            assert state()["trace"][-1]["delivery"]["state"] == "confirmed"
            pair = counters(2, 2, [1, 1])
            assert pair[0] == first and pair[1][2] == second["operation_id"]

            # Interrupt a write inside the actual receiver transaction, after claim.
            third = command(2)
            op = third["operation_id"]
            with closing(sqlite3.connect(root / "local-changes.sqlite")) as db:
                db.execute(
                    "CREATE TRIGGER interrupt_delivery BEFORE INSERT ON received BEGIN SELECT raise(ABORT,'interrupt'); END"
                )
                source_receipt = post("send", command=third)
                assert source_receipt["status"] == "committed"
                assert state()["uncertainDelivery"] == op
                db.execute("DROP TRIGGER interrupt_delivery")
            assert post("send", command=third) == source_receipt
            assert state()["uncertainDelivery"] == op
            page.reload()
            expect(page.locator("#delivery-hold code")).to_have_text(op)
            expect(page.locator("#local-delivery")).to_contain_text("Needs review")
            page.screenshot(path=out / "local-hold.png", full_page=True)
            held = counters(3, 2, [1, 1, 1])
            assert held[:2] == pair and held[2][8] == "unknown"

        with service(tmp, port) as url:
            page.reload()
            expect(page.locator("#delivery-hold code")).to_have_text(op)
            assert counters(3, 2, [1, 1, 1]) == held

        def redrive(ident, success):
            proc = subprocess.run(
                [
                    HERE / "target/release/goatwand-studio",
                    tmp,
                    "--redrive-local",
                    "home",
                    "room",
                    ident,
                ],
                check=False,
                capture_output=True,
                text=True,
                timeout=5,
            )
            assert (proc.returncode == 0) == success, proc.stderr

        redrive(str(uuid.uuid4()), False)
        assert counters(3, 2, [1, 1, 1]) == held
        redrive(op, True)
        redrive(op, False)
        with service(tmp, port) as url:
            page.reload()
            end = counters(3, 3, [1, 1, 2])
            assert end[:2] == pair and end[2][2] == op
            inspect(end[2])
            expect(page.locator("#delivery-hold")).to_have_count(0)
            assert post("send", command=third) == source_receipt
            assert "uncertainDelivery" not in state()
            assert counters(3, 3, [1, 1, 2]) == end
            assert ledger(
                "studio", "SELECT op FROM audit WHERE code='LocalChangeRedrive'"
            ) == [(op,)]
            # Busy before a claim. Stop the first worker with the retry pending.
            fourth = command(3)
            with closing(sqlite3.connect(root / "local-changes.sqlite")) as db:
                db.execute("BEGIN IMMEDIATE")
                original = post("send", command=fourth)
                wait = state()["deliveryDelay"]
                assert (
                    wait["operation"] == fourth["operation_id"]
                    and wait["reason"] == "Busy"
                )
                assert counters(4, 3, [1, 1, 2, 0])[:3] == end
                page.reload()
                expect(page.locator("#delivery-delay summary")).to_have_text(
                    "Local recipient busy"
                )
                expect(page.locator("#delivery-delay code")).to_have_text(
                    fourth["operation_id"]
                )
                page.screenshot(path=out / "local-delay.png", full_page=True)
                # Pause separate from delivery so the store remains waiting across shutdown.
                assert post("control", mode="pause")["paused"]
                paused = state()["deliveryDelay"]
                db.rollback()

        with service(tmp, port) as url:
            assert state()["deliveryDelay"] == paused
            uri = (root / "local-changes.sqlite").as_uri() + "?mode=rw"
            with closing(sqlite3.connect(uri, uri=True)) as db:
                db.execute("BEGIN IMMEDIATE")
                post("control", mode="resume")
                after = state()["deliveryDelay"]
                assert after["reason"] == "Busy"
                assert counters(4, 3, [1, 1, 2, 0])[:3] == end
                db.rollback()
            # Only observe SQLite, with no request to the idle Studio worker.
            until = time.monotonic() + 9
            while ledger("studio", "SELECT state FROM feed_outbox WHERE ordinal=4") != [
                ("confirmed",)
            ]:
                assert time.monotonic() < until, "Studio did not wake for its retry"
                time.sleep(0.02)
            history = ledger(
                "studio", "SELECT seq,observed,due,reason FROM feed_delay ORDER BY seq"
            )
            assert 1 <= len(history) <= 5
            for i, (seq, at, due, reason) in enumerate(history):
                assert (
                    seq == i + 1
                    and reason == "Busy"
                    and 200 * 2**i <= due - at < 400 * 2**i
                )
                if i:
                    assert history[i - 1][2] <= at
            done = counters(4, 4, [1, 1, 2, 1])
            assert done[:3] == end and done[3][2] == fourth["operation_id"]
            assert post("send", command=fourth) == original
            page.reload()
            inspect(done[3])
            expect(page.locator("#delivery-delay")).to_have_count(0)
            assert counters(4, 4, [1, 1, 2, 1]) == done
            assert not errors, errors
        context.close()
        facts = {
            "receipts": [r[6] for r in end],
            "operations": [r[2] for r in end],
            "positions": [r[3] for r in end],
            "attempts": [r[9] for r in end],
            "changes": [json.loads(r[4])["changed"] for r in end],
            "pausedTotal": 1,
            "heldAcrossRestart": 2,
            "finalTotal": 3,
            "redrives": 1,
        }
        report["observations"]["feedDisplay"] = facts
        report["results"]["feedDisplay"] = 1
        print("feedDisplay", facts, flush=True)
        report["observations"]["retryDisplay"] = {
            "wait": wait,
            "paused": paused,
            "afterRestart": after,
            "history": history,
            "id": done[3][2],
            "receipt": done[3][6],
            "calls": done[3][9],
            "total": len(done),
        }
        report["results"]["retryDisplay"] = 1
        print("retryDisplay", report["observations"]["retryDisplay"], flush=True)


def check_annotations(browser, out, report):
    """An editor attaches a private cue and recovers a lost response."""
    ctx = browser.new_context(
        viewport={"width": 1280, "height": 850}, reduced_motion="reduce"
    )
    page = ctx.new_page()
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.set_default_timeout(4700)
    ui = page.locator
    note = "Try the quiet pickup"

    def get(path="/v1/workspaces/brunch/actors/set"):
        response = ctx.request.get(url + path, headers={"X-Studio": "1"})
        assert response.ok
        return response.json()

    def click(name):
        page.get_by_role("button", name=name, exact=True).click()

    def check(selector, text):
        expect(ui(selector)).to_contain_text(text)

    def capture(label):
        assert page.evaluate("""()=>document.documentElement.scrollWidth<=innerWidth &&
          ['#inspect','#diff'].every(q=>{const e=document.querySelector(q);return e.scrollWidth<=e.clientWidth+1;})"""), (
            label
        )
        page.screenshot(path=out / ("annotations-" + label + ".png"), full_page=True)

    def apply(button, text):
        rev = get()["revision"]
        click(button)
        check("#diff", text)
        assert get()["revision"] == rev
        click("Apply")
        check("#revision", f"r{rev + 1} /")

    def notes():
        return get()["state"].get("studioAnnotations", [])

    def private():
        assert note not in page.evaluate(
            "JSON.stringify([localStorage,sessionStorage])"
        )

    with tempfile.TemporaryDirectory() as storage, service(storage) as url:
        page.goto(url)
        page.evaluate("navigator.serviceWorker.ready.then(()=>true)")
        page.wait_for_function("navigator.serviceWorker.controller !== null")
        apply("Publish show", "Pin all")
        click("Rehearsal")
        click("Preview 2 / Sea Glass")
        click("Advance")
        check("#surface", "Current / show r1")
        old = get("/v1/gigs/brunch/bundle")
        active = get()["state"]["active"]
        click("Structure")
        ui('[data-node="slot-glass"]').click()
        click("Open chart")
        click("Studio annotations")
        ui("#annotation-category").select_option("word")
        ui("#annotation-target").select_option("glass.w2")
        ui("#annotation-kind").select_option("cue")
        ui("#annotation-order").fill("12")
        ui("#annotation-text").fill(note)
        capture("editor")
        click("Review annotation")
        check("#diff", "Word · 3 · at")
        check("#diff", note)
        click("Cancel")
        assert notes() == []

        def drop_reply(route):
            assert route.fetch().json()["status"] == "committed"
            route.abort()

        click("Review annotation")
        check("#diff", "Studio only")
        page.route("**/commands", drop_reply, times=1)
        click("Apply")
        check("#status", "No receipt")
        private()
        page.reload()
        click("Reconcile")
        check("#status", "committed at r3")
        assert len(notes()) == 1 and get()["revision"] == 3
        saved = notes()[0]
        assert saved == {
            "id": saved["id"],
            "song": "glass",
            "kind": "cue",
            "text": note,
            "scope": "studio",
            "order": 12,
            "target": {"kind": "word", "id": "glass.w2"},
        }
        ui("#anchor").select_option("glass.w2")
        ui("#word").fill("blue")
        apply("Insert word", "Live changes")
        assert notes() == [saved] and "annotationOrphans" not in get()["state"]
        page.set_viewport_size({"width": 375, "height": 812})
        ui("#anchor").select_option("glass.w2")
        apply("Delete word", "Needs a new target")
        check("#inspect", "Choose a new target")
        assert get()["state"]["annotationOrphans"] == [saved["id"]]
        click("Studio annotations")
        expect(ui("#annotation-target")).to_have_value("")
        ui("#annotation-target").select_option("glass.w3")
        ui("#annotation-text").scroll_into_view_if_needed()
        capture("repair")
        click("Review annotation")
        check("#diff", "Needs a new target")
        check("#diff", "Word · 4 · the")
        capture("review")
        click("Cancel")
        apply("Review annotation", "Word · 4 · the")
        repaired = notes()[0]
        assert repaired == {**saved, "target": {"kind": "word", "id": "glass.w3"}}
        click("Studio annotations")
        ui("#annotation-item").select_option(saved["id"])
        apply("Remove annotation", "Remove · cue")
        assert not notes()
        apply("Undo last edit", note)
        assert notes() == [repaired]
        private()
        report["results"]["annotation_editor"] = 1
        click("Structure")
        apply("Publish show", "loaded show")
        candidate = get("/v1/gigs/brunch/candidate")
        assert get("/v1/gigs/brunch/bundle") == old
        latest = get()
        assert latest["state"]["active"] == active
        assert latest["revision"] == 9
        for obj in [old, candidate, active, latest["state"]["rows"]]:
            assert not any(
                k in json.dumps(obj)
                for k in [saved["id"], note, "studioAnnotations", "annotationOrphans"]
            )
        trace = get(
            "/v1/workspaces/brunch/actors/set/replay?cursor=" + str(latest["cursor"])
        )
        assert trace["state"] == latest["state"] and trace["effects"] == 0
        click("Rehearsal")
        check("#surface", "Current / show r1")
        get_key = get("/v1/key")
        ctx.set_offline(True)
        page.reload()
        check("#mode", "Offline")
        click("Guitar")
        check("#surface", "morning")
        click("Vocal")
        check("#surface", "morning")
        expect(ui("body")).not_to_contain_text(note)
        private()
        assert not errors, errors
        (out / "annotations.json").write_text(
            json.dumps(
                {
                    "loaded": old,
                    "incoming": candidate,
                    "trusted": get_key,
                    "first": saved,
                    "last": repaired,
                },
                indent=2,
            )
        )
        ctx.set_offline(False)
        page.set_viewport_size({"width": 1280, "height": 850})
        page.reload()
        check("#surface", "Current / show r1")
        click("Structure")
        ui('[data-node="slot-glass"]').click()
        click("Open chart")
        click("Song sections")
        apply("Use current line", "Verse")
        apply("Repeat shared", "Shared × 2")
        assert notes() == [repaired]
        apply("Repeat copy", "Word · the · 3")
        records = notes()
        assert len(records) == 2 and repaired in records
        copy = next(a for a in records if a["id"] != saved["id"])
        assert copy["target"] != repaired["target"]
        click("Back to chart")
        click("Studio annotations")
        expect(ui("#annotation-item option")).to_have_count(3)
        assert len(set(ui("#annotation-item option").all_text_contents())) == 3
        ui("#annotation-item").select_option(copy["id"])
        expect(ui("#annotation-target")).to_have_value(copy["target"]["id"])
        ui("#annotation-text").fill("Short pickup")
        click("Review annotation")
        check("#diff", "Short pickup")
        check("#diff", "Word · the · 3")
        capture("copy")
        click("Apply")
        check("#revision", "r13 /")
        assert repaired in notes() and {**copy, "text": "Short pickup"} in notes()
        assert (
            get("/v1/gigs/brunch/candidate") == candidate
            and get()["state"]["active"] == active
        )
        private()
        assert "Short pickup" not in page.evaluate("JSON.stringify(localStorage)")
        assert not errors, errors
        report["results"]["annotation_recovery"] = 1
    ctx.close()


def check_set_annotations(browser, out, report):
    """Follow one occurrence through copy, removal, repair and offline recall."""
    ctx = browser.new_context(
        viewport={"width": 1280, "height": 850}, reduced_motion="reduce"
    )
    page = ctx.new_page()
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.set_default_timeout(4600)
    ui = page.locator
    show, text, cue, ending = (
        "Rehearse the closing set",
        "Count quietly",
        "Wait for the nod",
        "End softly",
    )

    def get(path="/v1/workspaces/brunch/actors/set"):
        response = ctx.request.get(url + path, headers={"X-Studio": "1"})
        assert response.ok
        return response.json()

    def click(name):
        page.get_by_role("button", name=name, exact=True).click()

    def check(selector, value):
        expect(ui(selector)).to_contain_text(value)

    def capture(label):
        assert page.evaluate("""()=>document.documentElement.scrollWidth<=innerWidth &&
          ['#inspect','#diff'].every(q=>{const e=document.querySelector(q);return e.scrollWidth<=e.clientWidth+1;})"""), (
            label
        )
        page.screenshot(path=out / ("set-notes-" + label + ".png"), full_page=True)

    def apply(button, value):
        rev = get()["revision"]
        click(button)
        check("#diff", value)
        assert get()["revision"] == rev
        click("Apply")
        check("#revision", f"r{rev + 1} /")

    def notes():
        return get()["state"].get("studioAnnotations", [])

    def clean(obj):
        assert not any(
            k in obj
            for k in [show, text, cue, ending, "studioAnnotations", "annotationOrphans"]
        )

    def private():
        clean(page.evaluate("JSON.stringify([localStorage,sessionStorage])"))

    def drop_reply(route):
        assert route.fetch().json()["status"] == "committed"
        route.abort()

    with tempfile.TemporaryDirectory() as storage, service(storage) as url:
        page.goto(url)
        page.evaluate("navigator.serviceWorker.ready.then(()=>true)")
        page.wait_for_function("navigator.serviceWorker.controller !== null")
        apply("Publish show", "Pin all")
        click("Rehearsal")
        click("Preview 2 / Sea Glass")
        click("Advance")
        check("#surface", "Current / show r1")
        old = get("/v1/gigs/brunch/bundle")
        active = get()["state"]["active"]
        click("Structure")
        ui('[data-node="root"]').click()
        click("Set annotations")
        expect(ui("#annotation-target")).to_have_value("set")
        ui("#annotation-text").fill(show)
        click("Review annotation")
        check("#diff", "Set · Brunch")
        click("Cancel")
        assert not notes()
        apply("Review annotation", show)
        whole = notes()[0]
        assert whole["target"] == {"kind": "set", "id": "set"}
        ui('[data-node="slot-glass"]').click()
        click("Occurrence annotations")
        expect(ui("#annotation-target")).to_have_value("slot-glass")
        ui("#annotation-text").fill(text)
        capture("editor")
        click("Review annotation")
        check("#diff", "Occurrence · 2 · Sea Glass")
        page.route("**/commands", drop_reply, times=1)
        click("Apply")
        check("#status", "No receipt")
        private()
        page.reload()
        click("Reconcile")
        check("#status", "committed at r4")
        assert len(notes()) == 2 and get()["revision"] == 4
        original = notes()[1]
        ui('[data-node="slot-glass"]').click()
        click("Occurrence annotations")
        ui("#annotation-kind").select_option("cue")
        ui("#annotation-text").fill(cue)
        apply("Review annotation", cue)
        signal = notes()[2]
        click("Duplicate")
        check("#diff", "Cues stay on the original")
        check("#diff", "Occurrence · 3 · Sea Glass")
        check("#diff", text)
        expect(ui("#diff")).not_to_contain_text(cue)
        capture("copy")
        click("Apply")
        check("#revision", "r6 /")
        duplicate = get()["state"]["rows"][2]["id"]
        (copied,) = [a for a in notes() if a["target"]["id"] == duplicate]
        assert copied["id"] != original["id"] and len(notes()) == 4
        assert copied == {
            **original,
            "id": copied["id"],
            "target": {"kind": "slot", "id": duplicate},
        }
        apply("Move up", "Occurrence · 2 · Sea Glass")
        assert get()["state"]["rows"][1]["id"] == duplicate
        click("Occurrence annotations")
        expect(ui("#annotation-target")).to_have_value(duplicate)
        ui("#annotation-item").select_option(copied["id"])
        ui("#annotation-text").fill(ending)
        apply("Review annotation", ending)
        changed = {**copied, "text": ending}
        assert changed in notes() and original in notes()
        page.set_viewport_size({"width": 375, "height": 812})
        apply("Remove from set", "Needs a new target")
        missing = get()["state"]
        assert missing["annotationOrphans"] == [copied["id"]]
        click("Publish show")
        check("#status", "Reattach")
        assert get()["revision"] == 9
        apply("Undo last edit", ending)
        assert "annotationOrphans" not in get()["state"] and changed in notes()
        ui(f'[data-node="{duplicate}"]').click()
        apply("Remove from set", "Needs a new target")
        click("Set annotations")
        expect(ui("#annotation-item")).to_have_value(copied["id"])
        expect(ui("#annotation-target")).to_have_value("")
        check("#inspect", "original target is gone")
        capture("missing")
        ui("#annotation-target").select_option("slot-cedar")
        click("Review annotation")
        check("#diff", "Occurrence · 1 · Cedar Street")
        check("#diff", "Needs a new target")
        capture("repair")
        click("Apply")
        check("#revision", "r12 /")
        fixed = {**changed, "target": {"kind": "slot", "id": "slot-cedar"}}
        assert sorted(notes(), key=lambda a: a["id"]) == sorted(
            [whole, original, fixed, signal], key=lambda a: a["id"]
        )
        assert "annotationOrphans" not in get()["state"]
        private()
        report["results"]["setnote_editor"] = 1
        apply("Publish show", "loaded show")
        candidate = get("/v1/gigs/brunch/candidate")
        assert get("/v1/gigs/brunch/bundle") == old
        latest = get()
        assert latest["state"]["active"] == active and latest["revision"] == 13
        for obj in [old, candidate, active, latest["state"]["rows"]]:
            clean(json.dumps(obj))
            assert all(a["id"] not in json.dumps(obj) for a in notes())
        trace = get(
            "/v1/workspaces/brunch/actors/set/replay?cursor=" + str(latest["cursor"])
        )
        assert trace["state"] == latest["state"] and trace["effects"] == 0
        (out / "set-notes.json").write_text(
            json.dumps(
                {
                    "loaded": old,
                    "incoming": candidate,
                    "trusted": get("/v1/key"),
                    "copy": duplicate,
                    "removed": missing["studioAnnotations"],
                    "orphans": missing["annotationOrphans"],
                    "repaired": notes(),
                },
                indent=2,
            )
        )
        click("Rehearsal")
        check("#surface", "Current / show r1")
        ctx.set_offline(True)
        page.reload()
        check("#mode", "Offline")
        for role in ["Guitar", "Vocal"]:
            click(role)
            check("#surface", "morning")
            clean(ui("body").inner_text())
        private()
        assert not errors, errors
        report["results"]["setnote_recovery"] = 1
    ctx.close()


def check_chords(browser, out, report):
    """Check the character actually under each chord on a signed player."""
    ctx = browser.new_context(
        viewport={"width": 1280, "height": 850}, reduced_motion="reduce"
    )
    page = ctx.new_page()
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.set_default_timeout(4600)
    ui = page.locator
    headers = {"X-Studio": "1"}
    base = "/v1/workspaces/brunch"

    def get(path=base + "/actors/set"):
        r = ctx.request.get(url + path, headers=headers)
        assert r.ok, r.status
        return r.json()

    def send(name, **payload):
        actor = get()
        command = {
            "operation_id": str(uuid.uuid4()),
            "scope_id": "brunch",
            "target_actor_id": "set",
            "exchange_id": "brunch.exchange",
            "authority_epoch": actor["epoch"],
            "expected_revision": actor["revision"],
            "graph_revision": actor["graph"],
            "schema_version": 1,
            "action": name,
            "payload": payload,
        }
        reply = ctx.request.post(
            url + base + "/commands",
            headers={**headers, "Origin": url},
            data={"op": "send", "command": command},
        )
        assert reply.ok and reply.json()["status"] == "committed"
        return command["operation_id"]

    def click(name):
        page.get_by_role("button", name=name, exact=True).click()

    def check(selector, value):
        expect(ui(selector)).to_contain_text(value)

    def capture(name):
        assert page.evaluate("""() => document.documentElement.scrollWidth<=innerWidth &&
        ['#inspect','#diff','#surface'].every(q=>{const n=document.querySelector(q);return n.scrollWidth<=n.clientWidth+1;})"""), (
            name
        )
        page.screenshot(path=out / ("chords-" + name + ".png"), full_page=True)

    def apply(name, fragment="After"):
        before = get()["revision"]
        click(name)
        check("#diff", fragment)
        assert get()["revision"] == before
        click("Apply")
        check("#revision", f"r{before + 1} /")

    def arrangement():
        return get()["state"]["charts"]["glass"]["arrangement"]

    def pick(n):
        uid = arrangement()["order"][n - 1]["id"]
        ui(f'[data-node="{uid}"]').click()
        check("#inspect", f"{n} of ")

    def choose(mode):
        ui("#section-mode").select_option(mode)

    with tempfile.TemporaryDirectory() as store, service(store) as url:
        copy = send("Duplicate", slot="slot-glass")
        send("SetReverb", slot=copy, wet=50)
        send("SetTempo", slot=copy, bpm=92)
        send("EditMetadata", song="glass", revision=1, patch={"key": "Dm"})
        page.goto(url)
        page.evaluate("navigator.serviceWorker.ready.then(()=>true)")
        page.wait_for_function("navigator.serviceWorker.controller !== null")
        ui('[data-node="slot-glass"]').click()
        click("Open chart")
        ui("#chord-offset").select_option("3")
        apply("Review chord", "mor[G]ning")
        check("#inspect .chord-summary", "Chords in Dm · G")
        click("Structure")
        apply("Publish show", "Pin all")
        click("Rehearsal")
        click("Preview 2 / Sea Glass")
        click("Advance")
        check("#surface", "Current / show r6")
        click("Guitar")
        check("#surface .chord-summary", "Chords in Dm · G")
        expect(ui('#surface [data-word="glass.w1"] [data-chord]')).to_have_text("ning")
        original = get("/v1/gigs/brunch/bundle")
        cue = get()["state"]["active"]
        old = json.loads(original["body"])["rows"][1]["chart"]
        first = old["chordAnchors"]["glass.w1"]
        assert first["offset"] == 3
        click("Structure")
        ui('[data-node="slot-glass"]').click()
        click("Open chart")
        click("Song sections")
        apply("Use current line")
        choose("Lines and cues")
        ui("#token-text").fill("day")
        click("Review word")
        check("#status", "Move the chord")
        assert get()["revision"] == 8
        ui("#token-text").fill("morning")
        ui("#token-chord").fill("Am")
        ui("#chord-offset").select_option("2")
        ui("#chord-offset").scroll_into_view_if_needed()
        capture("editor")
        apply("Review chord", "mo[Am]rning")
        choose("Parts")
        ui("#part-type").select_option("Instrumental")
        ui("#section-bar").fill("3")
        ui("#section-beat").fill("2")
        ui("#cue-text").fill("Hold")
        ui("#cue-chord").fill("Dm")
        apply("Add part", "Chords in Dm · Am → Dm")
        choose("Section")
        apply("Repeat shared", "Shared × 2")
        apply("Repeat copy", "Independent")
        pick(3)
        choose("Lines and cues")
        copied = get()["state"]["charts"]["glass"]
        tokens = arrangement()["sections"][1]["parts"][0]["lines"][0]["words"]
        other = copied["chordAnchors"][tokens[1]]
        assert other["id"] != first["id"] and other["offset"] == 2
        assert copied["chordAnchors"]["glass.w1"] == {**first, "offset": 2}
        page.set_viewport_size({"width": 375, "height": 812})
        apply("Delete word", "Reattach before publishing")
        assert get()["state"]["orphans"] == [
            {"chord": "Am", "id": tokens[1], "song": "glass"}
        ]
        ui("#token-id").select_option(tokens[4])
        check("#inspect", "Previous character 3")
        ui("#chord-offset").select_option("1")
        ui("#chord-offset").scroll_into_view_if_needed()
        capture("repair")
        apply("Reattach Am", "p[Am]ier")
        ui("#token-chord").fill("F")
        click("Review chord")
        check("#diff", "p[F]ier")
        capture("review")
        click("Cancel")
        assert get()["revision"] == 14
        apply("Review chord", "p[F]ier")
        apply("Undo last edit", "p[Am]ier")
        ui("#token-chord").fill("F")
        apply("Review chord", "p[F]ier")
        summary = "Chords in Dm · Am → Dm → Am → Dm → F → Dm"
        check("#inspect .chord-summary", summary)
        click("Structure")
        apply("Publish show", "loaded show")
        pending = get("/v1/gigs/brunch/candidate")
        assert (
            original == get("/v1/gigs/brunch/bundle")
            and get()["state"]["active"] == cue
        )
        body = json.loads(pending["body"])
        assert body["revision"] == 18 and body["schema"] == "bandplan.show/5"
        chart = body["rows"][1]["chart"]
        assert chart["chordAnchors"] == {
            "glass.w1": {**first, "offset": 2},
            tokens[4]: {**other, "offset": 1},
        }
        assert chart["chords"] == {"glass.w1": "Am", tokens[4]: "F"}
        assert body["rows"][1]["pin"] == body["rows"][2]["pin"]
        assert [r["bpm"] for r in body["rows"]] == [104, 96, 92] and [
            r["guitar"] for r in body["rows"]
        ] == [15, 15, 50]
        assert all(r["vocal"] == 8 for r in body["rows"])
        click("Rehearsal")
        check("#surface .chord-summary", "Chords in Dm · G")
        click("Review revision")
        check("#diff", summary)
        click("Cancel")
        apply("Review revision", summary)
        click("Preview 2 / Sea Glass")
        click("Advance")
        check("#surface", "Current / show r18")
        assert get("/v1/gigs/brunch/bundle") == pending
        latest = get()
        assert (
            get(base + "/actors/set/replay?cursor=" + str(latest["cursor"]))["state"]
            == latest["state"]
        )
        trust = get("/v1/key")
        report["results"]["chord_editor"] = 1
        ctx.set_offline(True)
        page.reload()
        check("#mode", "Offline")
        check("#surface .chord-summary", summary)
        lines = ["Pale morning at the pier"] * 2 + ["Pale at the pier"]
        assert ui("#surface .lyric").all_text_contents() == lines
        markings = ui("#surface [data-chord]")
        assert markings.all_text_contents() == ["rning", "rning", "ier"]
        assert markings.evaluate_all(
            """spans=>spans.map(s=>[s.dataset.chord,s.previousSibling.textContent])"""
        ) == [["Am", "mo"], ["Am", "mo"], ["F", "p"]]
        assert markings.evaluate_all("""spans=>spans.every(s=>{
          const r=document.createRange(); r.selectNode(s.previousSibling);
          const a=r.getBoundingClientRect(),b=s.getBoundingClientRect();
          return b.left>a.left && Math.abs(a.right-b.left)<1 && getComputedStyle(s,'::before').content.includes(s.dataset.chord)
        })""")
        assert ui("#surface .chord-summary").evaluate(
            "e=>e.scrollWidth<=e.clientWidth && e.scrollHeight<=e.clientHeight"
        )
        capture("offline")
        ui("#surface .bar-cue").last.scroll_into_view_if_needed()
        expect(ui("#surface .bar-cue").last).to_be_in_viewport(ratio=0.96)
        capture("last")
        page.set_viewport_size({"width": 1280, "height": 850})
        ui("#surface").evaluate("e=>e.scrollTop=0")
        expect(ui("#surface .bar-cue").last).to_be_in_viewport(ratio=0.96)
        capture("guitar")
        click("Vocal")
        assert not ui("#surface [data-chord],#surface .chord-summary").count()
        assert ui("#surface .lyric").all_text_contents() == lines
        assert (
            ui("#surface .bar-cue").all_text_contents() == ["Bar 3 · Beat 2 · Hold"] * 3
        )
        capture("vocal")
        (out / "chords.json").write_text(
            json.dumps(
                {
                    "loaded": original,
                    "incoming": pending,
                    "trusted": trust,
                    "copy": copy,
                    "summary": summary,
                },
                indent=2,
                sort_keys=True,
            )
            + "\n"
        )
        # Re-sign the modified chart and its containing show so the reader
        # has to check the graph itself. The ephemeral signer stays in Chromium.
        for bad in [
            "valid",
            "downgrade",
            "old",
            "absent",
            "dangling",
            "fraction",
            "negative",
            "overflow",
            "duplicate",
            "extra",
            "summary",
            "tamper",
            "outside",
            "empty",
        ]:
            page.evaluate(
                """async ([base,bad])=>{
             const encode=s=>new TextEncoder().encode(s);
             const hash=async s=>[...new Uint8Array(await crypto.subtle.digest('SHA-256',encode(s)))].map(n=>n.toString(16).padStart(2,'0')).join('');
             const body=structuredClone(base);
             if(bad==='downgrade')body.schema='bandplan.show/4';
             if(bad==='old')body.schema='bandplan.show/3';
             for(const row of body.rows.slice(1)){
              const c=row.chart,m=c.chordAnchors,w=m['glass.w1'];
              if(bad==='absent')delete c.chordAnchors;
              if(bad==='dangling')m['glass.w0']={id:'unbound',offset:1};
              if(bad==='outside')m['gone']={id:'x',offset:1};
              if(bad==='fraction')w.offset=1.5;
              if(bad==='negative')w.offset=-1;
              if(bad==='overflow')w.offset=7;
              if(bad==='duplicate')Object.values(m).forEach(x=>x.id=w.id);
              if(bad==='extra')w.text='invalid';
              if(bad==='empty')c.chordAnchors={};
              if(bad==='summary')c.chordSummary='stale';
              if(bad==='tamper'){w.offset=1;continue;}
              row.pin=await hash(JSON.stringify(c,(_,v)=>v&&typeof v==='object'&&!Array.isArray(v)?Object.fromEntries(Object.keys(v).sort().map(k=>[k,v[k]])):v));
             }
             const key=await crypto.subtle.generateKey('Ed25519',false,['sign','verify']);
             const publicKey=[...new Uint8Array(await crypto.subtle.exportKey('raw',key.publicKey))];
             const text=JSON.stringify(body),manifest=await hash(text);
             const signature=[...new Uint8Array(await crypto.subtle.sign('Ed25519',key.privateKey,encode(text)))];
             for(const k of ['activeShow','controller','preview'])localStorage.removeItem('studio/1/'+k);
             localStorage.setItem('studio/1/publicKey',JSON.stringify(publicKey));
             localStorage.setItem('studio/1/bundle',JSON.stringify({body:text,manifest,signature,publicKey}));
            }""",
                [body, bad],
            )
            page.reload()
            check("#mode", "Offline" if bad == "valid" else "Unverified")
            if bad != "valid":
                expect(ui("#surface")).to_be_empty()
        assert not errors, errors
        report["results"]["chord_offline"] = 1
    ctx.close()


def check_sections(browser, out, report):
    """Drive the real section editor and both offline roles on a local worker."""
    ctx = browser.new_context(
        viewport={"width": 1280, "height": 850}, reduced_motion="reduce"
    )
    page = ctx.new_page()
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.set_default_timeout(4600)
    ui = page.locator
    headers = {"X-Studio": "1"}
    base = "/v1/workspaces/brunch"

    def get(path=base + "/actors/set"):
        r = ctx.request.get(url + path, headers=headers)
        assert r.ok, r.status
        return r.json()

    def send(name, **payload):
        actor = get()
        command = {
            "operation_id": str(uuid.uuid4()),
            "scope_id": "brunch",
            "target_actor_id": "set",
            "exchange_id": "brunch.exchange",
            "authority_epoch": actor["epoch"],
            "expected_revision": actor["revision"],
            "graph_revision": actor["graph"],
            "schema_version": 1,
            "action": name,
            "payload": payload,
        }
        reply = ctx.request.post(
            url + base + "/commands",
            headers={**headers, "Origin": url},
            data={"op": "send", "command": command},
        )
        assert reply.ok and reply.json()["status"] == "committed"
        return command["operation_id"]

    def click(name):
        page.get_by_role("button", name=name, exact=True).click()

    def check(selector, value):
        expect(ui(selector)).to_contain_text(value)

    def capture(name):
        assert page.evaluate("""() => document.documentElement.scrollWidth<=innerWidth &&
        ['#inspect','#diff','#surface'].every(q=>{const n=document.querySelector(q);return n.scrollWidth<=n.clientWidth+1;})"""), (
            name
        )
        page.screenshot(path=out / ("sections-" + name + ".png"), full_page=True)

    def apply(name, fragment="After"):
        before = get()["revision"]
        click(name)
        check("#diff", fragment)
        assert get()["revision"] == before
        click("Apply")
        check("#revision", f"r{before + 1} /")

    def arrangement():
        return get()["state"]["charts"]["glass"]["arrangement"]

    def pick(n):
        uid = arrangement()["order"][n - 1]["id"]
        ui(f'[data-node="{uid}"]').click()
        check("#inspect", f"{n} of ")

    def choose(mode):
        ui("#section-mode").select_option(mode)

    with tempfile.TemporaryDirectory() as store, service(store) as url:
        copy = send("Duplicate", slot="slot-glass")
        send("SetReverb", slot=copy, wet=50)
        send("SetTempo", slot=copy, bpm=92)
        send(
            "SaveScene",
            layer="slot",
            slot=copy,
            line="brunch.vocal",
            field="mute",
            value=True,
        )
        send("SaveNotes", layer="show", slot=None, role="guitar", notes={"capo": 3})
        send(
            "EditMetadata",
            song="glass",
            revision=1,
            patch={"notes": "Studio cue draft"},
        )
        page.goto(url)
        page.evaluate("navigator.serviceWorker.ready.then(()=>true)")
        page.wait_for_function("navigator.serviceWorker.controller !== null")
        apply("Publish show", "Pin all")
        click("Rehearsal")
        click("Preview 2 / Sea Glass")
        click("Advance")
        check("#surface", "Current / show r7")
        old = get("/v1/gigs/brunch/bundle")
        cue = get()["state"]["active"]
        click("Structure")
        ui('[data-node="slot-glass"]').click()
        click("Open chart")
        click("Song sections")
        click("Use current line")
        check("#diff", "Verse")
        click("Cancel")
        assert get()["revision"] == 8
        apply("Use current line")
        choose("Lines and cues")
        ui("#insert-token").fill("blue")
        apply("Insert before", "blue [G]morning")
        assert (
            arrangement()["sections"][0]["parts"][0]["lines"][0]["words"][2]
            == "glass.w1"
        )
        apply("Delete word", "Reattach before publishing")
        assert get()["state"]["orphans"] == [
            {"id": "glass.w1", "song": "glass", "chord": "G"}
        ]
        ui("#token-id").select_option("glass.w2")
        apply("Reattach G", "[G]at")
        assert get()["state"]["orphans"] == []
        choose("Parts")
        ui("#part-type").select_option("Instrumental")
        ui("#section-bar").fill("3")
        ui("#section-beat").fill("2")
        ui("#cue-text").fill("Hold")
        ui("#cue-chord").fill("Dm")
        apply("Add part", "Bar 3 · Beat 2")
        choose("New section")
        ui("#first-line").fill("Light,  come home!")
        apply("Add section", "Chorus")
        apply("Repeat shared", "Shared × 2")
        apply("Repeat copy", "Independent")
        refs = arrangement()["order"]
        assert (
            len(refs) == 4
            and refs[1]["section"] == refs[2]["section"] != refs[3]["section"]
        )
        apply("Earlier")
        assert arrangement()["order"][2] == refs[3]
        apply("Undo last edit")
        assert arrangement()["order"] == refs
        pick(2)
        check("#inspect", "positions 2, 3")
        capture("scene")
        choose("Lines and cues")
        ui("#token-text").fill("Bright")
        click("Review word")
        check("#diff", "Bright, come home!")
        capture("review")
        click("Cancel")
        page.set_viewport_size({"width": 375, "height": 812})
        ui("#token-text").scroll_into_view_if_needed()
        capture("narrow")
        apply("Review word", "Bright")
        pick(3)
        check("#inspect", "Bright")
        apply("Make independent")
        assert len({v["section"] for v in arrangement()["order"]}) == 4
        apply("Undo last edit")
        assert arrangement()["order"] == refs
        pick(4)
        check("#inspect", "Light")
        click("Structure")
        apply("Publish show", "loaded show")
        pending = get("/v1/gigs/brunch/candidate")
        assert old == get("/v1/gigs/brunch/bundle") and get()["state"]["active"] == cue
        assert "Studio cue draft" not in pending["body"]
        check("#status", "committed")
        report["results"]["section_editor"] = 1
        click("Rehearsal")
        click("Guitar")
        check("#surface", "Current / show r7")
        check("#surface", "morning")
        click("Review revision")
        check("#diff", "Verse → Chorus → Chorus → Chorus")
        click("Cancel")
        assert get()["state"]["active"] == cue
        apply("Review revision", "Arrangement")
        assert get()["state"]["active"] is None
        click("Preview 2 / Sea Glass")
        click("Advance")
        check(
            "#surface",
            "Current / show r" + str(json.loads(pending["body"])["revision"]),
        )
        assert get("/v1/gigs/brunch/bundle") == pending
        trust = get("/v1/key")
        body = json.loads(pending["body"])
        assert (
            body["schema"] == "bandplan.show/4"
            and body["mix"]["slots"][copy]["brunch.vocal"]["mute"]
        )
        assert [r["bpm"] for r in body["rows"]] == [104, 96, 92]
        assert [r["guitar"] for r in body["rows"]] == [15, 15, 50]
        assert body["rows"][2]["pin"] == body["rows"][1]["pin"]
        latest = get()
        replay = get(base + "/actors/set/replay?cursor=" + str(latest["cursor"]))
        assert replay["state"] == latest["state"] and replay["effects"] == 0
        context_rows = [
            "Pale blue at the pier",
            "Bright,  come home!",
            "Bright,  come home!",
            "Light,  come home!",
        ]
        ctx.set_offline(True)
        page.reload()
        check("#mode", "Offline")
        check("#surface", "Capo 3")
        check("#surface", "Bar 3 · Beat 2 · Dm · Hold")
        assert ui("#surface .lyric").all_text_contents() == context_rows
        expect(ui('#surface [data-word="glass.w2"]')).to_have_attribute(
            "data-chord", "G"
        )
        assert ui("#surface [data-chord]").count() == 1
        capture("offline")
        ui("#surface .lyric").last.scroll_into_view_if_needed()
        expect(ui("#surface .lyric").last).to_be_in_viewport(ratio=0.95)
        capture("last")
        click("Vocal")
        assert (
            ui("#surface [data-chord]").count() == 0
            and ui("#surface .lyric").all_text_contents() == context_rows
        )
        page.set_viewport_size({"width": 1280, "height": 850})
        check("#surface", "Bar 3 · Beat 2 · Hold")
        expect(ui("#surface")).not_to_contain_text("Dm")
        capture("vocal")
        click("Guitar")
        capture("guitar")
        (out / "sections.json").write_text(
            json.dumps(
                {"loaded": old, "incoming": pending, "trusted": trust, "copy": copy},
                indent=2,
                sort_keys=True,
            )
            + "\n"
        )
        # Re-sign the modified chart and its containing show so the reader
        # has to check the graph itself. The ephemeral signer stays in Chromium.
        for bad in [
            "valid",
            "downgrade",
            "dangling",
            "double",
            "gaps",
            "notes",
            "cue",
            "unused",
            "kind",
            "duplicate",
        ]:
            page.evaluate(
                """async ([base,bad])=>{
             const encode=s=>new TextEncoder().encode(s);
             const hash=async s=>[...new Uint8Array(await crypto.subtle.digest('SHA-256',encode(s)))].map(n=>n.toString(16).padStart(2,'0')).join('');
             const body=structuredClone(base);
             if(bad==='downgrade')body.schema='bandplan.show/3';
             for(const row of body.rows.slice(1)){
              const c=row.chart,a=c.arrangement,part=a.sections[0].parts,l=part[0].lines[0];
              if(bad==='dangling')a.order[1].section='x';
              if(bad==='double')l.words[1]=l.words[0];
              if(bad==='gaps')l.gaps.pop();
              if(bad==='notes')l.notes='private';
              if(bad==='cue')part[1].cues[0].beat=0;
              if(bad==='unused')a.order.pop();
              if(bad==='kind')a.sections[0].kind='unrecognized';
              if(bad==='duplicate')a.order[1].id=a.order[0].id;
              row.pin=await hash(JSON.stringify(c,(_,v)=>v&&typeof v==='object'&&!Array.isArray(v)?Object.fromEntries(Object.keys(v).sort().map(k=>[k,v[k]])):v));
             }
             const key=await crypto.subtle.generateKey('Ed25519',false,['sign','verify']);
             const publicKey=[...new Uint8Array(await crypto.subtle.exportKey('raw',key.publicKey))];
             const text=JSON.stringify(body),manifest=await hash(text);
             const signature=[...new Uint8Array(await crypto.subtle.sign('Ed25519',key.privateKey,encode(text)))];
             for(const k of ['activeShow','controller','preview'])localStorage.removeItem('studio/1/'+k);
             localStorage.setItem('studio/1/publicKey',JSON.stringify(publicKey));
             localStorage.setItem('studio/1/bundle',JSON.stringify({body:text,manifest,signature,publicKey}));
            }""",
                [body, bad],
            )
            page.reload()
            check("#mode", "Offline" if bad == "valid" else "Unverified")
            if bad != "valid":
                expect(ui("#surface")).to_be_empty()
        assert not errors, errors
        report["results"]["section_offline"] = 1
    ctx.close()


def check_metadata(browser, out, report):
    """Compare actual signed set, cue and soundcheck across one shared edit."""
    context = browser.new_context(
        viewport={"width": 1280, "height": 850}, reduced_motion="reduce"
    )
    page = context.new_page()
    errors = []
    page.on("pageerror", lambda exc: errors.append(str(exc)))
    page.set_default_timeout(4200)
    ui = page.locator
    headers = {"X-Studio": "1"}
    root = "/v1/workspaces/brunch"
    set_path = root + "/actors/set"
    challenge = "/v1/gigs/brunch/stage?challenge=" + str(uuid.uuid4())
    note = "Studio sample 47"

    def read(path=set_path):
        response = context.request.get(url + path, headers=headers)
        assert response.ok, (response.status, path)
        return response.json()

    def send(action, target="set", **payload):
        actor = read(root + "/actors/" + target)
        command = {
            "operation_id": str(uuid.uuid4()),
            "scope_id": "brunch",
            "exchange_id": "brunch.exchange",
            "target_actor_id": target,
            "authority_epoch": actor["epoch"],
            "graph_revision": actor["graph"],
            "schema_version": 1,
            "expected_revision": actor["revision"],
            "action": action,
            "payload": payload,
        }
        response = context.request.post(
            url + root + "/commands",
            headers={**headers, "Origin": url},
            data={"op": "send", "target": target, "command": command},
        )
        assert response.ok and response.json()["status"] == "committed", (
            response.text()[:170]
        )
        return command["operation_id"]

    def signed():
        return {
            "show": read("/v1/gigs/brunch/bundle"),
            "cue": read(challenge)["snapshot"],
            "plan": read("/v1/gigs/brunch/soundcheck"),
        }

    def click(name):
        page.get_by_role("button", name=name, exact=True).click()

    def capture(name):
        assert page.evaluate("""() => document.documentElement.scrollWidth<=innerWidth &&
        ['#inspect','#diff'].every(q=>{const n=document.querySelector(q);return n.scrollWidth<=n.clientWidth+1;})"""), (
            name
        )
        page.screenshot(path=out / ("metadata-" + name + ".png"), full_page=True)

    def apply(name, fragment):
        rev = read()["revision"]
        click(name)
        expect(ui("#diff")).to_contain_text(fragment)
        assert read()["revision"] == rev
        click("Apply")
        expect(ui("#revision")).to_contain_text(f"r{rev + 1} /")

    with tempfile.TemporaryDirectory() as store:
        with service(store, directory_owner=True) as url:
            copy = send("Duplicate", slot="slot-glass")
            send("SetTempo", slot=copy, bpm=92)
            send("SetReverb", slot=copy, wet=50)
            person = "p-c73b1d"
            send("SavePerson", "gig", id=person, roles=["Guitarist", "Singer"])
            for line, role, label, channel, width in [
                ("guitar", "Guitarist", "Acoustic", 1, 2),
                ("vocal", "Singer", "Lead vocal", 3, 1),
            ]:
                send(
                    "BindLine",
                    "gig",
                    line="brunch." + line,
                    person=person,
                    role=role,
                    label=label,
                    device="A",
                    channel=channel,
                    width=width,
                    monitor="meter",
                )
            page.goto(url)
            page.evaluate("navigator.serviceWorker.ready.then(()=>true)")
            page.wait_for_function("navigator.serviceWorker.controller !== null")
            apply("Publish show", "Pin all 3")
            click("Rehearsal")
            click("Preview 2 / Sea Glass")
            click("Advance")
            expect(ui("#surface")).to_contain_text("Current / show r4")
            original = signed()
            click("Structure")
            ui('[data-node="slot-glass"]').click()
            click("Open chart")
            click("Edit shared song")
            expect(ui("#inspect")).to_contain_text("2, 3")
            ui("#song-key").fill("Z")
            click("Review song")
            assert not ui("#review").is_visible()
            patch = {
                "title": "Sea Glass Suite",
                "originalArtist": "Écho Trio",
                "year": 2026,
                "key": "B♭ minor",
                "bpm": 108,
                "copyright": "© Demo Ensemble",
                "provenance": "Studio sketch 4",
                "notes": note + "\nDo not project",
            }
            for key, value in patch.items():
                ui("#song-" + key).fill(str(value))
            capture("song")
            ui("#song-title").press("Enter")
            for fragment in [
                "Sea Glass → Sea Glass Suite",
                "96 → 108",
                "Slot 2 · Chart",
                "108 BPM · 15% guitar",
                "Slot 3 · Override",
                "92 BPM · 50% guitar",
                note,
            ]:
                expect(ui("#diff")).to_contain_text(fragment)
            capture("review")
            click("Cancel")
            assert read()["revision"] == 5
            page.set_viewport_size({"width": 375, "height": 812})
            ui("#song-notes").scroll_into_view_if_needed()
            capture("narrow")

            # Lose one request before delivery, then lose only the reply.
            # Neither branch may persist note text or silently repeat a write.
            def lose_response(route):
                assert route.fetch().json()["status"] == "committed"
                route.abort()

            for delivered in (False, True):
                click("Review song")
                expect(ui("#diff")).to_contain_text("92 BPM")
                page.route(
                    "**/commands",
                    lose_response if delivered else lambda route: route.abort(),
                    times=1,
                )
                click("Apply")
                expect(ui("#status")).to_have_text(
                    "No receipt. Reconcile before another change."
                )
                assert read()["revision"] == 5 + delivered, (
                    delivered,
                    read()["revision"],
                )
                assert note not in page.evaluate("JSON.stringify(localStorage)")
                page.reload()
                click("Reconcile")
                expect(ui("#retry")).to_be_hidden()
                if not delivered:
                    expect(ui("#status")).to_contain_text("Review the song again")
                else:
                    expect(ui("#status")).to_contain_text("committed at r6")
                assert read()["revision"] == 5 + delivered, (
                    delivered,
                    read()["revision"],
                )
                expect(ui("#inspect")).to_contain_text("Edit shared song")
                if not delivered:
                    click("Edit shared song")
                    for key, value in patch.items():
                        ui("#song-" + key).fill(str(value))
            after = read()["state"]
            assert after["studioNotes"] == {"glass": patch["notes"]}
            assert [r["bpm"] for r in after["rows"]] == [104, 108, 92]
            assert [r["guitar"] for r in after["rows"]] == [15, 15, 50]
            assert original == signed()
            click("Edit shared song")
            ui("#song-year").fill("")
            apply("Review song", "2026 → —")
            assert "year" not in read()["state"]["charts"]["glass"]
            apply("Undo last edit", "— → 2026")
            click("Edit shared song")
            ui("#song-title").fill("Lost update")
            click("Review song")
            expect(ui("#diff")).to_contain_text("Lost update")
            send("EditMetadata", song="glass", revision=4, patch={"notes": note})
            click("Apply")
            expect(ui("#status")).to_contain_text("Revision changed")
            click("Edit shared song")
            expect(ui("#song-title")).to_have_value(patch["title"])
            expect(ui("#song-notes")).to_have_value(note)
            expect(ui("#song-year")).to_have_value("2026")
            report["results"]["metadata_editor"] = 1
            click("Structure")
            apply("Publish show", "loaded show")
            incoming = read("/v1/gigs/brunch/candidate")
            current = read()
            assert original == signed()
            assert current["state"]["active"] == after["active"]
            assert current["state"]["published"] == after["published"]
            rows = json.loads(incoming["body"])["rows"]
            assert rows[0] == after["rows"][0]
            assert (
                rows[1]["chart"] == rows[2]["chart"]
                and rows[1]["pin"] == rows[2]["pin"]
            )
            assert rows[1]["chart"]["revision"] == 5
            for k, v in patch.items():
                if k != "notes":
                    assert rows[1]["chart"][k] == v
            assert note not in json.dumps(
                [
                    original,
                    incoming,
                    current["trace"],
                    page.evaluate("JSON.stringify(localStorage)"),
                ]
            )
            export = {
                "trusted": read("/v1/key"),
                "copy": copy,
                "before": original,
                "after": signed(),
                "candidate": incoming,
            }
            click("Rehearsal")
            context.set_offline(True)
            page.reload()
            expect(ui("#mode")).to_have_text("Offline")
            expect(ui("#surface")).to_contain_text("Current / show r4")
            expect(ui("#surface")).to_contain_text("96 BPM")
            click("Compare revision")
            for slot in ["slot-glass", copy]:
                group = ui(f'[data-occurrence="{slot}"]')
                for value in [
                    "Sea Glass → Sea Glass Suite",
                    "G → B♭ minor",
                    "Écho Trio",
                    "Chart BPM96 → 108",
                    "2026",
                    "© Demo Ensemble",
                    "Studio sketch 4",
                ]:
                    expect(group).to_contain_text(value)
            expect(ui(f'[data-occurrence="{copy}"]')).not_to_contain_text("Tempo92")
            expect(ui("body")).not_to_contain_text(note)
            capture("offline")
            page.goto("about:blank")
            context.set_offline(False)
        with service(store, directory_owner=True) as url:
            assert signed() == original
            assert read("/v1/gigs/brunch/candidate") == incoming
            assert read()["state"] == current["state"]
            assert (
                read(set_path + "/replay?cursor=" + str(current["cursor"]))["state"]
                == current["state"]
            )
            assert not errors, errors
            (out / "metadata.json").write_text(
                json.dumps(export, indent=2, sort_keys=True) + "\n"
            )
            report["results"]["metadata_stage"] = 1
    context.close()


def check_assignments(browser, out, report):
    """Export the two reviewed synthetic soundchecks for independent Swift playout."""
    context = browser.new_context(
        viewport={"width": 1280, "height": 832}, reduced_motion="reduce"
    )
    page = context.new_page()
    page.set_default_timeout(5000)
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    ui = page.locator
    base = "/v1/workspaces/brunch/actors/"
    gig = base + "gig"
    route = "/v1/gigs/brunch/soundcheck"
    stage = "/v1/gigs/brunch/stage?challenge=" + str(uuid.uuid4())
    show = "/v1/gigs/brunch/bundle"

    def read(path=gig, status=200):
        r = context.request.get(url + path, headers={"X-Studio": "1"})
        assert r.status == status, (path, r.status, r.text()[:120])
        return r.json()

    def click(name):
        page.get_by_role("button", name=name, exact=True).click()

    def pick(line):
        ui(f'[data-node="{line}"]').click()

    def capture(name):
        assert page.evaluate("""() => document.documentElement.scrollWidth<=innerWidth &&
          ['#inspect','#tabs','#surface','#diff'].every(q=>{const el=document.querySelector(q);return el.scrollWidth<=el.clientWidth+1;})"""), (
            name
        )
        page.screenshot(path=out / ("input-" + name + ".png"), full_page=True)

    def apply(name, fragment):
        rev = read()["revision"]
        click(name)
        expect(ui("#diff")).to_contain_text(fragment)
        assert read()["revision"] == rev
        click("Apply")
        expect(ui("#revision")).to_contain_text(f"r{rev + 1} /")
        saved = read()
        replay = read(gig + "/replay?cursor=" + str(saved["cursor"]))
        assert replay["state"] == saved["state"] and replay["effects"] == 0
        return saved["state"]["directory"].get("assignments", {})

    g, v = "brunch.guitar", "brunch.vocal"
    with tempfile.TemporaryDirectory() as store:
        with service(store, directory_owner=True) as url:
            page.goto(url)
            click("Publish show")
            click("Apply")
            expect(ui("#revision")).to_contain_text("r1 /")
            click("Rehearsal")
            click("Preview 2 / Sea Glass")
            click("Advance")
            expect(ui("#revision")).to_contain_text("r2 /")
            original, active, trust = read(show), read(stage), read("/v1/key")
            assert json.loads(active["snapshot"]["body"])["slot"] == "slot-glass"
            click("Gig")
            click("Inputs")
            pick(g)
            expect(ui("#inspect")).to_contain_text("Guitarist")
            click("Edit people")
            ui("#person-roles").fill("Guitarist, Singer, Artist Liaison")
            apply("Review person", "Artist Liaison")
            ui("#person-id").select_option("p-36daf2")
            ui("#person-roles").fill("Backup Singer")
            apply("Review person", "Backup Singer")
            click("Inputs")
            pick(g)
            ui("#input-label").select_option("Acoustic")
            ui("#input-width").select_option("2")
            ui("#input-monitor").select_option("meter")
            click("Review input")
            expect(ui("#diff")).to_contain_text("Stereo pair")
            click("Cancel")
            assert read()["revision"] == 2
            first = apply("Review input", "1 + 2")
            assert read(route, 409)["error"] == "UnboundLine"
            pick(v)
            ui("#input-person").select_option("p-c73b1d")
            ui("#input-channel").select_option("2")
            expect(ui("#inspect")).to_contain_text("Channel in use by Acoustic")
            expect(page.get_by_role("button", name="Review input")).to_be_disabled()
            capture("conflict")
            ui("#input-device").select_option("B")
            expect(ui("#inspect")).to_contain_text("Use device A")
            ui("#input-device").select_option("A")
            ui("#input-channel").select_option("3")
            ui("#input-label").select_option("Lead vocal")
            both = apply("Review input", "Lead vocal")
            assert both[g] == first[g] and both[g]["person"] == both[v]["person"]
            shared = read(route)
            shared_trial = read(route + "/readings")
            assert shared_trial["manifest"] == shared["manifest"]
            assert list(shared_trial["trials"]) == ["A"]
            assert [b["absent"] for b in shared_trial["trials"]["A"]] == [
                [],
                [],
                [g, v],
                [g, v],
                [],
                [],
            ]
            assert json.loads(shared["body"])["lines"] == [
                both[g]["line"],
                both[v]["line"],
            ]
            pick("desk")
            click("Check signed inputs")
            expect(ui("#inspect")).to_contain_text("Gig r4")
            click("Disconnect A")
            expect(ui("[data-strip] strong")).to_have_text(["Missing", "Missing"])
            expect(ui("#input-reading strong")).to_have_text(["Silent", "Silent"])
            capture("loss")
            click("Reconnect A")
            expect(ui("[data-strip] strong")).to_have_text(["Connected", "Connected"])
            click("Edit people")
            ui("#person-roles").fill("Guitarist")
            click("Review person")
            expect(ui("#status")).to_contain_text("Change or clear")
            assert read(route) == shared
            click("Inputs")
            pick(v)
            ui("#input-label").select_option("Vocal")
            click("Review input")
            expect(ui("#review")).to_be_visible()
            other = context.new_page()
            other.goto(url + "/#brunch/Gig/inputs")
            other.locator('[data-node="brunch.vocal"]').click()
            other.locator("#input-person").select_option("p-36daf2")
            other.locator("#input-label").select_option("Backing vocal")
            other.locator("#input-channel").select_option("1")
            other.get_by_role("button", name="Review input", exact=True).click()
            other.get_by_role("button", name="Apply", exact=True).click()
            expect(other.locator("#revision")).to_contain_text("r5 /")
            other.close()
            click("Apply")
            expect(ui("#status")).to_contain_text("Revision changed")
            moved = read()["state"]["directory"]["assignments"]
            assert moved[g] == both[g] and moved[v]["id"] == both[v]["id"]
            assert (
                moved[v]["line"]["device"] == "B"
                and moved[v]["role"] == "Backup Singer"
            )
            assert moved[v]["line"]["label"] == "Backing vocal"
            pick("desk")
            page.route("**" + route, lambda r: r.fulfill(json=shared))
            click("Check signed inputs")
            expect(ui("#status")).to_contain_text("soundcheck changed")
            expect(ui("[data-strip]")).to_have_count(0)
            page.unroute("**" + route)
            page.route(
                "**" + route + "/readings", lambda r: r.fulfill(json=shared_trial)
            )
            click("Check signed inputs")
            expect(ui("#status")).to_contain_text("another plan")
            expect(ui("#input-reading")).to_have_count(0)
            page.unroute("**" + route + "/readings")
            pick(v)
            cleared = apply("Review clear", "Clear assignment")
            assert cleared == first and read(route, 409)["error"] == "UnboundLine"
            ui("#input-person").select_option("p-36daf2")
            ui("#input-label").select_option("Backing vocal")
            ui("#input-channel").select_option("1")
            ui("#input-monitor").select_option("meter")
            fixed = apply("Review input", "Backup Singer")
            assert fixed[v]["id"] != both[v]["id"] and fixed[g] == both[g]
            split = read(route)
            split_trial = read(route + "/readings")
            assert split_trial["manifest"] == split["manifest"]
            assert sorted(split_trial["trials"]) == ["A", "B"]
            for device, affected in [("A", g), ("B", v)]:
                blocks = split_trial["trials"][device]
                assert [b["absent"] for b in blocks] == [
                    [],
                    [],
                    [affected],
                    [affected],
                    [],
                    [],
                ]
                assert [blocks[2]["left"], blocks[2]["right"]] == (
                    [5 / 32, 5 / 32] if device == "A" else [1 / 32, 2 / 32]
                )
                assert blocks[1] == blocks[5]
            assert json.loads(split["body"])["lines"] == [
                fixed[g]["line"],
                fixed[v]["line"],
            ]
            assert read(stage) == active and read(show) == original
            page.goto("about:blank")
        with service(store, directory_owner=True) as url:
            page.set_viewport_size({"width": 375, "height": 812})
            page.goto(url)
            click("Gig")
            click("Inputs")
            click("Check signed inputs")
            expect(ui("#inspect")).to_contain_text("Gig r7")
            expect(ui("#input-reading strong")).to_have_text(
                ["-14.5 dBFS", "-13.2 dBFS"]
            )
            click("Disconnect A")
            expect(ui("[data-strip] strong")).to_have_text(["Missing", "Connected"])
            click("Reconnect A")
            expect(ui("[data-strip] strong")).to_have_text(["Connected", "Connected"])
            expect(ui("[data-strip] span")).to_have_text(["Acoustic", "Backing vocal"])
            expect(ui("#input-reading strong")).to_have_text(
                ["-14.5 dBFS", "-13.2 dBFS"]
            )
            capture("rejoin")
            pick(g)
            expect(ui("#input-width")).to_have_value("2")
            expect(ui("#input-label")).to_have_value("Acoustic")
            capture("narrow")
            assert (
                read(route) == split
                and read(show) == original
                and read(stage)["snapshot"] == active["snapshot"]
            )
            assert read()["state"]["directory"]["assignments"] == fixed
            cache = page.evaluate("JSON.stringify(localStorage)")
            report["results"]["assignment_editor"] = 1
            page.goto("about:blank")
        with service(store) as url:
            assert read(route, 403)["error"] == "PermissionDenied"
            assert read(route + "/readings", 403)["error"] == "PermissionDenied"
            assert read(show) == original
            assert read(stage)["snapshot"] == active["snapshot"]
        for word in [
            "p-36daf2",
            "p-c73b1d",
            "Kit Example",
            "Artist Liaison",
            "kit@",
            "555 0104",
            "side entrance",
            "harbor.invalid",
        ]:
            assert word not in json.dumps([cache, original, active, shared, split])
        assert not errors, errors
        (out / "input-readings.json").write_text(
            json.dumps(
                {"shared": shared_trial, "split": split_trial}, sort_keys=True, indent=2
            )
            + "\n"
        )
        (out / "inputs.json").write_text(
            json.dumps(
                {
                    "shared": shared,
                    "split": split,
                    "trusted": trust,
                    "show": original,
                    "cue": active["snapshot"],
                },
                sort_keys=True,
                indent=2,
            )
            + "\n"
        )
        report["results"]["assignment_private"] = 1
    context.close()


def check_sealed(browser, out, report):
    """Four disposable profiles. The browser keeps its signing and decryption handles."""
    errors, posted, receipts, reads = [], [], [], []
    marker = "Blue lantern · after four bars"
    path = "/v1/workspaces/brunch/commands"
    api = "/v1/gigs/brunch/"
    profiles = []
    for width in [1280, 375, 1280, 375]:
        context = browser.new_context(
            viewport={"width": width, "height": 832}, reduced_motion="reduce"
        )
        p = context.new_page()
        p.set_default_timeout(6000)
        p.on("pageerror", lambda e: errors.append(str(e)))
        p.on("request", lambda req: posted.append(req.post_data or ""))
        profiles.append(p)
    owner, singer, guitar, other = profiles

    def get(s, status=200):
        r = owner.request.get(url + s, headers={"X-Studio": "1"})
        assert r.status == status, (s, r.status)
        return r.json()

    def post(body, status=200):
        r = owner.request.post(
            url + path, data=body, headers={"Origin": url, "X-Studio": "1"}
        )
        assert r.status == status, (r.status, r.text()[:90])
        return r.json()

    def state():
        return get("/v1/workspaces/brunch/actors/set")

    def command(action, **payload):
        c = {
            "operation_id": str(uuid.uuid4()),
            "scope_id": "brunch",
            "target_actor_id": "set",
            "exchange_id": "brunch.exchange",
            "graph_revision": 1,
            "authority_epoch": 1,
            "schema_version": 1,
            "action": action,
            "expected_revision": state()["revision"],
            "payload": payload,
        }
        assert post({"op": "send", "command": c})["status"] == "committed"
        return c["operation_id"]

    def click(p, text):
        p.get_by_role("button", name=text, exact=True).click()

    def title(p, name):
        expect(p.locator("#change")).to_have_text(name, timeout=12000)

    def open_profile(p, role):
        route = url + "/#brunch/Rehearsal"
        if p.url == route:
            p.reload()
        else:
            p.goto(route)
        p.evaluate("navigator.serviceWorker.ready.then(()=>true)")
        p.wait_for_function("navigator.serviceWorker.controller!==null")
        click(p, role)
        click(p, "Private notes")

    def capture(p, name):
        assert p.evaluate("""() => document.documentElement.scrollWidth<=innerWidth &&
            ['#diff','#actions','#review'].every(q=>{
                const e=document.querySelector(q);return e.scrollWidth<=e.clientWidth+1;
            })"""), name
        p.screenshot(path=out / ("sealed-" + name + ".png"), full_page=True)

    def enroll(p, role):
        open_profile(p, "Mixer" if role == "Owner" else role)
        title(p, "Pair this browser")
        assert p.locator("#private-role").input_value() == role
        click(p, "Review pairing")
        click(p, "Create key")
        title(p, "Pair performers" if role == "Owner" else "Player pairing")
        if role != "Owner":
            code = p.locator("#player-code").input_value()
            click(p, "Close")
            return code

    def record(p):
        return p.evaluate("""async () => {
          const db=await new Promise(ok=>{let r=indexedDB.open('brunch.private/1'); r.onsuccess=()=>ok(r.result)});
          const records=await new Promise(ok=>{let r=db.transaction('local').objectStore('local').getAll();r.onsuccess=()=>ok(r.result)});
          db.close();
          return {private:records.filter(t=>t.signer).every(t=>!t.signer.extractable&&(!t.opener||!t.opener.extractable)),
            stored:JSON.stringify([localStorage,sessionStorage,records])}
        }""")

    def review():
        title(owner, "Private note")
        owner.locator("#private-player").select_option("Vocal")
        owner.locator("#private-slot").select_option("slot-glass")
        owner.locator("#private-text").fill(marker)
        click(owner, "Review note")
        title(owner, "Review private note")
        expect(owner.locator("#diff")).to_contain_text("2 / Sea Glass")
        expect(owner.locator("#diff")).to_contain_text(marker)

    def lose(route):
        r = route.fetch()
        assert r.ok
        receipts.append(r.json())
        route.abort()

    def retain(route):
        r = route.fetch()
        reads.append(r.json())
        route.fulfill(response=r)

    def unwrap(p, letter, wrong_slot=False):
        # Try the same packet with the profile's actual private handle. This
        # check runs outside the role picker and the application's decoder.
        return p.evaluate(
            """async ([letter,other])=>{
          const db=await new Promise(resolve=>{
            const q=indexedDB.open('brunch.private/1');q.onsuccess=()=>resolve(q.result)
          });
          const profile=await new Promise(resolve=>{
            const q=db.transaction('local').objectStore('local').get('device');
            q.onsuccess=()=>resolve(q.result)
          });
          db.close();
          if(!profile.opener || profile.opener.extractable)throw Error('Bad device');
          const p=letter.packet;
          const tag=['brunch.sealed/1',p.grant,p.role,other?'slot-cedar':p.slot,letter.id,letter.expected];
          const label=new TextEncoder().encode(JSON.stringify(tag));
          const cipher=Uint8Array.from(p.cipher.match(/../g),x=>parseInt(x,16));
          try {
            const clear=new Uint8Array(await crypto.subtle.decrypt({name:'RSA-OAEP',label},profile.opener,cipher));
            if(clear.length!==256)throw Error('Wrong size');
            const end=clear.indexOf(0);
            const digest=await crypto.subtle.digest('SHA-256',clear.subarray(0,end===-1?256:end));
            clear.fill(0);
            return Array.from(new Uint8Array(digest),x=>x.toString(16).padStart(2,'0')).join('');
          } catch(e) {
            if(e.name==='OperationError')return null;
            throw e;
          }
        }""",
            [letter, wrong_slot],
        )

    def alter(route):
        r = route.fetch()
        m = r.json()
        d = json.loads(m["body"])
        d["letter"]["packet"]["cipher"] = "00" * 384
        m["body"] = json.dumps(d)
        route.fulfill(response=r, json=m)

    with tempfile.TemporaryDirectory() as temp:
        approved = Path(temp) / "approved.json"
        with service(temp) as url:
            port = int(url.rsplit(":", 1)[1])
            sibling = command("Duplicate", slot="slot-glass")
            command("Publish", profile="brunch.synthetic/1")
            bundle = get(api + "bundle")
            pin = bundle["manifest"]
            command("Cue", manifest=pin, sequence=0, preview=2, slot="slot-glass")
            before = state()
            challenge = api + "stage?challenge=" + str(uuid.uuid4())
            active = get(challenge)["snapshot"]
            trusted = get("/v1/key")
            codes = [enroll(guitar, "Guitar"), enroll(singer, "Vocal")]
            enroll(other, "Vocal")
            enroll(owner, "Owner")
            owner.locator("#player-codes").fill("\n".join(codes))
            click(owner, "Review players")
            title(owner, "Review players")
            capture(owner, "pair")
            with owner.expect_download() as download:
                click(owner, "Save public file")
            download.value.save_as(approved)
            assert get(api + "note-grant", 403)["error"] == "PermissionDenied"
        with service(temp, port, note_grants=approved) as url:
            open_profile(owner, "Mixer")
            review()
            capture(owner, "review")
            click(owner, "Cancel")
            assert marker not in owner.locator("body").text_content()
            assert not [x for x in posted if "SealNote" in x]
            click(owner, "Private notes")
            review()
            owner.route("**" + path, lose, times=1)
            click(owner, "Send note")
            title(owner, "Check delivery")
            capture(owner, "lost")
            assert marker not in record(owner)["stored"]
        with service(temp, port, note_grants=approved) as url:
            open_profile(owner, "Mixer")
            title(owner, "Check delivery")
            with owner.expect_response(url + path) as r:
                click(owner, "Retry delivery")
            title(owner, "Private note saved")
            receipts.append(r.value.json())
            assert receipts[0] == receipts[1]
            click(owner, "Close")
            assert before["state"] == state()["state"]
            assert active == get(challenge)["snapshot"] and bundle == get(
                api + "bundle"
            )
            with owner.expect_download() as download:
                click(owner, "Export show")
            assert json.loads(download.value.path().read_bytes()) == bundle
            assert get("/v1/workspaces/brunch/actors/mail", 404)["error"] == "NoRoute"
            signin = get(api + "note-grant")
            singer.route("**" + path, retain, times=1)
            open_profile(singer, "Vocal")
            title(singer, "Private note")
            expect(singer.locator(".private-line")).to_have_text(marker)
            capture(singer, "vocal")
            letter = json.loads(reads[0]["body"])["letter"]
            checks = [unwrap(p, letter) for p in (singer, guitar, other)] + [
                unwrap(singer, letter, True)
            ]
            assert checks == [
                hashlib.sha256(marker.encode()).hexdigest(),
                None,
                None,
                None,
            ]
            click(singer, "Close")
            click(singer, "Guitar")
            click(singer, "Private notes")
            expect(singer.locator("#diff")).to_contain_text("paired player role")
            assert marker not in singer.locator("body").text_content()
            click(singer, "Close")
            open_profile(guitar, "Guitar")
            expect(guitar.locator("#diff")).to_contain_text("No private note")
            click(guitar, "Close")
            open_profile(other, "Vocal")
            title(other, "Private note unavailable")
            capture(other, "denied")
            click(other, "Close")
            click(singer, "Vocal")
            singer.route("**" + path, alter, times=1)
            click(singer, "Private notes")
            title(singer, "Private note unavailable")
            assert marker not in singer.locator("body").text_content()
            click(singer, "Close")
            singer.context.set_offline(True)
            singer.reload()
            expect(singer.locator("#mode")).to_have_text("Offline")
            click(singer, "Private notes")
            expect(singer.locator(".private-line")).to_have_text(marker)
            expect(singer.locator("#diff")).to_contain_text("Offline copy")
            capture(singer, "offline")
            singer.keyboard.press("Escape")
            assert marker not in singer.locator("body").text_content()
            singer.evaluate("Date.now=()=>Number.MAX_SAFE_INTEGER")
            click(singer, "Private notes")
            title(singer, "Private note unavailable")
            assert marker not in singer.locator("body").text_content()
            click(singer, "Close")
            singer.context.set_offline(False)
            command("Cue", manifest=pin, sequence=1, preview=2, slot=sibling)
            open_profile(singer, "Vocal")
            expect(singer.locator("#diff")).to_contain_text("No private note")
            click(singer, "Close")
            open_profile(owner, "Mixer")
            review()
            command("SetTempo", slot="slot-glass", bpm=108)
            command("Publish", profile="brunch.synthetic/1", basedOn=pin)
            assert get(api + "bundle") == bundle
            incoming = get(api + "candidate")
            command("Rebase", loaded=pin, incoming=incoming["manifest"], sequence=2)
            click(owner, "Send note")
            title(owner, "Delivery refused")
            capture(owner, "stale")
            assert get(api + "bundle") == incoming
            assert get(api + "note-grant", 403)["error"] == "PermissionDenied"
            open_profile(singer, "Vocal")
            title(singer, "Player pairing")
            assert marker not in singer.locator("body").text_content()
            for p in profiles:
                snap = record(p)
                assert snap["private"] and marker not in snap["stored"]
                p.context.close()
        writes = [json.loads(x) for x in posted if "SealNote" in x]
        assert len(writes) == 3 and writes[0] == writes[1] and writes[-1] != writes[0]
        assert not errors, errors
        assert not any(marker in x or "Blue lantern" in x for x in posted)
        for f in Path(temp).glob("*.sqlite*"):
            assert b"Blue lantern" not in f.read_bytes()
        with closing(sqlite3.connect(Path(temp) / "studio.sqlite")) as db:
            assert db.execute("SELECT rev FROM actors WHERE id='mail'").fetchone() == (
                1,
            )
            assert db.execute(
                "SELECT count(*) FROM events WHERE target='mail'"
            ).fetchone() == (1,)
            assert db.execute(
                "SELECT count(*) FROM feed_outbox WHERE target='mail' AND state='confirmed'"
            ).fetchone() == (1,)
        evidence = {
            "bundle": bundle,
            "active": active,
            "trust": trusted,
            "next": incoming,
            "grant": signin,
            "receipts": receipts,
            "commands": writes,
            "received": reads[0],
            "keyTrials": checks,
            "access": next(json.loads(x) for x in posted if '"op":"inbox"' in x),
            "sibling": sibling,
            "digest": hashlib.sha256(marker.encode()).hexdigest(),
            "profiles": 4,
        }
        assert "Blue lantern" not in json.dumps(evidence)
        (out / "sealed.json").write_text(json.dumps(evidence, indent=2) + "\n")
        report["results"].update(sealed_editor=1, sealed_reader=1, sealed_revision=1)


def check_gig_notes(browser, out, report):
    """Test owner access, a lost reply, and historical reads after the final removal."""
    context = browser.new_context(
        viewport={"width": 1280, "height": 832}, reduced_motion="reduce"
    )
    page = context.new_page()
    page.set_default_timeout(4500)
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    ui = page.locator
    root = "/v1/workspaces/brunch/actors/"
    gig, show = root + "gig", "/v1/gigs/brunch/bundle"
    stage = "/v1/gigs/brunch/stage?challenge=" + str(uuid.uuid4())
    first, cue, changed = (
        "Reserve the back room",
        "Wait for a wave",
        "Check the back room",
    )
    frames = []

    def get(path=gig, status=200):
        response = context.request.get(url + path, headers={"X-Studio": "1"})
        assert response.status == status, (response.status, path)
        return response.json()

    def click(name):
        page.get_by_role("button", name=name, exact=True).click()

    def check(selector, text):
        expect(ui(selector)).to_contain_text(text)

    def private():
        values = page.evaluate("JSON.stringify([localStorage,sessionStorage])")
        assert not any(t in values for t in [first, cue, changed, "Unsent marker"])

    def observe():
        live = get()
        assert live["revision"] == len(frames) + 1
        replay = get(gig + "/replay?cursor=" + str(live["cursor"]))
        assert replay["effects"] == 0 and replay["state"] == live["state"]
        frames.append(
            {
                "cursor": live["cursor"],
                "revision": live["revision"],
                "state": live["state"],
                "digest": replay["digest"],
            }
        )
        private()
        return live["state"].get("directory", {}).get("annotations", [])

    def apply(action, text):
        click(action)
        check("#diff", text)
        assert get()["revision"] == len(frames)
        click("Apply")
        check("#revision", f"r{len(frames) + 1} /")
        return observe()

    def capture(name):
        assert page.evaluate("""() => document.documentElement.scrollWidth<=innerWidth &&
           ['#inspect','#tabs','#surface','#diff'].every(q=>{
             const e=document.querySelector(q);return e.scrollWidth<=e.clientWidth+1;
           })"""), name
        page.screenshot(path=out / ("gig-notes-" + name + ".png"), full_page=True)

    def lose_response(route):
        assert route.fetch().json()["status"] == "committed"
        route.abort()

    with tempfile.TemporaryDirectory() as store:
        with service(store, directory_owner=True) as url:
            page.goto(url)
            page.evaluate("navigator.serviceWorker.ready.then(()=>true)")
            page.wait_for_function("navigator.serviceWorker.controller !== null")
            click("Publish show")
            click("Apply")
            check("#revision", "r1 /")
            click("Rehearsal")
            click("Preview 2 / Sea Glass")
            click("Advance")
            check("#revision", "r2 /")
            bundle, active, trusted = get(show), get(stage)["snapshot"], get("/v1/key")
            playing = get(root + "set")["state"]
            click("Gig")
            ui("#gig-start").fill("2027-06-03T11:30")
            assert apply("Review schedule", "Harbor Hall") == []
            click("Gig notes")
            ui("#annotation-text").fill("Unsent marker")
            click("Review annotation")
            check("#diff", "Gig owner only")
            click("Cancel")
            assert get()["revision"] == 1
            click("Review annotation")
            page.route("**/commands", lambda route: route.abort(), times=1)
            click("Apply")
            check("#status", "No receipt")
            private()
            click("Reconcile")
            check("#status", "Review the gig again")
            assert get()["revision"] == 1
            click("Gig notes")
            ui("#annotation-text").fill(first)
            ui("#annotation-order").fill("5")
            capture("editor")
            click("Review annotation")
            check("#diff", "Gig · Brunch")
            check("#diff", first)
            page.route("**/commands", lose_response, times=1)
            click("Apply")
            check("#status", "Reconcile before another change")
            private()
            pending = page.evaluate(
                "JSON.parse(localStorage.getItem('studio/1/brunch/gig/pending'))"
            )
            assert pending["receiptOnly"] and pending["cmd"]["payload"] is None
            page.reload()
            click("Reconcile")
            check("#status", "committed at r2")
            (saved,) = observe()
            assert saved == {
                "id": pending["cmd"]["operation_id"],
                "target": {"kind": "gig", "id": "brunch"},
                "scope": "owner",
                "text": first,
                "order": 5,
                "kind": "note",
            }
            click("Gig notes")
            ui("#annotation-text").fill(cue)
            ui("#annotation-kind").select_option("cue")
            ui("#annotation-order").fill("3")
            signal, same = apply("Review annotation", cue)
            assert (
                same == saved and signal["kind"] == "cue" and signal["scope"] == "owner"
            )
            page.set_viewport_size({"width": 375, "height": 812})
            click("Gig notes")
            ui("#annotation-item").select_option(saved["id"])
            ui("#annotation-text").fill(changed)
            ui("#annotation-order").fill("1")
            click("Review annotation")
            check("#diff", first)
            check("#diff", changed)
            capture("review")
            click("Apply")
            check("#revision", "r4 /")
            assert observe() == [{**saved, "text": changed, "order": 1}, signal]
            click("Gig notes")
            click("Undo last annotation")
            check("#diff", changed)
            check("#diff", first)
            capture("undo")
            click("Apply")
            check("#revision", "r5 /")
            assert observe() == [signal, saved]
            click("Gig notes")
            ui("#annotation-item").select_option(signal["id"])
            assert apply("Remove annotation", cue) == [saved]
            page.goto("about:blank")
        with service(store, directory_owner=True) as url:
            page.goto(url)
            click("Gig")
            click("Gig notes")
            assert apply("Undo last annotation", cue) == [signal, saved]
            click("Gig notes")
            ui("#annotation-item").select_option(signal["id"])
            assert apply("Remove annotation", cue) == [saved]
            click("Gig notes")
            ui("#annotation-item").select_option(saved["id"])
            assert apply("Remove annotation", first) == []
            assert get()["state"]["directory"]["annotations"] == []
            assert (
                get(gig + "/replay?cursor=" + str(frames[3]["cursor"]))["state"]
                == frames[3]["state"]
            )
            assert get(root + "set")["state"] == playing
            assert get(show) == bundle and get(stage)["snapshot"] == active
            page.goto("about:blank")
            report["results"]["gignote_editor"] = 1
        with service(store) as url:
            denied = {}
            for name, path in [
                ("state", gig),
                ("history", gig + "/replay?cursor=" + str(frames[3]["cursor"])),
                ("receipt", "/v1/receipts/" + saved["id"] + "?scope=brunch"),
            ]:
                response = get(path, 403)
                assert response["error"] == "PermissionDenied" and not set(
                    response
                ).intersection(["state", "input", "catalog", "digest"])
                denied[name] = response["error"]
            latest, selection = get(show), get(stage)["snapshot"]
            assert latest == bundle and selection == active
            for body in [bundle["body"], active["body"]]:
                assert not any(
                    key in body
                    for key in [
                        first,
                        cue,
                        changed,
                        saved["id"],
                        signal["id"],
                        "annotations",
                        "directory",
                    ]
                )
            page.goto(url)
            page.evaluate("navigator.serviceWorker.ready.then(()=>true)")
            page.wait_for_function("navigator.serviceWorker.controller !== null")
            click("Gig")
            check("#status", "needs an owner session")
            expect(page.get_by_role("button", name="Gig notes")).to_have_count(0)
            capture("ordinary")
            click("Rehearsal")
            check("#surface", "Current / show r1")
            context.set_offline(True)
            page.reload()
            check("#mode", "Offline")
            for role in ["Guitar", "Vocal"]:
                click(role)
                check("#surface", "morning")
                assert all(
                    t not in ui("body").inner_text() for t in [first, cue, changed]
                )
            private()
            assert not errors, errors
            report["results"]["gignote_private"] = 1
        (out / "gig-notes.json").write_text(
            json.dumps(
                {
                    "trusted": trusted,
                    "bundle": bundle,
                    "active": active,
                    "after": latest,
                    "selection": selection,
                    "frames": frames,
                    "denied": denied,
                },
                indent=2,
                sort_keys=True,
            )
        )
    context.close()


def check_directory(browser, out, report):
    """One live cue and one private, synthetic venue across three launches."""
    context = browser.new_context(
        viewport={"width": 1280, "height": 832}, reduced_motion="reduce"
    )
    page = context.new_page()
    page.set_default_timeout(4000)
    ui = page.locator
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    base = "/v1/workspaces/brunch"
    gig = base + "/actors/gig"
    show = "/v1/gigs/brunch/bundle"
    stage = "/v1/gigs/brunch/stage?challenge=" + str(uuid.uuid4())
    headers = {"X-Studio": "1"}
    frames = []

    def get(path=gig, code=200):
        r = context.request.get(url + path, headers=headers)
        assert r.status == code, (r.status, path)
        return r.json()

    def click(name):
        page.get_by_role("button", name=name, exact=True).click()

    def pick(name):
        ui(f'[data-node="{name}"]').click()

    def capture(name):
        assert page.evaluate("""() => document.documentElement.scrollWidth<=innerWidth &&
            ['#inspect','#tabs','#surface','#diff'].every(q=>{const el=document.querySelector(q);return el.scrollWidth<=el.clientWidth+1;})"""), (
            name
        )
        page.screenshot(path=out / ("directory-" + name + ".png"), full_page=True)

    def apply(name, text):
        before = get()
        click(name)
        expect(ui("#review")).to_be_visible()
        expect(ui("#diff")).to_contain_text(text)
        assert get()["revision"] == before["revision"]
        click("Apply")
        rev = before["revision"] + 1
        expect(ui("#revision")).to_contain_text(f"r{rev} /")
        result = get()
        assert result["revision"] == rev
        replay = get(gig + "/replay?cursor=" + str(result["cursor"]))
        assert replay["effects"] == 0 and replay["state"] == result["state"]
        frames.append(
            {"revision": rev, "digest": replay["digest"], "state": result["state"]}
        )
        return result["state"]

    with tempfile.TemporaryDirectory() as store:
        with service(store, directory_owner=True, venue_history=True) as url:
            page.goto(url)
            click("Publish show")
            click("Apply")
            expect(ui("#revision")).to_contain_text("r1 /")
            click("Rehearsal")
            click("Preview 2 / Sea Glass")
            click("Advance")
            expect(ui("#revision")).to_contain_text("r2 /")
            bundle, active, original = get(show), get(stage), get(base + "/actors/set")
            assert json.loads(active["snapshot"]["body"])["slot"] == "slot-glass"
            click("Gig")
            ui("#gig-start").fill("2027-06-03T11:30")
            apply("Review schedule", "Harbor Hall")
            pick("venue")
            expect(ui("#venue-contact")).to_have_value("")
            click("Edit people")
            expect(ui("#person-id")).to_have_value("p-c73b1d")
            ui("#person-preset").select_option("Manager")
            ui("#person-roles").fill("Manager, MANAGER")
            expect(page.get_by_role("button", name="Review person")).to_be_disabled()
            ui("#person-roles").fill("Manager, Tour Guide")
            capture("people")
            click("Review person")
            expect(ui("#diff")).to_contain_text("grant no permissions")
            click("Cancel")
            assert "directory" not in get()["state"]
            apply("Review person", "Tour Guide")
            ui("#person-id").select_option("p-36daf2")
            ui("#person-preset").select_option("Guitarist")
            apply("Review person", "kit@cedar.invalid")
            click("Back to venue")
            ui("#venue-contact").select_option("p-c73b1d")
            ui("#venue-type").select_option("Arena")
            venue = apply("Review venue", "kit@harbor.invalid")
            assert venue["venues"][0]["contact"] == "p-c73b1d"
            assert venue["directory"]["history"] == []
            click("Venue history")
            click("Review new copy")
            expect(ui("#diff")).to_contain_text("even after")
            assert ui("#diff small").evaluate(
                "(e) => e.getBoundingClientRect().bottom <= e.parentElement.parentElement.getBoundingClientRect().bottom"
            )
            capture("review")
            click("Cancel")
            assert get()["state"] == venue
            held = apply("Review new copy", "kit@harbor.invalid")
            copy = held["directory"]["history"][0]
            assert copy["contact"] == venue["directory"]["people"]["p-c73b1d"]
            assert copy["venue"] == venue["venues"][0]
            pick("people")
            ui("#person-roles").fill("Singer, Owner")
            apply("Review person", "Previous roles")
            page.set_viewport_size({"width": 375, "height": 812})
            pick("venue")
            ui("#venue-contact").select_option("p-36daf2")
            second = apply("Review venue", "kit@cedar.invalid")
            assert second["venues"][0]["contact"] == "p-36daf2"
            capture("venue")
            ui("#venue-contact").select_option("")
            end = apply("Review venue", "Unknown")
            assert end["venues"][0]["contact"] is None
            assert end["directory"]["history"] == [copy]
            assert end["directory"]["people"]["p-c73b1d"]["roles"] == [
                "Singer",
                "Owner",
            ]
            assert end["schedule"] == copy["schedule"]
            assert get(show) == bundle and get(stage) == active
            after = get(base + "/actors/set")
            assert (
                after["state"] == original["state"]
                and after["revision"] == original["revision"]
            )
            cache = page.evaluate("JSON.stringify(localStorage)")
            with closing(sqlite3.connect(Path(store) / "studio.sqlite")) as db:
                notices = [
                    json.loads(x[0])
                    for x in db.execute(
                        "SELECT body FROM feed_outbox WHERE target='gig' ORDER BY ordinal"
                    )
                ]
                assert len(notices) == len(frames)
            for private in [
                "Kit Example",
                "Tour Guide",
                "kit@",
                ".invalid",
                "555 0104",
                "side entrance",
                "10 Example",
                "p-c73b1d",
                "p-36daf2",
            ]:
                assert private not in json.dumps([cache, bundle, active, notices])
            report["results"]["directory_stage"] = 1
            report["results"]["directory_editor"] = 1
            page.goto("about:blank")
        with service(store, directory_owner=True) as url:
            page.goto(url + "/#brunch/Gig")
            pick("history")
            expect(ui("#inspect")).to_contain_text("permission")
            expect(ui("#inspect")).to_contain_text("Tour Guide")
            expect(ui("#inspect")).to_contain_text("kit@harbor.invalid")
            expect(ui("#inspect")).not_to_contain_text("Singer")
            expect(page.get_by_role("button", name="Review new copy")).to_have_count(0)
            capture("history")
            assert get()["state"] == end and get()["catalog"]["retention"] is False
            denied_command = {
                "action": "RememberVenue",
                "operation_id": str(uuid.uuid4()),
                "authority_epoch": get()["epoch"],
                "graph_revision": get()["graph"],
                "expected_revision": len(frames),
                "target_actor_id": "gig",
                "scope_id": "brunch",
                "schema_version": 1,
                "exchange_id": "brunch.exchange",
                "payload": {"venue": "harbor", "confirm": True},
            }
            denied = context.request.post(
                url + base + "/commands",
                headers={**headers, "Origin": url},
                data={"op": "send", "target": "gig", "command": denied_command},
            )
            assert denied.status == 403 and denied.json()["error"] == "PermissionDenied"
            assert get()["state"] == end
            page.goto("about:blank")
        with service(store) as url:
            for path in (gig, gig + "/replay?cursor=1"):
                reply = get(path, 403)
                assert reply["error"] == "PermissionDenied" and "state" not in reply
            get_after_bundle, get_after_activation = get(show), get(stage)["snapshot"]
            assert (
                get_after_bundle == bundle
                and get_after_activation == active["snapshot"]
            )
            assert not errors, errors
            report["results"]["directory_retention"] = 1
    context.close()
    (out / "directory.json").write_text(
        json.dumps(
            {
                "frames": frames,
                "notices": notices,
                "bundle": bundle,
                "activation": active["snapshot"],
                "afterBundle": get_after_bundle,
                "afterActivation": get_after_activation,
            },
            indent=2,
            sort_keys=True,
        )
        + "\n"
    )


def check_gig(browser, out, report):
    """Independent wall time oracle on a machine and browser outside the venue."""
    from zoneinfo import ZoneInfo

    def instant(zone, text, fold=0):
        value = dt.datetime.fromisoformat(text).replace(
            tzinfo=ZoneInfo(zone), fold=fold
        )
        return int(value.timestamp()) * 1000

    east = "America/New_York"
    spring = "2027-03-14T01:30"
    autumn = "2027-11-07T01:30"
    spring_ms = instant(east, spring)
    first, second = instant(east, autumn), instant(east, autumn, 1)
    assert second - first == 3_600_000
    missing = "2027-03-14T02:30"
    assert (
        dt.datetime.fromtimestamp(
            instant(east, missing) / 1000, ZoneInfo(east)
        ).strftime("%Y-%m-%dT%H:%M")
        != missing
    )
    errors = []
    cases = []
    context = browser.new_context(
        viewport={"width": 1280, "height": 832},
        timezone_id="Asia/Tokyo",
        reduced_motion="reduce",
    )
    page = context.new_page()
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.set_default_timeout(4500)
    ui = page.locator
    headers = {"X-Studio": "1"}
    base = "/v1/workspaces/brunch"
    gig = base + "/actors/gig"
    show = "/v1/gigs/brunch/bundle"
    stage = "/v1/gigs/brunch/stage?challenge=" + str(uuid.uuid4())

    def read(path=gig):
        r = context.request.get(url + path, headers=headers)
        assert r.ok, (path, r.status)
        return r.json()

    def state():
        return read()["state"]

    def click(name):
        page.get_by_role("button", name=name, exact=True).click()

    def capture(name):
        assert page.evaluate("""() => document.documentElement.scrollWidth<=innerWidth &&
            ['#inspect','#tabs','#surface'].every(q=>{const el=document.querySelector(q);return el.scrollWidth<=el.clientWidth+1;})"""), (
            page.evaluate(
                """() => ['#inspect','#tabs','#surface'].map(q=>[q,document.querySelector(q).scrollWidth,document.querySelector(q).clientWidth])"""
            )
        )
        page.screenshot(path=out / ("gig-" + name + ".png"), full_page=True)

    def review(name="Review schedule"):
        click(name)
        expect(ui("#review")).to_be_visible()

    def commit():
        previous = read()["revision"]
        click("Apply")
        expect(ui("#revision")).to_contain_text(f"r{previous + 1} /")
        record = read()
        assert record["revision"] == previous + 1
        cases.append(
            {
                "revision": record["revision"],
                "schedule": record["state"]["schedule"],
                "actual": record["state"]["actual"],
            }
        )
        return record["state"]

    with tempfile.TemporaryDirectory() as store:
        with service(store) as url:
            page.goto(url)
            click("Publish show")
            click("Apply")
            expect(ui("#revision")).to_contain_text("r1 /")
            click("Rehearsal")
            click("Preview 2 / Sea Glass")
            click("Advance")
            expect(ui("#revision")).to_contain_text("r2 /")
            pinned = read(show)
            activated = read(stage)
            assert json.loads(activated["snapshot"]["body"])["slot"] == "slot-glass"
            original = read(base + "/actors/set")
            click("Gig")
            expect(ui("#gig-zone")).to_have_text(east)
            assert (
                page.evaluate("Intl.DateTimeFormat().resolvedOptions().timeZone")
                == "Asia/Tokyo"
            )
            assert state()["schedule"] is None
            ui("#gig-start").fill(missing)
            expect(ui(".gig-result")).to_contain_text("does not exist")
            expect(page.get_by_role("button", name="Review schedule")).to_be_disabled()
            ui("#gig-start").fill(spring)
            ui("#gig-duration").fill("90")
            expect(ui(".gig-result")).to_contain_text("2027-03-14 04:00")
            review()
            expect(ui("#diff")).to_contain_text("01:30 · UTC−05:00")
            expect(ui("#diff")).to_contain_text("04:00 · UTC−04:00")
            click("Cancel")
            assert read()["revision"] == 0 and state()["schedule"] is None
            review()
            plan = commit()["schedule"]
            assert plan == {
                "venue": "harbor",
                "zone": east,
                "startMs": spring_ms,
                "endMs": instant(east, "2027-03-14T04:00"),
                "durationMinutes": 90,
            }
            expect(ui('[data-node="schedule"]')).to_contain_text("Clock change")
            capture("spring")
            ui("#gig-mode").select_option("end")
            ui("#gig-end").fill("2027-03-14T01:00")
            expect(ui(".gig-result")).to_contain_text("End must follow start")
            expect(page.get_by_role("button", name="Review schedule")).to_be_disabled()
            ui("#gig-end").fill("2027-03-14T04:20")
            review()
            expect(ui("#diff")).to_contain_text("110 min")
            updated = commit()["schedule"]
            assert updated == dict(
                plan, endMs=instant(east, "2027-03-14T04:20"), durationMinutes=110
            )
            ui("#gig-start").fill(autumn)
            expect(page.get_by_role("button", name="Review schedule")).to_be_disabled()
            expect(ui("#gig-start-fold")).to_be_visible()
            ui("#gig-start-fold").select_option(index=1)
            ui("#gig-mode").select_option("end")
            ui("#gig-end").fill("2027-11-07T01:20")
            expect(page.get_by_role("button", name="Review schedule")).to_be_disabled()
            ui("#gig-end-fold").select_option(index=2)
            expect(ui(".gig-result")).to_contain_text("50 min")
            review()
            expect(ui("#diff")).to_contain_text("01:30 · UTC−04:00")
            expect(ui("#diff")).to_contain_text("01:20 · UTC−05:00")
            capture("fold")
            folded = commit()["schedule"]
            assert folded == dict(
                plan, startMs=first, endMs=second - 600000, durationMinutes=50
            )
            expect(ui("#gig-start-fold")).to_have_value(str(first))
            ui("#gig-start-fold").select_option(index=2)
            review()
            late = commit()["schedule"]
            assert late == dict(folded, startMs=second, endMs=second + 50 * 60000)
            ui('[data-node="actual"]').click()
            ui("#gig-start").fill(autumn)
            ui("#gig-start-fold").select_option(index=2)
            ui("#gig-end").fill("2027-11-07T02:28")
            review("Review actual times")
            measured = commit()
            assert measured["actual"] == {
                "startMs": second,
                "endMs": instant(east, "2027-11-07T02:28"),
            }
            assert measured["schedule"] == late
            capture("actual")
            page.keyboard.press("Escape")
            ui('[data-node="schedule"]').click()
            ui("#gig-venue").select_option("patan")
            expect(ui("#gig-start")).to_have_value("2027-11-07T12:15")
            assert instant("Asia/Kathmandu", "2027-11-07T12:15") == second
            review()
            expect(ui("#diff")).to_contain_text("UTC+05:45")
            moved = commit()
            assert moved["schedule"] == dict(late, zone="Asia/Kathmandu", venue="patan")
            assert moved["actual"] == measured["actual"]
            report["results"]["gig_clock"] = 1

            ui("#gig-duration").fill("80")
            review()
            peer = context.new_page()
            peer.goto(url + "/#brunch/Gig")
            peer.locator("#gig-duration").fill("70")
            peer.get_by_role("button", name="Review schedule").click()
            peer.get_by_role("button", name="Apply", exact=True).click()
            expect(peer.locator("#revision")).to_contain_text("r7 /")
            peer.close()
            click("Apply")
            expect(ui("#status")).to_contain_text("Revision changed")
            saved = read()
            assert saved["revision"] == 7 and saved["state"]["schedule"] == dict(
                moved["schedule"], durationMinutes=70, endMs=second + 70 * 60000
            )
            assert saved["state"]["actual"] == measured["actual"]
            click("Inspect trace")
            expect(ui("#crumb")).to_contain_text("Gig trace")
            click("Replay")
            expect(ui("#replay")).to_contain_text("70 min")
            expect(ui("#replay")).to_contain_text("External effects0")
            actor_replay = read(gig + "/replay?cursor=" + str(saved["cursor"]))
            assert (
                actor_replay["state"] == saved["state"] and actor_replay["effects"] == 0
            )
            assert read(stage) == activated and read(show) == pinned
            after = read(base + "/actors/set")
            assert (
                after["state"] == original["state"]
                and after["revision"] == original["revision"]
            )
            for word in [
                "Harbor Hall",
                "Patan Loft",
                "America/New_York",
                "Asia/Kathmandu",
                "contact",
                "actual",
                "schedule",
            ]:
                assert (
                    word not in pinned["body"]
                    and word not in activated["snapshot"]["body"]
                )
            report["results"]["gig_stage"] = 1
            page.goto("about:blank")
        with service(store) as url:
            page.set_viewport_size({"width": 375, "height": 812})
            page.goto(url + "/#brunch/Gig")
            expect(ui("#gig-duration")).to_have_value("70")
            assert read()["state"] == saved["state"] and read(show) == pinned
            assert read(stage)["snapshot"] == activated["snapshot"]
            ui('[data-node="venue"]').click()
            expect(ui("#inspect")).to_contain_text("Unknown")
            click("Edit schedule")
            ui("#gig-duration").focus()
            page.keyboard.press("Tab")
            page.keyboard.press("Enter")
            expect(ui("#review")).to_be_visible()
            page.keyboard.press("Escape")
            assert read()["revision"] == 7
            ui("#gig-start").fill("2027-11-07T23:30")
            expect(ui(".gig-result")).to_contain_text("2027-11-08 00:40")
            review()
            overnight = commit()
            assert overnight["schedule"]["endMs"] == instant(
                "Asia/Kathmandu", "2027-11-08T00:40"
            )
            assert overnight["actual"] == measured["actual"]
            assert (
                read(stage)["snapshot"] == activated["snapshot"]
                and read(show) == pinned
            )
            expect(ui('[data-node="schedule"]')).to_contain_text(
                "2027-11-07 → 2027-11-08"
            )
            capture("narrow")
            saved = read()
            actor_replay = read(gig + "/replay?cursor=" + str(saved["cursor"]))
            assert actor_replay["effects"] == 0 and actor_replay["state"] == overnight
            assert not errors, errors
            report["results"]["gig_editor"] = 1
    context.close()
    (out / "gig.json").write_text(
        json.dumps(
            {
                "browserZone": "Asia/Tokyo",
                "observations": cases,
                "final": saved["state"],
                "replay": actor_replay,
                "show": pinned,
                "stage": activated["snapshot"],
            },
            indent=2,
        )
        + "\n"
    )


def check_revision(browser, out, report):
    """Run the editor against two actual signed publications and a competing writer."""
    with tempfile.TemporaryDirectory() as temp, service(temp) as url:
        context = browser.new_context(
            viewport={"width": 1280, "height": 850}, reduced_motion="reduce"
        )
        page = context.new_page()
        errors = []
        page.on("pageerror", lambda exc: errors.append(str(exc)))
        page.set_default_timeout(4800)
        base = url + "/v1/workspaces/brunch"
        headers = {"X-Studio": "1"}

        def get(path):
            response = page.request.get(url + path, headers=headers)
            assert response.ok, response.status
            return response.json()

        def state():
            return get("/v1/workspaces/brunch/actors/set")

        def send(action, **payload):
            uid = str(uuid.uuid4())
            command = {
                "operation_id": uid,
                "scope_id": "brunch",
                "target_actor_id": "set",
                "exchange_id": "brunch.exchange",
                "graph_revision": 1,
                "authority_epoch": 1,
                "schema_version": 1,
                "expected_revision": state()["revision"],
                "action": action,
                "payload": payload,
            }
            response = page.request.post(
                base + "/commands",
                headers={**headers, "Origin": url},
                data={"op": "send", "command": command},
            )
            assert response.ok and response.json()["status"] == "committed", (
                response.text()
            )
            return uid

        def click(name):
            page.get_by_role("button", name=name, exact=True).click()

        def apply(name):
            before = state()["revision"]
            click(name)
            expect(page.locator("#review")).to_be_visible()
            click("Apply")
            expect(page.locator("#revision")).to_contain_text(
                "r" + str(before + 1) + " /"
            )
            assert state()["revision"] == before + 1

        def shot(name):
            page.screenshot(path=out / ("revision-" + name + ".png"), full_page=True)

        def export(name):
            with page.expect_download() as download:
                click("Export show")
            path = out / ("revision-" + name + ".json")
            download.value.save_as(path)
            return json.loads(path.read_bytes())

        def text(selector, value):
            expect(page.locator(selector)).to_contain_text(value)

        def inspect():
            click(
                "Compare revision"
                if page.locator("#mode").inner_text() == "Offline"
                or state()["state"].get("lock")
                else "Review revision"
            )
            text("#diff", "1 removed · 1 added · 2 changed")
            for id, expected in [
                (
                    "slot-cedar",
                    [
                        "Removed · 1",
                        "Orphaned · chart, performer notes, mixer override",
                    ],
                ),
                (
                    "slot-glass",
                    [
                        "Position2 → 1",
                        "r1 → r2",
                        "Tempo96 → 108",
                        "Capo 3 → No capo",
                        "-12 dB · Safe default → -18 dB · Occurrence",
                    ],
                ),
                (copy, ["r1 → r2", "After two bars → After four bars", "15% → 50%"]),
                (added, ["Added · 2 · Cedar Street"]),
            ]:
                for value in expected:
                    text(f'[data-occurrence="{id}"]', value)

        (out / "revision-publisher.json").write_text(json.dumps(get("/v1/key")))
        send("SaveNotes", layer="show", slot=None, role="guitar", notes={"capo": 3})
        send(
            "SaveScene",
            layer="slot",
            slot="slot-cedar",
            line="brunch.vocal",
            field="mute",
            value=True,
        )
        send(
            "SaveNotes",
            layer="slot",
            slot="slot-glass",
            role="singer",
            notes={"entrance": "After two bars"},
        )
        copy = send("Duplicate", slot="slot-glass")
        page.goto(url)
        text("#inspect", "Sea Glass")
        page.evaluate("navigator.serviceWorker.ready.then(()=>true)")
        page.wait_for_function("navigator.serviceWorker.controller !== null")
        apply("Publish show")
        click("Rehearsal")
        click("Guitar")
        click("Preview 2 / Sea Glass")
        click("Advance")
        text("#surface", "Current / show r5")
        old = export("loaded")
        current = state()["state"]["active"]
        assert current["slot"]["id"] == "slot-glass"
        send("Remove", slot="slot-cedar")
        added = send("Add", song="cedar")
        send("Move", slot=added, before=copy)
        send("InsertWord", song="glass", before="glass.w1", text="blue")
        send("SetTempo", slot="slot-glass", bpm=108)
        send("SetReverb", slot=copy, wet=50)
        send(
            "SaveNotes",
            layer="slot",
            slot="slot-glass",
            role="guitar",
            notes={"capo": 0},
        )
        send(
            "SaveNotes",
            layer="slot",
            slot=copy,
            role="singer",
            notes={"entrance": "After four bars"},
        )
        send(
            "SaveScene",
            layer="slot",
            slot="slot-glass",
            line="brunch.guitar",
            field="gainTenthsDb",
            value=-180,
        )
        click("Structure")
        click("Refresh")
        expect(page.locator("#revision")).to_contain_text("r15 /")
        apply("Publish show")
        click("Rehearsal")
        text("#surface", "Current / show r5")
        assert export("held") == old
        pending = state()["state"]["candidate"]["manifest"]
        inspect()
        shot("review")
        click("Cancel")
        assert state()["revision"] == 16 and state()["state"]["active"] == current
        inspect()
        send("Publish", profile="brunch.synthetic/1", basedOn=old["manifest"])
        click("Apply")
        text("#status", "Revision changed")
        assert state()["revision"] == 17 and state()["state"]["active"] == current
        incoming = get("/v1/gigs/brunch/candidate")
        assert incoming["manifest"] != pending
        assert get("/v1/gigs/brunch/bundle") == old
        apply("Arm rehearsal")
        text("#inspect", "Armed · silent")
        inspect()
        assert page.get_by_role("button", name="Apply", exact=True).count() == 0
        click("Close")
        click("Preview 2 / Sea Glass")
        click("Advance")
        text("#inspect", "Live · silent")
        text("#surface", "Current / show r5")
        assert state()["state"]["active"]["slot"] == current["slot"]
        shot("held")
        report["results"]["revisionReview"] = 1
        report["observations"]["revisionReview"] = {
            "loaded": old["manifest"],
            "superseded": pending,
            "incoming": incoming["manifest"],
            "retained": "slot-glass",
            "added": added,
            "removed": "slot-cedar",
            "copy": copy,
        }
        context.set_offline(True)
        page.set_viewport_size({"width": 375, "height": 812})
        page.reload()
        text("#mode", "Offline")
        text("#surface", "Current / show r5")
        text("#surface", "Capo 3")
        inspect()
        assert page.evaluate(
            "document.documentElement.scrollWidth<=375 && document.getElementById('diff').scrollWidth<=document.getElementById('diff').clientWidth"
        )
        shot("offline")
        click("Close")
        raw = page.evaluate("localStorage.getItem('studio/1/candidate')")
        changed = json.loads(raw)
        changed["record"]["body"] += " "
        page.evaluate(
            "s=>localStorage.setItem('studio/1/candidate',s)", json.dumps(changed)
        )
        page.reload()
        text("#inspect", "Cannot verify the proposed revision")
        text("#surface", "Current / show r5")
        assert (
            page.get_by_role("button", name="Compare revision", exact=True).count() == 0
        )
        page.evaluate("s=>localStorage.setItem('studio/1/candidate',s)", raw)
        page.set_viewport_size({"width": 1280, "height": 850})
        context.set_offline(False)
        click("Reconnect")
        text("#inspect", "Live · silent")
        apply("End rehearsal")
        click("Preview 2 / Sea Glass")
        apply("Review revision")
        text("#inspect", "Stale preview")
        assert state()["state"]["active"] is None
        click("Advance")
        text("#status", "Revision changed")
        assert state()["state"]["active"] is None
        click("Preview 1 / Sea Glass")
        click("Advance")
        text("#surface", "Current / show r17")
        text("#surface", "108 BPM")
        text("#surface", "No capo")
        assert export("incoming") == incoming
        context.set_offline(True)
        page.reload()
        text("#surface", "Current / show r17")
        text("#surface", "108 BPM")
        text("#surface", "No capo")
        shot("applied")
        assert not errors, errors
        report["observations"]["revisionOffline"] = {
            "before": 5,
            "after": 17,
            "sequence": 3,
            "rejectedCorruption": True,
            "manifest": incoming["manifest"],
        }
        report["results"]["revisionOffline"] = 1
        context.close()


def check_notes(browser, out, report):
    with tempfile.TemporaryDirectory() as temp, service(temp) as url:
        context = browser.new_context(
            viewport={"width": 1280, "height": 850}, reduced_motion="reduce"
        )
        page = context.new_page()
        page.set_default_timeout(5000)
        errors = []
        page.on("pageerror", lambda error: errors.append(str(error)))

        def click(title):
            page.get_by_role("button", name=title, exact=True).click()

        def shot(name):
            page.screenshot(path=out / ("notes-" + name + ".png"), full_page=True)

        def state():
            r = page.request.get(
                url + "/v1/workspaces/brunch/actors/set", headers={"X-Studio": "1"}
            )
            assert r.ok
            return r.json()

        def apply(title="Review notes"):
            before = state()["revision"]
            click(title)
            expect(page.locator("#review")).to_be_visible()
            click("Apply")
            expect(page.locator("#review")).to_be_hidden()
            expect(page.locator("#revision")).to_contain_text("r" + str(before + 1))
            assert state()["revision"] == before + 1

        def only(selector, wanted, absent):
            target = page.locator(selector)
            for phrase in wanted:
                expect(target).to_contain_text(phrase)
            for phrase in absent:
                expect(target).not_to_contain_text(phrase)

        page.goto(url)
        expect(page.locator("#inspect")).to_contain_text("Sea Glass")
        page.evaluate("navigator.serviceWorker.ready.then(()=>true)")
        page.wait_for_function("navigator.serviceWorker.controller !== null")
        publisher = page.request.get(url + "/v1/key", headers={"X-Studio": "1"})
        assert publisher.ok and len(publisher.json()) == 32
        (out / "notes-publisher.json").write_text(json.dumps(publisher.json()))
        click("Performer notes")
        page.select_option("#notes-layer", "show")
        page.select_option("#notes-capo", "3")
        page.select_option("#notes-instrument", "brunch.steel")
        page.fill("#notes-tuning", "Standard")
        apply()
        page.select_option("#notes-layer", "slot")
        expect(page.locator("#notes-capo")).to_have_value("")
        page.select_option("#notes-capo", "0")
        page.select_option("#notes-instrument", "brunch.nylon")
        page.fill("#notes-tuning", "Drop D")
        click("Review notes")
        only(
            "#diff",
            ["Capo 3 → No capo", "Standard → Drop D", "Nylon-string acoustic"],
            [],
        )
        assert state()["revision"] == 1
        shot("review")
        click("Cancel")
        apply()
        shot("editor")
        page.select_option("#notes-role", "singer")
        page.fill("#notes-entrance", "After two bars")
        page.fill("#notes-phrasing", "Hold the last word")
        apply()
        click("Back to song")
        apply("Duplicate")
        rows = state()["state"]["rows"]
        copy = rows[2]["id"]
        assert rows[1]["notes"] == rows[2]["notes"] and rows[1]["id"] != copy
        apply("Move up")
        assert state()["state"]["rows"][1]["id"] == copy
        click("Performer notes")
        expect(page.locator("#notes-capo")).to_have_value("0")
        page.select_option("#notes-capo", "")
        apply()
        resolved = state()["state"]["rows"]
        assert resolved[1]["notes"]["guitar"] == {
            **rows[1]["notes"]["guitar"],
            "capo": 3,
        }
        assert resolved[2] == rows[1]
        click("Undo last edit")
        only("#diff", ["Capo 3 → No capo"], [])
        click("Cancel")
        apply("Undo last edit")
        assert state()["state"]["rows"][1]["notes"] == rows[1]["notes"]
        page.select_option("#notes-role", "singer")
        page.fill("#notes-entrance", "After four bars")
        apply()
        click("Back to song")
        apply("Publish show")
        click("Rehearsal")
        click("Guitar")
        click("Preview 2 / Sea Glass")
        guitar = ["No capo", "Drop D", "Nylon-string acoustic"]
        vocal = ["After four bars", "Hold the last word"]
        only(".stage-notes", ["Capo 3", "Steel-string acoustic"], guitar + vocal)
        only(".stage-next", guitar, vocal)
        click("Advance")
        only(".stage-notes", guitar, vocal)
        with page.expect_download() as download:
            click("Export show")
        download.value.save_as(out / "notes-show.json")
        signed = json.loads((out / "notes-show.json").read_text())
        body = json.loads(signed["body"])
        assert signed["publicKey"] == publisher.json()
        assert body["schema"] == "bandplan.show/3" and "mix" not in body
        assert body["rows"][2] == rows[1] and body["rows"][1]["id"] == copy
        assert body["rows"][1]["notes"] == {
            "guitar": {
                "capo": 0,
                "instrument": {"id": "brunch.nylon"},
                "tuning": "Drop D",
            },
            "singer": {"entrance": "After four bars", "phrasing": "Hold the last word"},
        }
        report["observations"]["notesEditor"] = {
            "copy": copy,
            "manifest": signed["manifest"],
            "revision": body["revision"],
            "reset": resolved[1]["notes"]["guitar"],
            "original": rows[1]["id"],
        }
        report["results"]["notesEditor"] = 1
        click("Structure")
        page.locator(f'[data-node="{copy}"]').click()
        click("Performer notes")
        page.fill("#notes-tuning", "Draft tuning")
        apply()
        assert (
            state()["state"]["rows"][1]["notes"]["guitar"]["tuning"] == "Draft tuning"
        )
        click("Rehearsal")
        only("#surface", guitar, vocal + ["Draft tuning"])
        context.set_offline(True)
        page.reload()
        only("#surface", guitar, vocal + ["Draft tuning"])
        shot("guitar")
        click("Vocal")
        only("#surface", vocal, guitar + ["After two bars"])
        click("Preview 3 / Sea Glass")
        only(".stage-next", ["After two bars"], guitar + ["After four bars"])
        page.set_viewport_size({"width": 375, "height": 812})
        assert page.evaluate("document.documentElement.scrollWidth <= 375")
        shot("vocal")
        click("Mixer")
        only("#surface", ["Guitar 15%"], guitar + vocal + ["After two bars"])
        # Re-sign inside this disposable offline origin to reach the format
        # validator. Neither the private test key nor the Studio key is exported.
        refused = ["legacy", "mixedLegacy", "null", "extra", "type", "unknown", "empty"]
        for variant in ["valid", *refused]:
            awaitable = """async ([show, variant]) => {
                const body = structuredClone(show);
                const row = body.rows[1];
                const mix = { defaults: { 'brunch.guitar': { mute: true } }, slots: {} };
                if (variant === 'valid') body.mix = mix;
                if (variant === 'legacy') body.schema = 'bandplan.show/1';
                if (variant === 'mixedLegacy') { body.schema = 'bandplan.show/2'; body.mix = mix; }
                if (variant === 'null') row.notes = null;
                if (variant === 'extra') row.notes.singer.email = 'absent';
                if (variant === 'type') row.notes.guitar.capo = false;
                if (variant === 'unknown') row.notes.guitar.instrument = { id: 'unknown' };
                if (variant === 'empty') body.rows.forEach(r => delete r.notes);
                const text = JSON.stringify(body), bytes = new TextEncoder().encode(text);
                const key = await crypto.subtle.generateKey('Ed25519', false, ['sign','verify']);
                const publicKey = [...new Uint8Array(await crypto.subtle.exportKey('raw',key.publicKey))];
                const signature = [...new Uint8Array(await crypto.subtle.sign('Ed25519',key.privateKey,bytes))];
                const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
                const manifest = [...hash].map(b => b.toString(16).padStart(2,'0')).join('');
                localStorage.removeItem('studio/1/controller');
                localStorage.removeItem('studio/1/preview');
                localStorage.setItem('studio/1/publicKey',JSON.stringify(publicKey));
                localStorage.setItem('studio/1/bundle',JSON.stringify({body:text,manifest,signature,publicKey}));
            }"""
            page.evaluate(awaitable, [body, variant])
            page.reload()
            if variant == "valid":
                only("#surface", ["Cedar Street", "Muted"], guitar + vocal)
            else:
                expect(page.locator("#mode")).to_have_text("Unverified")
                expect(page.locator("#status")).to_contain_text("Invalid show format")
                expect(page.locator("#surface")).to_be_empty()
        assert not errors, errors
        report["observations"]["notesOffline"] = {
            "refused": refused,
            "roles": ["Guitar", "Vocal", "Mixer"],
            "manifest": signed["manifest"],
            "widths": [1280, 375],
            "preview": rows[1]["id"],
        }
        report["results"]["notesOffline"] = 1
        context.close()


def check_capacity(browser, out, report):
    """Hold a real recipient acknowledgement and fill only this actor's route."""
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        context = browser.new_context(
            viewport={"width": 1280, "height": 832}, reduced_motion="reduce"
        )
        page = context.new_page()
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.set_default_timeout(5000)
        headers = {"X-Studio": "1"}

        def ledger(db, sql):
            with closing(
                sqlite3.connect(
                    (root / (db + ".sqlite")).as_uri() + "?mode=ro", uri=True
                )
            ) as conn:
                return conn.execute(sql).fetchall()

        def state():
            response = page.request.get(
                url + "/v1/workspaces/home/actors/room", headers=headers
            )
            assert response.ok
            return response.json()

        def send(command, expected=200):
            response = page.request.post(
                url + "/v1/workspaces/home/commands",
                headers={**headers, "Origin": url},
                data={"target": "room", "op": "send", "command": command},
            )
            assert response.status == expected, (response.status, response.text())
            return response.json()

        def click(title):
            page.get_by_role("button", name=title, exact=True).click()

        def command(i):
            return {
                "operation_id": str(uuid.uuid4()),
                "action": "SetTarget",
                "payload": {"degrees": 15 + i % 14},
                "scope_id": "home",
                "exchange_id": "home.exchange",
                "target_actor_id": "room",
                "authority_epoch": 1,
                "graph_revision": 1,
                "schema_version": 1,
                "expected_revision": i,
            }

        with service(tmp) as url:
            port = int(url.rsplit(":", 1)[1])
            with closing(sqlite3.connect(root / "studio.sqlite")) as db:
                db.execute("""CREATE TRIGGER lost_reply BEFORE UPDATE OF state ON feed_outbox
                WHEN NEW.state='confirmed' AND NEW.target='room' AND NEW.scope='home'
                BEGIN SELECT raise(ABORT,'test reply unavailable'); END""")
            commands = [command(i) for i in range(1000)]
            for i, c in enumerate(commands):
                result = send(c)
                assert result["status"] == "committed" and result["revision"] == i + 1
                if not i:
                    first = result
            assert send(commands[0]) == first
            v = state()
            waiting = ledger(
                "studio",
                "SELECT op,state,attempts,body FROM feed_outbox ORDER BY ordinal",
            )
            assert [r[0] for r in waiting] == [c["operation_id"] for c in commands]
            assert [r[1:3] for r in waiting] == [("unknown", 1)] + [("queued", 0)] * 999
            original = ledger("local-changes", "SELECT op,receipt FROM received")
            assert len(original) == 1 and original[0][0] == commands[0]["operation_id"]
            used = sum(len(r[3].encode()) for r in waiting)
            assert v["queue"] == {
                "ordinaryFull": True,
                "reservedBytes": used,
                "unconfirmed": 1000,
                "ordinaryBytes": 15 * 1024 * 1024,
                "ordinaryMessages": 1000,
            }
            assert v["revision"] == 1000 and v["pending"] == 0
            page.goto(url + "/#home/Structure")
            page.fill("#degrees", "28")
            click("Review target")
            with page.expect_response(
                lambda r: (
                    r.url.endswith("/commands")
                    and r.request.post_data_json.get("op") == "send"
                )
            ) as sent:
                click("Apply")
            refused = sent.value
            assert refused.status == 429
            exact = refused.request.post_data_json["command"]
            assert refused.json() == {
                "operation_id": exact["operation_id"],
                "error": "QueueFull",
                "status": "rejected",
            }
            expect(page.locator("#status")).to_contain_text("Queue full. Check Trace")
            expect(page.locator("#retry")).to_be_hidden()
            expect(page.locator("#revision")).to_have_text("r1000 / Edit queue full")
            spoof = command(1000)
            spoof["action"] = "Cue"
            assert send(spoof, 429)["error"] == "QueueFull"
            assert state()["queue"] == v["queue"]
            assert ledger("studio", "SELECT count(*) FROM work") == [(1000,)]
            assert ledger("studio", "SELECT count(*) FROM events") == [(1000,)]
            assert ledger("studio", "SELECT count(*) FROM trace") == [(5000,)]
            assert ledger(
                "studio", "SELECT op FROM audit WHERE code='QueueFull' ORDER BY seq"
            ) == [(exact["operation_id"],), (spoof["operation_id"],)]
            click("Trace")
            expect(page.locator("#queue-usage summary")).to_have_text("Edit queue full")
            expect(page.locator("#track")).to_contain_text("1,000 unconfirmed")
            expect(page.locator("#delivery-hold code")).to_have_text(
                commands[0]["operation_id"]
            )
            assert page.locator("#queue-usage strong").all_text_contents() == [
                "0",
                "1,000",
                "1,000 / 1,000",
                f"{used:,} / 15,728,640",
            ]
            page.screenshot(path=out / "queue-full.png", full_page=True)
            page.set_viewport_size({"width": 375, "height": 812})
            page.locator("#queue-usage").evaluate(
                "el => el.scrollIntoView({block:'start'})"
            )
            assert page.evaluate(
                "document.documentElement.scrollWidth <= innerWidth && document.querySelector('aside').scrollWidth <= document.querySelector('aside').clientWidth"
            )
            assert page.evaluate("""() => {
                const rect = s => document.querySelector(s).getBoundingClientRect();
                return rect('#queue-usage').top >= -1 &&
                  rect('#delivery-hold').bottom < rect('footer').top;
            }""")
            page.screenshot(path=out / "queue-narrow.png")

        with closing(sqlite3.connect(root / "studio.sqlite")) as db:
            db.execute("DROP TRIGGER lost_reply")
        with service(tmp, port) as url:
            # The sender must locate the already committed first effect without resending it.
            saved = send(exact)
            assert saved["status"] == "committed" and saved["revision"] == 1001
            assert send(exact) == saved and send(commands[0]) == first
            until = time.monotonic() + 30
            while ledger(
                "studio", "SELECT count(*) FROM feed_outbox WHERE state!='confirmed'"
            ) != [(0,)]:
                assert time.monotonic() < until, "Outstanding local deliveries"
                time.sleep(0.025)
            end = state()
            assert end["queue"]["reservedBytes"] == end["queue"]["unconfirmed"] == 0
            assert end["state"]["target"] == 28 and not end["queue"]["ordinaryFull"]
            received = ledger(
                "local-changes",
                "SELECT op,ordinal,body,digest,receipt,stamp FROM received ORDER BY ordinal",
            )
            assert received == ledger(
                "studio",
                "SELECT op,ordinal,body,digest,receipt,stamp FROM feed_outbox WHERE state='confirmed' AND attempts=1 ORDER BY ordinal",
            )
            assert [r[0] for r in received] == [
                c["operation_id"] for c in commands + [exact]
            ]
            assert (
                received[0][4] == original[0][1]
                and len({row[4] for row in received}) == 1001
            )
            assert ledger("local-changes", "SELECT total FROM counters") == [(1001,)]
            for i, (op, ordinal, raw, digest, ack, stamp) in enumerate(received, 1):
                doc = json.loads(raw)
                assert (op, i, i, i) == (
                    doc["operation"],
                    doc["ordinal"],
                    doc["revision"],
                    ordinal,
                )
                assert hashlib.sha256(raw.encode()).hexdigest() == digest
                assert (
                    hashlib.sha256(
                        json.dumps(
                            [doc["recipient"], digest, ack], separators=(",", ":")
                        ).encode()
                    ).hexdigest()
                    == stamp
                )
            page.set_viewport_size({"width": 1280, "height": 832})
            page.reload()
            expect(page.locator("#local-delivery summary")).to_contain_text("Received")
            expect(page.locator("#queue-usage, #delivery-hold")).to_have_count(0)
            page.screenshot(path=out / "queue-resumed.png", full_page=True)
            assert not errors, errors
        context.close()
        trace = {
            "full": v["queue"],
            "original": original[0],
            "rejected": exact,
            "resumed": saved,
            "received": received,
            "empty": end["queue"],
        }
        (out / "queue.json").write_text(json.dumps(trace, separators=(",", ":")))
        facts = {
            "bytes": used,
            "held": 1000,
            "refused": 429,
            "admitted": saved["revision"],
            "confirmed": len(received),
            "attempts": len(received),
            "remaining": end["queue"]["unconfirmed"],
        }
        report["observations"]["quotaDisplay"] = facts
        report["results"]["quotaDisplay"] = 1
        print("quotaDisplay", facts, flush=True)


def main():
    stamp = dt.datetime.now(dt.UTC)
    out = ROOT / "assess/evidence" / ("ui-" + stamp.strftime("%Y%m%dT%H%M%S%fZ"))
    out.mkdir()
    run_env = {**os.environ, "CARGO_PROFILE_RELEASE_STRIP": "none"}
    subprocess.run(
        ["cargo", "build", "--release", "--locked", "--offline"],
        cwd=HERE,
        env=run_env,
        check=True,
    )
    report = {
        "started": stamp.isoformat(),
        "class": "Mac Chromium, local Bitparty, synthetic fixtures",
        "fingerprint": source(),
        "ui": ui_source(),
        "revision": subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True
        ).strip(),
        "results": {},
        "observations": {},
        "completed": False,
    }
    print(out, flush=True)
    try:
        with tempfile.TemporaryDirectory() as storage, sync_playwright() as pw:
            browser = pw.chromium.launch(headless=True, args=flags)
            report["browser"] = browser.version
            run(browser, storage, out, report)
            handler_test.check(browser, service, out, report)
            state_test.check(browser, service, out, report)
            check_proposals(browser, out, report)
            check_delivery(browser, out, report)
            check_capacity(browser, out, report)
            check_notes(browser, out, report)
            check_revision(browser, out, report)
            check_gig(browser, out, report)
            check_directory(browser, out, report)
            check_gig_notes(browser, out, report)
            check_sealed(browser, out, report)
            private_player.check(browser, service, out, report)
            check_assignments(browser, out, report)
            check_metadata(browser, out, report)
            check_sections(browser, out, report)
            check_chords(browser, out, report)
            check_annotations(browser, out, report)
            check_set_annotations(browser, out, report)
            browser.close()
            report["completed"] = True
    finally:
        files = list(out.glob("*"))
        report["cases"] = [
            {
                "id": name,
                "actual": report["results"].get(name),
                "threshold": 1,
                "result": "pass" if report["results"].get(name) == 1 else "not_run",
            }
            for name in (
                "duplicate",
                "pinned",
                "anchors",
                "shared",
                "logic_editor",
                "logic_recovery",
                "logic_values",
                "logic_resume",
                "proposal",
                "proposalCause",
                "proposalDiff",
                "proposalRevoke",
                "proposalApply",
                "breakDisplay",
                "feedDisplay",
                "retryDisplay",
                "quotaDisplay",
                "notesEditor",
                "notesOffline",
                "annotation_editor",
                "annotation_recovery",
                "gignote_editor",
                "gignote_private",
                "sealed_editor",
                "sealed_reader",
                "sealed_revision",
                "mail_pair",
                "mail_receive",
                "mail_offline",
                "mail_display",
                "setnote_editor",
                "setnote_recovery",
                "chord_editor",
                "chord_offline",
                "section_editor",
                "section_offline",
                "metadata_editor",
                "metadata_stage",
                "assignment_editor",
                "assignment_private",
                "directory_editor",
                "directory_retention",
                "directory_stage",
                "gig_clock",
                "gig_stage",
                "gig_editor",
                "revisionReview",
                "revisionOffline",
                "recoverTests",
                "faultDisplay",
                "expiryDisplay",
                "scenePending",
                "sceneEditor",
                "lostReply",
                "missingReply",
                "heldReply",
                "compareView",
                "compareGuard",
                "undoReview",
                "undoRace",
            )
        ]
        report.update(
            artifacts=[str(p.relative_to(ROOT)) for p in files],
            digest=fingerprint(files),
            ended=dt.datetime.now(dt.UTC).isoformat(),
        )
        (out / "report.json").write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
