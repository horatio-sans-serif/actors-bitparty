use super::*;

fn edit(action: &str, payload: Value, rev: i64) -> Command {
    Command {
        target_actor_id: "logic".into(),
        ..cmd(action, payload, rev)
    }
}
fn apply(s: &Value, action: &str, payload: Value) -> Value {
    logic::reduce(s, &edit(action, payload, 0), None).unwrap()
}
fn graph() -> Value {
    let mut nodes = json!({});
    for (id, kind) in [
        ("i", "Input"),
        ("c", "Compare"),
        ("b", "Branch"),
        ("d", "Double"),
        ("a", "Increment"),
        ("j", "Join"),
        ("v", "Validate"),
        ("r", "Return"),
    ] {
        nodes[id] = json!(kind);
    }
    let mut s = logic::initial();
    s["draft"]["nodes"] = nodes;
    s
}
fn wires() -> Vec<Value> {
    [
        ("i", "Value", "c", "Value"),
        ("c", "Value", "b", "Value"),
        ("c", "Condition", "b", "Condition"),
        ("b", "Yes", "d", "Value"),
        ("b", "No", "a", "Value"),
        ("d", "Value", "j", "Yes"),
        ("a", "Value", "j", "No"),
        ("j", "Value", "v", "Value"),
        ("v", "Value", "r", "Value"),
    ]
    .into_iter()
    .map(|(s, o, t, i)| json!({"source":s,"target":t,"output":o,"input":i}))
    .collect()
}
fn connect(mut s: Value, wires: impl IntoIterator<Item = Value>) -> Value {
    for w in wires {
        s = apply(&s, "Connect", w);
    }
    s
}
pub(super) fn paths() -> Result<()> {
    let a = apply(&connect(graph(), wires()), "PublishHandler", json!({}));
    let b = apply(
        &connect(graph(), wires().into_iter().rev()),
        "PublishHandler",
        json!({}),
    );
    assert_eq!(a["published"], b["published"]);
    assert_eq!(a["program"], b["program"]);
    let ids = |list: &Value| {
        list.as_array()
            .unwrap()
            .iter()
            .map(|v| v["id"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&a["program"]), ["i", "c", "b", "d", "a", "j", "v", "r"]);
    for (x, y, arm) in [(-1, 0, "a"), (9, 10, "a"), (10, 20, "d"), (50, 100, "d")] {
        let live = apply(&a, "RunHandler", json!({"input":x}));
        let test = apply(&b, "TestHandler", json!({"input":x}));
        assert_eq!(live["result"], y);
        assert_eq!(live["execution"], test["execution"]);
        assert_eq!(
            ids(&live["execution"]["path"]),
            ["i", "c", "b", arm, "j", "v", "r"]
        );
        assert_eq!(live["execution"]["graph"], host::hash(&a["program"]));
        // 60bd2e3 browser capture, using this fixture's short IDs.
        if x == 10 {
            assert!(live.get("memory").is_none());
            assert_eq!(
                host::hash(&json!([live["program"], live["execution"]])),
                "3976afc95b8fce79837745e339c8a3a6530d99bffd4fb278f3a3f6d3c63178d6"
            );
        }
    }
    for (x, error) in [(51, "OutOfRange"), (i64::MAX, "Overflow")] {
        assert_eq!(
            logic::reduce(&a, &edit("RunHandler", json!({"input":x}), 0), None),
            Err(error)
        );
    }
    // An eager evaluator would reject 101 on the unused No path.
    let mut lazy = graph();
    lazy["draft"]["nodes"]["a"] = json!("Validate");
    lazy["draft"]["nodes"]["v"] = json!("Increment");
    assert_eq!(
        apply(&connect(lazy, wires()), "TestHandler", json!({"input":101}))["result"],
        203
    );
    // A second decision inside Yes must close before the outer Join.
    let mut n = graph();
    for (id, kind) in [
        ("cc", "Compare"),
        ("bb", "Branch"),
        ("jj", "Join"),
        ("aa", "Increment"),
    ] {
        n["draft"]["nodes"][id] = json!(kind);
    }
    let mut w = wires();
    w[3]["target"] = json!("cc");
    w[5]["source"] = json!("jj");
    for (s, o, t, i) in [
        ("cc", "Value", "bb", "Value"),
        ("cc", "Condition", "bb", "Condition"),
        ("bb", "Yes", "d", "Value"),
        ("bb", "No", "aa", "Value"),
        ("d", "Value", "jj", "Yes"),
        ("aa", "Value", "jj", "No"),
    ] {
        w.push(json!({"source":s,"output":o,"target":t,"input":i}));
    }
    let n = apply(
        &connect(n, w),
        "SetThreshold",
        json!({"id":"cc","value":20}),
    );
    for (x, y) in [(9, 10), (19, 20), (20, 40)] {
        assert_eq!(apply(&n, "TestHandler", json!({"input":x}))["result"], y);
    }
    Ok(())
}
pub(super) fn guards() -> Result<()> {
    let mut cross = wires();
    cross[5]["input"] = json!("No");
    cross[6]["input"] = json!("Yes");
    let swapped = connect(graph(), cross);
    let blank = graph();
    let one = connect(graph(), [wires()[0].clone()]);
    let cycle = connect(graph(), [json!({"source":"d","target":"a"})]);
    for (s, action, p, code) in [
        (&swapped, "PublishHandler", json!({}), "JoinOrder"),
        (&blank, "PublishHandler", json!({}), "UnconnectedPort"),
        (
            &blank,
            "Connect",
            json!({"source":"c","output":"Condition","target":"v"}),
            "PortMismatch",
        ),
        (
            &blank,
            "Connect",
            json!({"source":"b","target":"v"}),
            "PortMismatch",
        ),
        (
            &one,
            "Connect",
            json!({"source":"i","target":"a"}),
            "PortOccupied",
        ),
        (
            &one,
            "Connect",
            json!({"source":"a","target":"c"}),
            "PortOccupied",
        ),
        (
            &cycle,
            "Connect",
            json!({"source":"a","target":"d"}),
            "WaitCycle",
        ),
        (
            &blank,
            "SetThreshold",
            json!({"id":"d","value":12}),
            "PortMismatch",
        ),
        (
            &one,
            "Connect",
            json!({"source":"b","output":"maybe","target":"a"}),
            "BadSchema",
        ),
    ] {
        assert_eq!(logic::reduce(s, &edit(action, p, 0), None), Err(code));
    }
    let mut full = logic::initial();
    for _ in 0..64 {
        full = apply(&full, "AddActor", json!({"kind":"Double"}));
    }
    assert_eq!(
        logic::reduce(&full, &edit("AddActor", json!({"kind":"Double"}), 0), None),
        Err("QueueFull")
    );
    let net = json!({"nodes":{"x":"Input","y":"Double","z":"Return"},"edges":{"x":"y","y":"z"}});
    let mut old = json!({"draft":net,"undo":[],"published":net,"revision":1,"result":null});
    let after = apply(&old, "RunHandler", json!({"input":5}));
    old["result"] = json!(10);
    assert_eq!(after, old);
    let mapped = apply(&old, "PublishHandler", json!({"mapped":true}));
    assert!(mapped["result"].is_null());
    assert_eq!(mapped["program"][1]["id"], "y");
    let saved = apply(&mapped, "RunHandler", json!({"input":5}));
    assert_eq!(saved["execution"]["path"][1]["value"], 10);
    let before = connect(graph(), wires());
    let removed = apply(&before, "RemoveActor", json!({"id":"b"}));
    assert_eq!(apply(&removed, "Undo", json!({}))["draft"], before["draft"]);
    let unwired = apply(
        &before,
        "Disconnect",
        json!({"source":"c","output":"Condition"}),
    );
    assert_eq!(apply(&unwired, "Undo", json!({}))["draft"], before["draft"]);
    Ok(())
}
pub(super) fn journal() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let mut ids = json!({});
    let mut rev = 0;
    for (id, k) in graph()["draft"]["nodes"].as_object().unwrap() {
        let c = edit("AddActor", json!({"kind":k}), rev);
        ids[id] = json!(c.operation_id);
        assert_eq!(send(&mut h, &c)?["status"], "committed");
        rev += 1;
    }
    for mut w in wires() {
        for key in ["source", "target"] {
            w[key] = ids[w[key].as_str().unwrap()].clone();
        }
        assert_eq!(
            send(&mut h, &edit("Connect", w, rev))?["status"],
            "committed"
        );
        rev += 1;
    }
    let state = h.projection("brunch", "logic")?;
    let check = edit("TestHandler", json!({"input":9}), rev);
    let observed = h.check("brunch", "logic", &check, 10)?;
    assert_eq!(observed["result"], "pass");
    assert_eq!(observed["effects"], 0);
    assert_eq!(observed["execution"]["path"][3]["id"], ids["a"]);
    assert_eq!(send(&mut h, &check)?["error"], "OperationConflict");
    let test = edit("TestHandler", json!({"input":51}), rev);
    assert_eq!(
        h.predict("brunch", "logic", &test)?["fault"]["id"],
        ids["v"]
    );
    assert_eq!(send(&mut h, &test)?["error"], "PermissionDenied");
    assert!(
        h.get_receipt("brunch", &test.operation_id.to_string())?
            .is_null()
    );
    assert_eq!(h.projection("brunch", "logic")?, state);
    assert_eq!(
        send(&mut h, &edit("PublishHandler", json!({}), rev))?["status"],
        "committed"
    );
    rev += 1;
    let rule = debug::compile("logic", &json!({"action":"RunHandler","equals":10})).unwrap();
    h.control("brunch", false, Some(&rule))?;
    assert_eq!(
        send(&mut h, &edit("RunHandler", json!({"input":9}), rev))?["status"],
        "committed"
    );
    rev += 1;
    let c = edit("RunHandler", json!({"input":10}), rev);
    let preview = h.predict("brunch", "logic", &c)?;
    assert_eq!(send(&mut h, &c)?["status"], "accepted");
    assert_eq!(h.view("brunch", "logic", 0)?["paused"], true);
    drop(h);
    let mut h = fixtures(&tmp.0)?;
    assert_eq!(h.projection("brunch", "logic")?["result"], 10);
    assert_eq!(h.latest_check("brunch", "logic")?, observed);
    assert_eq!(send(&mut h, &c)?["status"], "accepted");
    assert!(h.step("brunch", true)?);
    h.control("brunch", false, None)?;
    let r = send(&mut h, &c)?;
    assert_eq!(r["status"], "committed");
    assert_eq!(r["digest"], preview["digest"]);
    assert_eq!(r["revision"], rev + 1);
    let mut altered = c.clone();
    altered.payload["input"] = json!(9);
    assert_eq!(send(&mut h, &altered)?["error"], "OperationConflict");
    altered.operation_id = Uuid::new_v4();
    assert_eq!(send(&mut h, &altered)?["error"], "VersionConflict");
    assert_eq!(h.projection("home", "logic")?, logic::initial());
    let p = h.projection("brunch", "logic")?;
    assert_eq!(p["result"], 20);
    let replay = h.replay("brunch", "logic", i64::MAX)?;
    assert_eq!(replay["state"], p);
    assert_eq!(replay["effects"], 0);
    assert_eq!(send(&mut h, &c)?, r);
    Ok(())
}
