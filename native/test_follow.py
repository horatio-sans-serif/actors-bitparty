"""Native rehearsal over an isolated Mac loopback connection. No hardware timing claims."""

import http.client
import json
import math
import select
import subprocess
import sys
import tempfile
import time
import uuid
from contextlib import ExitStack
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "studio"))
from test_ui import expect, flags, service, sync_playwright

ROLES = ("guitar", "vocal", "mixer")
BASE = "/v1/workspaces/brunch"
READ = "/v1/gigs/brunch"
FOLLOW = "Following Studio"


def write(path, value):
    path.write_text(json.dumps(value, sort_keys=True) + "\n")


class Director:
    def __init__(self, url, directory):
        self.port = int(url.rsplit(":", 1)[1])
        self.url = url
        self.directory = directory
        self.revision = 0
        self.sequence = 0

    def request(self, path, body=None, status=200):
        conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=4)
        try:
            headers = {
                "X-Studio": "1",
                "Origin": self.url,
                "Content-Type": "application/json",
            }
            conn.request(
                "POST" if body else "GET",
                path,
                json.dumps(body) if body else None,
                headers,
            )
            response = conn.getresponse()
            value = json.loads(response.read())
            assert response.status == status, (path, response.status, value)
            return value
        finally:
            conn.close()

    def snapshot(self, name):
        nonce = str(uuid.uuid4())
        doc = self.request(READ + "/stage?challenge=" + nonce)["snapshot"]
        frame = json.loads(doc["body"])
        assert frame["sequence"] == self.sequence and frame["challenge"] == nonce
        write(self.directory / (name + ".json"), doc)
        write(
            self.directory
            / (("challenge" if name == "snapshot" else name + "-challenge") + ".json"),
            nonce,
        )
        return frame

    def send(self, action, **payload):
        uid = str(uuid.uuid4())
        cmd = {
            "operation_id": uid,
            "scope_id": "brunch",
            "target_actor_id": "set",
            "exchange_id": "brunch.exchange",
            "graph_revision": 1,
            "expected_revision": self.revision,
            "authority_epoch": 1,
            "schema_version": 1,
            "action": action,
            "payload": payload,
        }
        receipt = self.request(BASE + "/commands", {"op": "send", "command": cmd})
        self.revision += 1
        assert (
            receipt["status"] == "committed" and receipt["revision"] == self.revision
        ), receipt
        return uid

    def publish(self, scenes):
        key = self.request("/v1/key")
        assert len(key) == 32
        write(self.directory / "publisher.json", key)
        assert (
            self.request(READ + "/stage?challenge=" + str(uuid.uuid4()), status=404)
            is None
        )
        copy = self.send("Duplicate", slot="slot-glass")
        self.send("Move", slot=copy, before="slot-glass")
        self.send("SetReverb", slot=copy, wet=50)
        if scenes:
            for slot, field, value in (
                (None, "gainTenthsDb", -180),
                (None, "mute", True),
                ("slot-cedar", "mute", False),
                (copy, "gainTenthsDb", 0),
                (copy, "mute", False),
            ):
                self.send(
                    "SaveScene",
                    layer="slot" if slot else "show",
                    slot=slot,
                    line="brunch.guitar",
                    field=field,
                    value=value,
                )
        else:
            self.send("SetTempo", slot=copy, bpm=92)
        self.send("Publish", profile="brunch.synthetic/1")
        bundle = self.request(READ + "/bundle")
        write(self.directory / "show.json", bundle)
        self.manifest = bundle["manifest"]
        show = json.loads(bundle["body"])
        self.rows = show["rows"]
        self.pinned = 9 if scenes else 5
        assert show["revision"] == self.pinned
        assert show["schema"] == ("bandplan.show/2" if scenes else "bandplan.show/1")
        assert [(r["id"], r["bpm"], r["guitar"], r["vocal"]) for r in self.rows] == [
            ("slot-cedar", 104, 15, 8),
            (copy, 96 if scenes else 92, 50, 8),
            ("slot-glass", 96, 15, 8),
        ]
        assert self.snapshot("snapshot")["slot"] is None
        for suffix in [
            "",
            "?challenge=bad",
            "?challenge=" + str(uuid.UUID(int=0)),
            "?challenge=" + str(uuid.uuid4()) + "&after=bad",
        ]:
            assert (
                self.request(READ + "/stage" + suffix, status=400)["error"]
                == "BadSchema"
            )

    def cue(self):
        self.send(
            "Cue",
            slot=self.rows[self.sequence % 3]["id"],
            manifest=self.manifest,
            preview=self.pinned,
            sequence=self.sequence,
        )
        self.sequence += 1

    def verify_cursor(self):
        record = self.request(BASE + "/actors/set")
        assert record["revision"] == self.revision
        assert record["state"]["show_seq"] == self.sequence
        assert record["state"]["active"]["slot"] == self.rows[(self.sequence - 1) % 3]


def launch(stack, binary, controller):
    peers = {}
    for role in ROLES:
        proc = stack.enter_context(
            subprocess.Popen(
                [binary, str(controller.port), role, controller.directory],
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                text=True,
            )
        )
        stack.callback(proc.kill)
        peers[role] = proc
    return peers


def command(peers, action):
    for proc in peers.values():
        print(action, file=proc.stdin, flush=True)


def receive(peers, action):
    results = {}
    for role, proc in peers.items():
        assert select.select([proc.stdout], [], [], 8)[0], (role, action, "timeout")
        line = proc.stdout.readline()
        received = time.monotonic_ns()
        assert line, (role, action, proc.poll())
        report = json.loads(line)
        assert report["pid"] == proc.pid
        report["read_ns"] = received
        assert (report["role"], report["action"]) == (role, action), report
        results[role] = report
    return results


def run(binary, out, store, trace, scenes=False):
    out.mkdir()
    with ExitStack() as stack:
        with service(store) as url:
            director = Director(url, out)
            director.publish(scenes)
            peers = launch(stack, binary, director)
            references = {}
            trimmed = False
            peaks = []
            checks = 0

            def validate(results, state, applied, latest, row=None):
                nonlocal checks
                if row is None and applied:
                    row = director.rows[(applied - 1) % 3]
                for role, report in results.items():
                    assert report["manifest"] == director.manifest
                    assert report["renders"] == [15, 8, 50]
                    if report["action"] == "ready":
                        refs = report["reference"]
                        assert set(refs) == {"8", "15", "50"}
                        assert len(set(refs.values())) == 3
                        references[role] = refs
                    assert report["effectCue"] == (
                        0 if state == "Local only" else applied
                    )
                    expected_audio = (
                        []
                        if row is None
                        else [
                            references[role][str(row[line])]
                            for line in ("guitar", "vocal")
                        ]
                    )
                    assert report["responses"] == expected_audio, (
                        role,
                        report,
                        expected_audio,
                    )
                    expected = (
                        state,
                        applied,
                        latest,
                        row["id"] if row else "",
                        row["bpm"] if row else 0,
                        row["vocal" if role == "vocal" else "guitar"] if row else 0,
                    )
                    assert (
                        tuple(
                            report[k]
                            for k in (
                                "state",
                                "applied",
                                "latest",
                                "slot",
                                "bpm",
                                "wet",
                            )
                        )
                        == expected
                    ), (report, expected)
                    if not scenes or row is None:
                        continue
                    # Expectations are fixed by the authored fixture, independent
                    # of the mix and field sources returned by the follower.
                    i = director.rows.index(row)
                    local = trimmed and role == "mixer"
                    levels = [[-18, 0, -18][i], -24 if local else -12]
                    muted = [i == 2, False]
                    assert report["gain"] == levels and report["mute"] == muted, report
                    assert report["pending"] is local and report["masterMuted"] is True
                    if role == "mixer":
                        assert report["program"] == 0
                        for ix, target in enumerate(levels):
                            pre, post = report["input"][ix], report["post"][ix]
                            assert pre > 0
                            if muted[ix]:
                                assert post == 0
                            else:
                                assert (
                                    post > 0
                                    and abs(20 * math.log10(post / pre) - target)
                                    < 0.001
                                )
                        if report["action"] == "cue":
                            peaks.append(report["post"])
                    if report["action"] == "cue":
                        checks += 1

            def check(action, state, applied, latest, group=peers, row=None):
                if action != "ready":
                    command(group, action)
                reports = receive(group, action)
                trace.append({"step": action, "reports": reports})
                validate(reports, state, applied, latest, row)

            check("ready", FOLLOW, 0, 0)

            def check_clock(at):
                start = time.monotonic_ns()
                command(peers, "clock")
                reports = receive(peers, "clock")
                trace.append({"step": "clock", "start_ns": start, "reports": reports})
                validate(reports, FOLLOW, at, at)

            samples = []
            with sync_playwright() as pw:
                browser = pw.chromium.launch(headless=True, args=flags)
                page = browser.new_page()
                page.set_default_timeout(5000)
                page.goto(url)

                def click(name):
                    page.get_by_role("button", name=name, exact=True).click()

                click("Rehearsal")
                click("Preview 1 / Cedar Street")
                check_clock(0)
                command(peers, "stream")
                for seq in range(1, 101):
                    start = time.monotonic_ns()
                    if seq == 1:
                        with page.expect_request(
                            lambda r: (
                                r.method == "POST"
                                and r.url.endswith(BASE + "/commands")
                            )
                        ) as sent:
                            click("Advance")
                    else:
                        director.cue()
                    reports = receive(peers, "cue")
                    collected = time.monotonic_ns()
                    elapsed = (collected - start + 999) // 1000
                    samples.append(elapsed)
                    trace.append(
                        {
                            "step": "cue",
                            "sequence": seq,
                            "start_ns": start,
                            "collected_ns": collected,
                            "all_us": elapsed,
                            "reports": reports,
                        }
                    )
                    validate(reports, FOLLOW, seq, seq)
                    if seq == 1:
                        expect(page.locator("#surface")).to_contain_text(
                            f"Current / show r{director.pinned}"
                        )
                        director.sequence = 1
                        director.revision += 1
                        director.verify_cursor()
                        body = sent.value.post_data_json
                        assert body["command"]["action"] == "Cue"
                        duplicate = director.request(BASE + "/commands", body)
                        assert (
                            duplicate["status"] == "committed"
                            and duplicate["revision"] == director.pinned + 1
                        )
                        director.verify_cursor()
                        write(
                            out / "first.json",
                            {"request": body, "duplicate": duplicate},
                        )
                        page.screenshot(path=out / "advance.png", full_page=True)
                        page.close()
                    elif seq == 2:
                        assert (
                            director.snapshot("current")["slot"]
                            == director.rows[1]["id"]
                        )
                check_clock(100)
                browser.close()
            director.verify_cursor()
            check("guard", FOLLOW, 100, 100)
            if scenes:
                trimmed = True
                check("trim", FOLLOW, 100, 100, {"mixer": peers["mixer"]})
        check("disconnect", "Studio offline", 100, 100)
        with service(store, port=director.port) as restored:
            assert restored == url
            director.verify_cursor()
            for _ in range(3):
                director.cue()
            check("refresh", "Review to rejoin", 100, 103)
            director.cue()
            check("stale", "Review to rejoin", 100, 103)
            check("refresh", "Review to rejoin", 100, 104)
            if scenes:
                assert trace[-1]["reports"]["mixer"]["rejoinChanges"] == [
                    "Guitar 0.0 dB unmuted",
                    "Vocal -12.0 dB unmuted",
                ]
                trimmed = False
                director.snapshot("slot-two")
            check("rejoin", FOLLOW, 104, 104)
            manual_role = "mixer" if scenes else "guitar"
            local = {manual_role: peers[manual_role]}
            rest = {role: peer for role, peer in peers.items() if role != manual_role}
            check("local", "Local only", 104, 104, local, director.rows[0])
            director.cue()
            check("refresh", "Local only", 104, 105, local, director.rows[0])
            if scenes:
                assert trace[-1]["reports"]["mixer"]["rejoinChanges"] == [
                    "Guitar -18.0 dB muted"
                ]
            check("refresh", FOLLOW, 105, 105, rest)
            check("rejoin", FOLLOW, 105, 105, local)
            assert director.snapshot("latest")["slot"] == "slot-glass"
            # A gap alone must also hold even without a transport error.
            director.cue()
            director.cue()
            check("refresh", "Review to rejoin", 105, 107)
            check("rejoin", FOLLOW, 107, 107)
            director.send("SetTempo", slot="slot-glass", bpm=108)
            director.send(
                "Publish", profile="brunch.synthetic/1", basedOn=director.manifest
            )
            held = director.snapshot("held-publication")
            assert held["manifest"] == director.manifest and held["sequence"] == 107
            incoming = director.request(READ + "/candidate")
            director.send(
                "Rebase",
                loaded=director.manifest,
                incoming=incoming["manifest"],
                sequence=107,
            )
            replacement = director.snapshot("replacement")
            write(out / "replacement-show.json", director.request(READ + "/bundle"))
            assert (
                replacement["manifest"] != director.manifest
                and replacement["slot"] is None
            )
            check("newShow", "New show available", 107, 107)
            for proc in peers.values():
                proc.stdin.close()
                assert proc.wait(timeout=5) == 0 and proc.stdout.read() == ""
        metrics = {
            "verifiedResponses": sum(
                len(peer["responses"])
                for event in trace
                if event["step"] == "cue"
                for peer in event["reports"].values()
            ),
            "preparedPresets": len(references) * 3,
            "roles": list(peers),
            "transitions": len(samples),
            "deliveries": len(samples) * len(peers),
            "browser_us": samples[0],
            "all_p95_us": sorted(samples)[94],
            "all_max_us": max(samples),
            "domain": "synthetic Mac loopback, one outstanding command, from dispatch to last process report",
        }
        if scenes:
            assert checks == 300 and len(peaks) == 100
            assert sum(post[0] == 0 for post in peaks) == 33
            metrics.update(
                sceneChecks=checks, rendered=len(peaks), muted=33, holdChecked=True
            )
        print(json.dumps(metrics), flush=True)
        assert metrics["all_p95_us"] <= 150000
        write(out / "data.json", metrics)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Requires Python assertions")
    destination = Path(sys.argv[2])
    for scenes, folder in [(False, destination), (True, destination / "scenes")]:
        events = []
        try:
            with tempfile.TemporaryDirectory() as storage:
                run(Path(sys.argv[1]), folder, storage, events, scenes)
        finally:
            if folder.exists():
                (folder / "trace.ndjson").write_text(
                    "".join(json.dumps(e) + "\n" for e in events)
                )
