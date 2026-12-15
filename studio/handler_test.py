"""Exercise the typed handler through Studio in separate Bitparty roots."""

import hashlib
import json
import tempfile
import uuid

from playwright.sync_api import expect


def digest(value):
    return hashlib.sha256(
        json.dumps(value, separators=(",", ":"), sort_keys=True).encode()
    ).hexdigest()


def check(browser, service, out, report):
    context = browser.new_context(
        viewport={"width": 1360, "height": 880}, reduced_motion="reduce"
    )
    page = context.new_page()
    page.set_default_timeout(4200)
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    sent = []

    def record(req):
        if req.method == "POST" and req.url.endswith("/commands"):
            sent.append(req.post_data_json)

    page.on("request", record)

    def click(name):
        page.get_by_role("button", name=name, exact=True).click()

    def text(selector, expected):
        expect(page.locator(selector)).to_contain_text(expected)

    def shot(name):
        page.screenshot(path=out / ("logic-" + name + ".png"), full_page=True)

    def read(path):
        response = page.request.get(base + path, headers={"X-Studio": "1"})
        assert response.ok, response.status
        return response.json()

    def state(root):
        return read("/v1/workspaces/" + root + "/actors/logic")

    def post(root, body, status=200):
        response = page.request.post(
            base + "/v1/workspaces/" + root + "/commands",
            headers={"X-Studio": "1", "Origin": base},
            data=body,
        )
        assert response.status == status, (response.status, response.text()[:250])
        return response.json()

    def apply(name):
        before = page.locator("#revision").text_content()
        click(name)
        expect(page.locator("#review")).to_be_visible()
        click("Apply")
        expect(page.locator("#review")).to_be_hidden()
        expect(page.locator("#revision")).not_to_have_text(before)
        assert "error" not in (page.locator("#status").get_attribute("class") or "")

    def wire(src, output, dest, pin):
        page.select_option("#from", ids[src])
        page.select_option("#out-port", output)
        page.select_option("#to", ids[dest])
        page.select_option("#in-port", pin)

    def no_change(root, old):
        now = state(root)
        for k in ("state", "revision", "pending", "trace", "cursor"):
            assert old[k] == now[k], k

    def test(root, x, expected, arm):
        old = state(root)
        page.fill("#run-value", str(x))
        click("Test draft")
        text("#result", "Draft result " + str(expected))
        steps = page.locator("#path button").evaluate_all(
            "(els)=>els.map(b=>b.dataset.step)"
        )
        assert steps == [
            ids[k]
            for k in ["Input", "Compare", "Branch", arm, "Join", "Validate", "Return"]
        ]
        expect(page.locator(".reached[data-node]")).to_have_count(7)
        no_change(root, old)
        return steps

    wires = [
        ("Input", "Value", "Compare", "Value"),
        ("Compare", "Condition", "Branch", "Condition"),
        ("Compare", "Value", "Branch", "Value"),
        ("Branch", "No", "Increment", "Value"),
        ("Branch", "Yes", "Double", "Value"),
        ("Increment", "Value", "Join", "No"),
        ("Double", "Value", "Join", "Yes"),
        ("Join", "Value", "Validate", "Value"),
        ("Validate", "Value", "Return", "Value"),
    ]
    kinds = [
        "Input",
        "Compare",
        "Branch",
        "Double",
        "Increment",
        "Join",
        "Validate",
        "Return",
    ]
    evidence = {}
    with tempfile.TemporaryDirectory() as folder:
        try:
            with service(folder) as base:
                port = int(base.split(":")[-1])
                page.goto(base + "/#home/Handler")
                for root in ["home", "brunch"]:
                    if root == "brunch":
                        page.select_option("#scope", root)
                        text("#crumb", "Brunch")
                        click("Handler")
                    text("#inspect", "Draft handler")
                    expect(page.locator("[data-node]")).to_have_count(0)
                    # Exercise the keyboard path through the real Add palette.
                    page.locator("#surface").focus()
                    page.keyboard.press("Space")
                    page.fill("#search", "Inp")
                    page.keyboard.press("Enter")
                    text("#change", "Add Actor")
                    click("Apply")
                    expect(page.locator("[data-node]")).to_have_count(1)
                    for k in kinds[1:]:
                        click("Add actor")
                        apply(k)
                    ids = {
                        k: i for i, k in state(root)["state"]["draft"]["nodes"].items()
                    }
                    assert sorted(ids) == sorted(kinds)
                    old = state(root)
                    wire("Compare", "Condition", "Double", "Value")
                    click("Connect")
                    text("#status", "cannot connect")
                    wire("Double", "Value", "Double", "Value")
                    click("Connect")
                    text("#status", "cycle")
                    wire(*wires[0])
                    click("Connect")
                    text("#diff", "Compare")
                    click("Cancel")
                    no_change(root, old)
                    for w in wires:
                        wire(*w)
                        apply("Connect")
                    if root == "home":
                        page.locator('[data-node="' + ids["Compare"] + '"]').click()
                        page.fill("#threshold", "12")
                        apply("Set threshold")
                    before = state(root)
                    cut = 12 if root == "home" else 10
                    no = test(root, cut - 1, cut, "Increment")
                    if root == "brunch":
                        shot("no")
                    else:
                        shot("home")
                    yes = test(root, cut, cut * 2, "Double")
                    page.fill("#run-value", "51")
                    click("Test draft")
                    text("#result", "OutOfRange")
                    assert (
                        page.locator("#source-node").get_attribute("data-source")
                        == ids["Validate"]
                    )
                    if root == "brunch":
                        shot("fault")
                    no_change(root, before)
                    apply("Publish handler")
                    expect(page.locator("#handler-toggle")).to_be_visible()
                    page.fill("#run-value", "10")
                    click("Run published")
                    text("#diff", "Expected result")
                    click("Cancel")
                    assert state(root)["state"]["result"] is None
                    apply("Run published")
                    value = 11 if root == "home" else 20
                    text("#result", "Saved result " + str(value))
                    saved = state(root)
                    s = saved["state"]
                    assert s["result"] == value
                    assert [step["id"] for step in s["program"]] == [
                        ids[k] for k in kinds
                    ]
                    assert s["execution"]["graph"] == digest(s["program"])
                    assert [v["id"] for v in s["execution"]["path"]] == (
                        no if root == "home" else yes
                    )
                    evidence[root] = {
                        "ids": ids,
                        "threshold": cut,
                        "published": s["published"],
                        "program": s["program"],
                        "yes": yes,
                        "no": no,
                        "saved": s["execution"],
                        "result": value,
                    }
                    if root == "home":
                        home = saved
                    else:
                        click("View r1")
                        text("#inspect", "Published r1")
                        expect(
                            page.get_by_role("button", name="Connect", exact=True)
                        ).to_have_count(0)
                        shot("yes")
                        page.set_viewport_size({"width": 375, "height": 850})
                        expect(page.locator(".rail")).to_be_visible()
                        assert page.evaluate(
                            "document.documentElement.scrollWidth<=375"
                        )
                        assert page.locator("[data-node]").evaluate_all(
                            """nodes => {
                              const area = document.querySelector('#surface').getBoundingClientRect();
                              const footer = document.querySelector('footer').getBoundingClientRect();
                              return nodes.every(node => {
                                const box = node.getBoundingClientRect();
                                return box.left >= area.left && box.right <= area.right &&
                                  box.top >= area.top && box.bottom <= area.bottom &&
                                  box.bottom < footer.top;
                              });
                            }"""
                        )
                        shot("phone")
                        page.set_viewport_size({"width": 1360, "height": 880})
                        click("Edit draft")
                        page.locator('[data-node="' + ids["Compare"] + '"]').click()
                        page.fill("#threshold", "12")
                        apply("Set threshold")
                        test(root, 10, 11, "Increment")
                        text("#result", "Saved result 20")
                        text("#inspect", "Draft differs")
                        click("Run published")
                        text("#diff", "Double")
                        text("#diff", "20")
                        click("Cancel")
                        shot("draft")
                        apply("Undo")
                        assert state(root)["state"]["draft"] == s["published"]
                        wire(*wires[1])
                        apply("Disconnect")
                        click("Publish handler")
                        text("#status", "open port")
                        assert state(root)["state"]["published"] == s["published"]
                        apply("Undo")
                        assert state(root)["state"]["draft"] == s["published"]
                no_change("home", home)
                assert not errors, errors
                report["results"]["logic_editor"] = 1
                click("Trace")
                text("#crumb", "Handler trace")
                page.fill("#break-value", "9")
                click("Set breakpoint")
                text("#track", "RunHandler=9")
                click("Handler")
                page.fill("#run-value", "9")
                before = state("brunch")
                click("Run published")
                text("#diff", "Increment")
                click("Apply")
                text("#mode", "Paused")
                paused = state("brunch")
                assert paused["pending"] == 1 and paused["state"] == before["state"]
                request = next(r for r in reversed(sent) if r["op"] == "send")
                command = request["command"]
                assert (
                    command["action"] == "RunHandler"
                    and command["payload"]["input"] == 9
                )
                op = command["operation_id"]
                pending = read("/v1/receipts/" + op + "?scope=brunch")
                assert pending["phase"] == "target.inbox", pending
                click("Trace")
                text("#inspect", "target.inbox")
                shot("paused")
            with service(folder, port) as base:
                page.reload()
                text("#mode", "Paused")
                text("#inspect", "target.inbox")
                assert post("brunch", request) == pending
                assert state("brunch")["state"] == before["state"]
                click("Step")
                text("#status", "Domain paused. 0 pending.")
                stepped = state("brunch")
                assert stepped["pending"] == 0 and stepped["queue"]["unconfirmed"] == 1
                assert stepped["state"]["result"] == 10
                text("#track", "1 unconfirmed")
                click("Resume")
                text("#mode", "Local sandbox")
                receipt = read("/v1/receipts/" + op + "?scope=brunch")
                assert receipt["status"] == "committed"
                assert post("brunch", request) == receipt
                conflict = {
                    "op": "send",
                    "target": "logic",
                    "command": {**command, "payload": {"input": 10}},
                }
                assert post("brunch", conflict, 409)["error"] == "OperationConflict"
                observed = state("brunch")
                assert observed["queue"]["unconfirmed"] == 0
                steps = [v for v in observed["trace"] if v["operation_id"] == op]
                assert [v["step"] for v in steps] == [
                    "outbox",
                    "edge.inbox",
                    "edge.outbox",
                    "target.inbox",
                    "committed",
                ]
                final = observed["state"]
                assert (
                    final["program"] == s["program"]
                    and final["published"] == s["published"]
                )
                assert (
                    observed["revision"]
                    == before["revision"] + 1
                    == receipt["revision"]
                )
                assert digest(final) == receipt["digest"]
                assert final["result"] == 10
                assert [v["id"] for v in final["execution"]["path"]] == no
                assert final["execution"]["graph"] == digest(final["program"])
                click("Replay")
                text("#replay", "Saved result")
                text("#replay", "10")
                text("#replay", "External effects")
                page.locator("#replay").scroll_into_view_if_needed()
                shot("replay")
                replay = read(
                    "/v1/workspaces/brunch/actors/logic/replay?cursor="
                    + str(steps[-1]["cursor"])
                )
                assert replay["state"] == final and replay["effects"] == 0
                assert replay["digest"] == receipt["digest"]
                fresh = {
                    **command,
                    "operation_id": str(uuid.uuid4()),
                    "expected_revision": observed["revision"],
                    "action": "TestHandler",
                    "payload": {"input": 9},
                }
                assert (
                    post(
                        "brunch",
                        {"target": "logic", "op": "send", "command": fresh},
                        403,
                    )["error"]
                    == "PermissionDenied"
                )
                recorded = post(
                    "brunch",
                    {
                        "target": "logic",
                        "op": "assert",
                        "command": fresh,
                        "expected": 10,
                    },
                )
                assert (
                    recorded["result"] == "pass"
                    and recorded["execution"] == final["execution"]
                )
                no_change("brunch", observed)
                no_change("home", home)
                click("Handler")
                text("#result", "Saved result 10")
                click("List")
                expect(page.locator(".rail.list .reached")).to_have_count(7)
                assert not errors, errors
                evidence.update(
                    before=before["state"],
                    after_step={
                        "pending": stepped["pending"],
                        "unconfirmed": stepped["queue"]["unconfirmed"],
                        "digest": digest(stepped["state"]),
                        "revision": stepped["revision"],
                    },
                    after_resume={
                        "pending": observed["pending"],
                        "unconfirmed": observed["queue"]["unconfirmed"],
                    },
                    command=command,
                    pending=pending,
                    receipt=receipt,
                    steps=steps,
                    replay=replay,
                    recorded=recorded,
                    retry=post("brunch", request),
                )
                (out / "logic.json").write_text(json.dumps(evidence, indent=2) + "\n")
                report["results"]["logic_recovery"] = 1
                report["observations"]["logic_editor"] = {
                    "roots": 2,
                    "nodes": 8,
                    "wires": 9,
                    "widths": [375, 1360],
                    "input": 10,
                    "home": 11,
                    "brunch": 20,
                }
                report["observations"]["logic_recovery"] = {
                    "input": 9,
                    "result": 10,
                    "commits": 1,
                    "effects": 0,
                }
                print("logic", report["observations"]["logic_recovery"], flush=True)
        except Exception:
            shot("failure")
            print(
                "handler status:",
                page.locator("#status").text_content(),
                errors,
                flush=True,
            )
            raise
        finally:
            context.close()
