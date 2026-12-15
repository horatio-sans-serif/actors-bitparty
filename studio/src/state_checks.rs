use super::*;
use host::feed::LocalFeed;
use rusqlite::Connection;

fn logic_cmd(action: &str, payload: Value, rev: i64) -> Command {
    Command {
        target_actor_id: "logic".into(),
        ..cmd(action, payload, rev)
    }
}

fn draft(nodes: Value, edges: Value, links: Value) -> Value {
    let mut s = logic::initial();
    s["draft"] = json!({"nodes":nodes,"edges":edges,"links":links});
    s
}
fn apply(s: &Value, action: &str, p: Value) -> Value {
    logic::reduce(s, &logic_cmd(action, p, 0), None).unwrap()
}
fn install(h: &mut Host) -> Result<i64> {
    let mut ids = json!({});
    let mut rev = 0;
    for k in ["Input", "ReadState", "Add", "Reduce", "Validate", "Return"] {
        let c = logic_cmd("AddActor", json!({"kind":k}), rev);
        let r = send(h, &c)?;
        assert_eq!(r["status"], "committed", "{k} {r}");
        ids[k] = json!(c.operation_id);
        rev += 1;
    }
    for (src, dst, pin) in [
        ("Input", "Add", "Value"),
        ("ReadState", "Add", "Operand"),
        ("Add", "Reduce", "Value"),
        ("Reduce", "Validate", "Value"),
        ("Validate", "Return", "Value"),
    ] {
        let c = logic_cmd(
            "Connect",
            json!({"source":ids[src],"target":ids[dst],"input":pin}),
            rev,
        );
        assert_eq!(send(h, &c)?["status"], "committed");
        rev += 1;
    }
    for (action, p) in [
        ("PublishHandler", json!({})),
        ("RunHandler", json!({"input":7})),
    ] {
        assert_eq!(send(h, &logic_cmd(action, p, rev))?["status"], "committed");
        rev += 1;
    }
    Ok(rev)
}
pub(super) fn state() -> Result<()> {
    let d = Scratch::new();
    let mut h = fixtures(&d.0)?;
    let rev = install(&mut h)?;
    let s = h.projection("brunch", "logic")?;
    assert_eq!(s["memory"], json!({"total":7}));
    assert_eq!(s["program"][1]["kind"], "ReadState");
    assert_eq!(s["program"][1]["field"], "total");
    assert_eq!(s["program"][2]["inputs"][1]["input"], "Operand");
    let t = logic_cmd("TestHandler", json!({"input":5}), rev);
    let r = h.check("brunch", "logic", &t, 12)?;
    assert_eq!(r["result"], "pass");
    assert_eq!(r["effects"], 0);
    assert_eq!(
        r["execution"]["changes"],
        json!([{"id":s["program"][3]["id"],"field":"total","before":7,"after":12}])
    );
    assert_eq!(h.projection("brunch", "logic")?, s);
    let c = logic_cmd("RunHandler", json!({"input":5}), rev);
    let predicted = h.predict("brunch", "logic", &c)?;
    assert_eq!(predicted["state"]["memory"]["total"], 12);
    assert_eq!(predicted["state"]["execution"], r["execution"]);
    assert_eq!(h.projection("brunch", "logic")?, s);
    assert_eq!(send(&mut h, &c)?["digest"], predicted["digest"]);
    assert_eq!(h.projection("home", "logic")?, logic::initial());
    let mut scoped = logic_cmd("AddActor", json!({"kind":"Input"}), 0);
    scoped.target_actor_id = "logic".into();
    scoped.scope_id = "home".into();
    scoped.exchange_id = "home.exchange".into();
    scoped.operation_id = c.operation_id;
    assert_eq!(
        h.submit("home", &scoped, Lane::Interactive)?["status"],
        "accepted"
    );
    h.drain("home")?;
    assert!(h.projection("home", "logic")?.get("memory").is_none());
    assert_eq!(h.projection("brunch", "logic")?, predicted["state"]);

    // ReadState always reads the turn's original value, even after a staged write.
    let mut n = draft(
        json!({"x":"Input","w":"Reduce","s":"ReadState","a":"Add","u":"Reduce","r":"Return"}),
        json!({"x":"w","w":"a","a":"u","u":"r"}),
        json!([{"source":"s","target":"a","input":"Operand","output":"Value"}]),
    );
    n["memory"] = json!({"total":7});
    assert_eq!(
        logic::reduce(&n, &logic_cmd("PublishHandler", json!({}), 0), None),
        Err("WriteConflict")
    );
    let keyed = apply(&n, "SetField", json!({"id":"u","field":"other"}));
    let live = apply(&keyed, "PublishHandler", json!({}));
    let saved = apply(&live, "RunHandler", json!({"input":3}));
    assert_eq!(saved["memory"], json!({"total":3,"other":10}));
    assert_eq!(saved["execution"]["changes"].as_array().unwrap().len(), 2);
    assert_eq!(apply(&saved, "Undo", json!({}))["memory"], saved["memory"]);
    assert_eq!(apply(&keyed, "Undo", json!({}))["draft"], n["draft"]);

    // Exclusive writers may share a name. A skipped arm cannot stage a change.
    let branch = draft(
        json!({"x":"Input","c":"Compare","b":"Branch","y":"Reduce","d":"Double",
        "n":"Reduce","j":"Join","r":"Return"}),
        json!({"x":"c","c":"b","d":"y","j":"r"}),
        json!([{"source":"c","output":"Condition","target":"b","input":"Condition"},
           {"source":"b","output":"Yes","target":"d"},{"source":"b","output":"No","target":"n"},
           {"source":"y","target":"j","input":"Yes"},{"source":"n","target":"j","input":"No"}]),
    );
    let plan = apply(&branch, "PublishHandler", json!({}));
    for (x, id, y) in [(9, "n", 9), (10, "y", 20)] {
        let out = apply(&plan, "RunHandler", json!({"input":x}));
        assert_eq!(out["memory"]["total"], y);
        assert_eq!(
            out["execution"]["changes"],
            json!([{"id":id,"field":"total","before":0,"after":y}])
        );
    }
    Ok(())
}

pub(super) fn rollback() -> Result<()> {
    let d = Scratch::new();
    let mut h = fixtures(&d.0)?;
    let rev = install(&mut h)?;
    let before = h.projection("brunch", "logic")?;
    let id = &before["program"][3]["id"];
    for name in [
        "",
        "other.value",
        "../set",
        "_hidden",
        "constructor",
        "a-b",
        "9",
        "abcdefghijklmnopqrstuvwxyz",
    ] {
        let c = logic_cmd("SetField", json!({"id":id,"field":name}), rev);
        assert_eq!(send(&mut h, &c)?["error"], "BadField");
    }
    let rogue = logic_cmd(
        "SetField",
        json!({"id":id,"field":"ok","scope":"home"}),
        rev,
    );
    assert_eq!(send(&mut h, &rogue)?["error"], "BadSchema");
    let mut full = before.clone();
    full["memory"] = json!({});
    for i in 0..32 {
        full["memory"][format!("f{i}")] = json!(0);
    }
    let run = logic_cmd("RunHandler", json!({"input":1}), rev);
    assert_eq!(logic::reduce(&full, &run, None), Err("StateFull"));
    full["memory"].as_object_mut().unwrap().remove("f0");
    full["memory"]["total"] = json!(2);
    let bounded = logic::reduce(&full, &run, None).unwrap();
    assert_eq!(bounded["memory"]["total"], 3);
    assert_eq!(bounded["memory"].as_object().unwrap().len(), 32);
    for (input, error, index) in [
        (99, "OutOfRange", 4),
        (9_007_199_254_740_991_i64, "Overflow", 2),
        (i64::MAX, "Overflow", 0),
    ] {
        let bad = logic_cmd("RunHandler", json!({"input":input}), rev);
        assert_eq!(
            h.predict("brunch", "logic", &bad)?["fault"]["id"],
            before["program"][index]["id"]
        );
        let r = send(&mut h, &bad)?;
        assert_eq!(r["error"], error);
        assert_eq!(send(&mut h, &bad)?, r);
        assert_eq!(h.projection("brunch", "logic")?, before);
        assert_eq!(count(&h, "events")?, rev);
        assert_eq!(count(&h, "intents")?, rev);
    }
    let first = logic_cmd("RunHandler", json!({"input":5}), rev);
    let stale = logic_cmd("RunHandler", json!({"input":3}), rev);
    assert_eq!(h.predict("brunch", "logic", &stale)?["state"]["result"], 10);
    let saved = send(&mut h, &first)?;
    let mut altered = first.clone();
    altered.payload = json!({"input":7});
    assert_eq!(send(&mut h, &altered)?["error"], "OperationConflict");
    assert_eq!(send(&mut h, &stale)?["error"], "VersionConflict");
    assert_eq!(send(&mut h, &first)?, saved);
    assert_eq!(count(&h, "intents")?, rev + 1);
    let replay = h.replay("brunch", "logic", i64::MAX)?;
    assert_eq!(replay["state"]["memory"]["total"], 12);
    assert_eq!(replay["digest"], saved["digest"]);
    assert_eq!(replay["effects"], 0);
    Ok(())
}

pub(super) fn interrupt() -> Result<()> {
    let mut c = logic_cmd("RunHandler", json!({"input":5}), 13);
    c.operation_id = Uuid::from_u128(314159);
    if let Some(dir) = env::var_os("STUDIO_TEST_DIR") {
        let path = Path::new(&dir);
        let mut h = fixtures(path)?;
        let _local = LocalFeed::open(&mut h, path)?;
        send(&mut h, &c)?;
        barrier("state-committed")?;
        panic!("no interruption");
    }
    for stage in ["before-commit", "state-committed"] {
        let d = Scratch::new();
        let predicted = {
            let mut h = fixtures(&d.0)?;
            assert_eq!(install(&mut h)?, 13);
            h.predict("brunch", "logic", &c)?
        };
        let mut child = Process::new(env::current_exe()?)
            .args(["--exact", "tests::logic_interrupt"])
            .env("STUDIO_TEST_DIR", &d.0)
            .env("STUDIO_TEST_BOUNDARY", stage)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()?;
        let start = Instant::now();
        while !d.0.join("ready").exists() {
            if let Some(code) = child.try_wait()? {
                panic!("unexpected child exit {code}");
            }
            if start.elapsed() > Duration::from_secs(15) {
                child.kill()?;
                child.wait()?;
                panic!("missing barrier");
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        child.kill()?;
        assert_eq!(child.wait()?.signal(), Some(9));
        {
            let raw = Host::open(&d.0)?;
            let v = raw.view("brunch", "logic", 0)?;
            let committed = i64::from(stage == "state-committed");
            assert_eq!(v["revision"], 13 + committed);
            assert_eq!(v["state"]["memory"]["total"], 7 + 5 * committed);
            assert_eq!(v["pending"], 1 - committed);
            assert_eq!(count(&raw, "intents")?, 13 + committed);
            assert_eq!(count(&raw, "feed_outbox")?, committed);
        }
        for pass in 0..2 {
            let mut h = fixtures(&d.0)?;
            let mut f = LocalFeed::open(&mut h, &d.0)?;
            let r = send(&mut h, &c)?;
            assert_eq!(r["digest"], predicted["digest"]);
            assert_eq!(r["revision"], 14);
            assert_eq!(f.pass(&mut h)?, pass == 0);
            assert!(!f.pass(&mut h)?);
            assert_eq!(count(&h, "events")?, 14);
            assert_eq!(count(&h, "feed_outbox")?, 1);
            let db = Connection::open_with_flags(
                d.0.join("local-changes.sqlite"),
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )?;
            let notices: i64 = db.query_row(
                "SELECT count(*) FROM received WHERE scope='brunch' AND actor='logic' AND op=?",
                [c.operation_id.to_string()],
                |r| r.get(0),
            )?;
            assert_eq!(notices, 1);
            assert_eq!(
                h.replay("brunch", "logic", i64::MAX)?["state"],
                predicted["state"]
            );
        }
        println!("state crash {stage} signal=9 prior=7 total=12 receipt=1 notice=1");
    }
    Ok(())
}
