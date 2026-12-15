"""Edit and interrupt a stateful handler in two disposable Studio workspaces."""

import json
import tempfile
import uuid

from handler_test import digest
from playwright.sync_api import expect


def check(browser, service, out, report):
    context = browser.new_context(
        viewport={"width": 1360, "height": 880}, reduced_motion="reduce"
    )
    page = context.new_page()
    page.set_default_timeout(4700)
    sent, errors = [], []
    page.on("pageerror", lambda err: errors.append(str(err)))

    def record(req):
        if req.method == "POST" and req.url.endswith("/commands"):
            sent.append(req.post_data_json)

    page.on("request", record)

    def latest(op):
        return next(v for v in reversed(sent) if v["op"] == op)

    def click(name):
        page.get_by_role("button", name=name, exact=True).click()

    def text(selector, value):
        expect(page.locator(selector)).to_contain_text(value)

    def shot(tag):
        assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")
        page.screenshot(path=out / ("state-" + tag + ".png"), full_page=True)

    def read(path):
        response = page.request.get(base + path, headers={"X-Studio": "1"})
        assert response.ok
        return response.json()

    def view(name="brunch"):
        return read("/v1/workspaces/" + name + "/actors/logic")

    def post(data, status=200):
        response = page.request.post(
            base + "/v1/workspaces/brunch/commands",
            headers={"Origin": base, "X-Studio": "1"},
            data=data,
        )
        assert response.status == status, (response.status, response.text()[:230])
        return response.json()

    def apply(label):
        previous = page.locator("#revision").text_content()
        click(label)
        expect(page.locator("#review")).to_be_visible()
        click("Apply")
        expect(page.locator("#revision")).not_to_have_text(previous)

    def stable(snapshot, root="brunch"):
        current = view(root)
        for k in ("state", "revision", "trace", "cursor", "pending"):
            assert snapshot[k] == current[k], k

    def select(kind):
        page.locator('[data-node="' + ids[kind] + '"]').click()
        expect(page.locator("#source-node")).to_have_attribute("data-source", ids[kind])

    def trace(snapshot, op):
        return [t for t in snapshot["trace"] if t["operation_id"] == op]

    def counts(snapshot):
        return {
            "revision": snapshot["revision"],
            "pending": snapshot["pending"],
            "unconfirmed": snapshot["queue"]["unconfirmed"],
            "digest": digest(snapshot["state"]),
        }

    evidence = {}
    with tempfile.TemporaryDirectory() as folder:
        try:
            with service(folder) as base:
                port = int(base.split(":")[-1])
                page.goto(base + "/#home/Handler")
                for root in ("home", "brunch"):
                    if root == "brunch":
                        page.select_option("#scope", root)
                        text("#crumb", "Brunch")
                        click("Handler")
                    text("#inspect", "Draft handler")
                    for k in (
                        "Input",
                        "Read state",
                        "Add",
                        "Reduce",
                        "Validate",
                        "Return",
                    ):
                        click("Add actor")
                        if k == "Read state":
                            page.fill("#search", "read state")
                            page.keyboard.press("Enter")
                            text("#change", "Add Actor")
                            click("Apply")
                            expect(page.locator("[data-node]")).to_have_count(2)
                        else:
                            apply(k)
                    ids = {
                        k: i for i, k in view(root)["state"]["draft"]["nodes"].items()
                    }
                    for src, dst, pin in (
                        ("Input", "Add", "Value"),
                        ("ReadState", "Add", "Operand"),
                        ("Add", "Reduce", "Value"),
                        ("Reduce", "Validate", "Value"),
                        ("Validate", "Return", "Value"),
                    ):
                        page.select_option("#from", ids[src])
                        page.select_option("#to", ids[dst])
                        page.select_option("#in-port", pin)
                        apply("Connect")
                    text("#handler-state", "Initial 0")
                    if root == "home":
                        for k in ("ReadState", "Reduce"):
                            select(k)
                            page.fill("#handler-field", "visits")
                            apply("Set field")
                    apply("Publish handler")
                    value = 4 if root == "home" else 7
                    page.fill("#run-value", str(value))
                    apply("Run published")
                    text("#handler-state", "Saved " + str(value))
                    if root == "home":
                        home = view("home")
                        assert home["state"]["memory"] == {"visits": 4}
                        evidence["home"] = home["state"]
                        shot("home")

                initial = view()
                select("Reduce")
                page.fill("#handler-field", "other")
                click("Set field")
                text("#diff", "total → other")
                click("Cancel")
                stable(initial)
                apply("Set field")
                page.fill("#run-value", "5")
                click("Test draft")
                text("#handler-state", "Draft · other")
                text("#handler-state", "0 → 12")
                click("Run published")
                text("#diff", "Save · total")
                text("#diff", "7 → 12")
                shot("preview")
                stale = latest("test")["command"]
                click("Cancel")
                assert view()["state"]["memory"] == {"total": 7}
                # Race an open preview against a separate, valid edit.
                click("Run published")
                text("#diff", "7 → 12")
                raced = latest("test")["command"]
                undo = {
                    **stale,
                    "operation_id": str(uuid.uuid4()),
                    "action": "Undo",
                    "payload": {},
                }
                assert (
                    post({"op": "send", "target": "logic", "command": undo})["status"]
                    == "committed"
                )
                click("Apply")
                text("#status", "Revision changed")
                failed = read("/v1/receipts/" + raced["operation_id"] + "?scope=brunch")
                assert failed["error"] == "VersionConflict"
                before = view()
                s = before["state"]
                assert s == initial["state"]
                evidence.update(stale=raced, rejected=failed, before=s)
                page.fill("#run-value", "5")
                click("Test draft")
                text("#result", "Draft result 12")
                text("#handler-state", "Saved 7")
                text("#handler-state", "7 → 12")
                select("ReadState")
                draft = latest("test")
                prediction = post(draft)
                assert prediction["state"]["memory"] == s["memory"]
                assertion = {**draft, "op": "assert", "expected": 12}
                recorded = post(assertion)
                assert recorded["result"] == "pass" and recorded["effects"] == 0
                assert recorded["execution"] == prediction["state"]["execution"]
                evidence.update(
                    draft=draft["command"], prediction=prediction, recorded=recorded
                )
                shot("draft")
                page.set_viewport_size({"width": 375, "height": 812})
                page.locator("#handler-state").scroll_into_view_if_needed()
                shot("phone")
                page.set_viewport_size({"width": 1360, "height": 880})
                page.fill("#run-value", "99")
                click("Run published")
                text("#result", "OutOfRange")
                expect(page.locator("#source-node")).to_have_attribute(
                    "data-source", ids["Validate"]
                )
                text("#handler-state", "Saved 7")
                expect(page.locator("#handler-state")).not_to_contain_text("Draft")
                rejection = post(latest("test"), 409)
                assert rejection["fault"]["id"] == ids["Validate"]
                evidence.update(invalid=latest("test")["command"], fault=rejection)
                shot("fault")
                stable(before)
                stable(home, "home")
                report["results"]["logic_values"] = 1
                click("Trace")
                text("#crumb", "Handler trace")
                page.fill("#break-value", "5")
                click("Set breakpoint")
                text("#track", "RunHandler=5")
                click("Handler")
                page.fill("#run-value", "5")
                click("Run published")
                text("#diff", "7 → 12")
                preview = post(latest("test"))
                click("Apply")
                text("#mode", "Paused")
                queued = latest("send")
                command = queued["command"]
                op = command["operation_id"]
                path = "/v1/receipts/" + op + "?scope=brunch"
                pending = read(path)
                assert pending["phase"] == "target.inbox"
                paused = view()
                assert paused["pending"] == 1 and paused["state"] == s
                click("Trace")
                text("#inspect", "target.inbox")
                shot("paused")
            with service(folder, port) as base:
                page.reload()
                text("#mode", "Paused")
                text("#inspect", "target.inbox")
                assert post(queued) == pending and view()["state"] == s
                click("Step")
                text("#status", "Domain paused. 0 pending.")
                step = view()
                assert step["pending"] == 0 and step["queue"]["unconfirmed"] == 1
                assert step["state"] == preview["state"]
                assert step["state"]["memory"] == {"total": 12}
                click("Resume")
                text("#mode", "Local sandbox")
                receipt = read(path)
                retry = post(queued)
                assert receipt == retry and receipt["status"] == "committed"
                final = view()
                assert (
                    final["queue"]["unconfirmed"] == 0
                    and final["state"] == step["state"]
                )
                assert (
                    final["revision"] == before["revision"] + 1 == receipt["revision"]
                )
                assert post(assertion) == recorded
                assert recorded["execution"] == final["state"]["execution"]
                steps = trace(final, op)
                assert [v["step"] for v in steps] == [
                    "outbox",
                    "edge.inbox",
                    "edge.outbox",
                    "target.inbox",
                    "committed",
                ]
                assert digest(final["state"]) == receipt["digest"]
                click("Replay")
                text("#replay", "Saved · total")
                text("#replay", "12")
                page.locator("#replay").scroll_into_view_if_needed()
                shot("replay")
                replay = read(
                    "/v1/workspaces/brunch/actors/logic/replay?cursor="
                    + str(steps[-1]["cursor"])
                )
                assert replay["effects"] == 0 and replay["state"] == final["state"]
                click("Handler")
                text("#handler-state", "Saved 12")
                click("View r1")
                select("Reduce")
                expect(page.locator("#handler-field")).to_be_disabled()
                expect(page.locator("#handler-field")).to_have_value("total")
                expect(page.locator("#path button")).to_have_count(6)
                shot("saved")
                stable(final)
                stable(home, "home")
                assert not errors, errors
                evidence.update(
                    command=command,
                    preview=preview,
                    paused=counts(paused),
                    pending=pending,
                    receipt=receipt,
                    retry=retry,
                    after_step=counts(step),
                    after_resume=counts(final),
                    steps=steps,
                    replay=replay,
                    home_after=digest(view("home")["state"]),
                )
                (out / "logic-state.json").write_text(
                    json.dumps(evidence, indent=2) + "\n"
                )
                report["results"]["logic_resume"] = 1
                report["observations"]["logic_values"] = {
                    "roots": 2,
                    "before": 7,
                    "input": 5,
                    "proposal": 12,
                    "rejected": 99,
                    "other": 4,
                }
                report["observations"]["logic_resume"] = {
                    "after": 12,
                    "commits": 1,
                    "effects": 0,
                }
                print(
                    "handler state", report["observations"]["logic_resume"], flush=True
                )
        except Exception:
            page.screenshot(path=out / "state-failure.png", full_page=True)
            print(
                "State status",
                page.locator("#status").text_content(),
                errors,
                flush=True,
            )
            raise
        finally:
            context.close()
