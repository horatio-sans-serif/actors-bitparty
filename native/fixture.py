"""Build a local signed Brunch fixture and capture real controller receipts."""

import json
import subprocess
import tempfile
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def capture(dest):
    dest.mkdir(parents=True, exist_ok=True)
    receipts = []
    with (
        tempfile.TemporaryDirectory() as storage,
        subprocess.Popen(
            [ROOT / "studio/target/release/goatwand-studio", storage],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
        ) as host,
    ):

        def call(op, **kwargs):
            print(
                json.dumps(dict(scope="brunch", op=op, **kwargs)),
                file=host.stdin,
                flush=True,
            )
            return json.loads(host.stdout.readline())

        rev = call("state")["revision"]

        def send(action, **payload):
            nonlocal rev
            uid = str(uuid.uuid4())
            command = {
                "operation_id": uid,
                "scope_id": "brunch",
                "target_actor_id": "set",
                "exchange_id": "brunch.exchange",
                "graph_revision": 1,
                "expected_revision": rev,
                "authority_epoch": 1,
                "schema_version": 1,
                "action": action,
                "payload": payload,
            }
            result = call("send", command=command)
            redrive = call("send", command=command)
            if (
                result["status"] != "committed"
                or result["revision"] != rev + 1
                or result != redrive
            ):
                raise ValueError(result)
            receipts.append(
                {"command": command, "receipt": result, "duplicate": redrive}
            )
            rev += 1
            return uid

        copy = send("Duplicate", slot="slot-glass")
        send("Move", slot=copy, before="slot-glass")
        send("SetReverb", slot=copy, wet=50)
        send("SetTempo", slot=copy, bpm=92)
        send("Publish", profile="brunch.synthetic/1")
        trusted = call("key")
        bundle = call("bundle")
        body = json.loads(bundle["body"])
        slots = ["slot-cedar", copy, "slot-glass"]
        if [(s["id"], s["bpm"], s["guitar"], s["vocal"]) for s in body["rows"]] != [
            (slots[0], 104, 15, 8),
            (slots[1], 92, 50, 8),
            (slots[2], 96, 15, 8),
        ]:
            raise ValueError("Wrong published chart or settings")
        cues = []
        if call("activation") is not None:
            raise ValueError("Unexpected activation before first cue")
        for i in range(100):
            slot = slots[i % 3]
            send(
                "Cue",
                slot=slot,
                manifest=bundle["manifest"],
                preview=body["revision"],
                sequence=i,
            )
            state = call("state")
            active = state["state"]["active"]
            if state["revision"] != rev or active != {
                "slot": body["rows"][i % 3],
                "manifest": bundle["manifest"],
                "revision": body["revision"],
                "sequence": i + 1,
            }:
                raise ValueError("Wrong cue")
            signed = call("activation", slot="forged", epoch=20, sequence=-1)
            if json.loads(signed["body"]) != {
                "schema": "bandplan.activation/1",
                "manifest": active["manifest"],
                "revision": active["revision"],
                "epoch": body["epoch"],
                "sequence": active["sequence"],
                "slot": active["slot"]["id"],
            }:
                raise ValueError("Signed cue differs from durable controller state")
            cues.append(signed)
        host.stdin.close()
        if host.wait(timeout=10):
            raise RuntimeError("Controller failed")
    for k, v in {
        "show": bundle,
        "trusted": trusted,
        "cues": cues,
        "receipts": receipts,
    }.items():
        (dest / f"{k}.json").write_text(json.dumps(v, separators=(",", ":")) + "\n")


if __name__ == "__main__":
    capture(ROOT / "target/native/Fixtures")
