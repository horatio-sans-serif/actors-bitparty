use super::*;

fn gig_cmd(action: &str, payload: Value, rev: i64) -> Command {
    let mut c = cmd(action, payload, rev);
    c.target_actor_id = "gig".into();
    c
}

fn note(rev: i64, order: i64, text: &str) -> Command {
    gig_cmd(
        "EditGigAnnotation",
        json!({"change":{
            "op":"Save","id":null,"target":{"kind":"gig","id":"brunch"},
            "kind":"note","text":text,"order":order,"scope":"owner"
        }}),
        rev,
    )
}
fn remove(c: &Command, rev: i64) -> Command {
    gig_cmd(
        "EditGigAnnotation",
        json!({"change":{"op":"Remove","id":c.operation_id}}),
        rev,
    )
}
fn undo(c: &Command, rev: i64) -> Command {
    gig_cmd(
        "UndoGigAnnotation",
        json!({"operation":c.operation_id}),
        rev,
    )
}
fn schedule(rev: i64) -> Command {
    gig_cmd(
        "ScheduleGig",
        json!({"venue":"harbor","zone":"America/New_York",
        "startMs":1800000000000i64,"finish":{"durationMinutes":90}}),
        rev,
    )
}
fn apply(h: &mut Host, c: &Command) -> Result<Value> {
    let before = h.projection("brunch", "gig")?;
    let preview = h.predict("brunch", "gig", c)?;
    assert_eq!(preview["status"], "tested", "{preview}");
    assert_eq!(preview["effects"], 0);
    assert_eq!(h.projection("brunch", "gig")?, before);
    let r = send(h, c)?;
    assert_eq!(r["status"], "committed", "{r}");
    assert_eq!(r["digest"], preview["digest"]);
    assert_eq!(send(h, c)?, r);
    let next = h.projection("brunch", "gig")?;
    assert_eq!(preview["state"], next);
    let trace = h.replay("brunch", "gig", i64::MAX)?;
    assert_eq!(trace["state"], next);
    assert_eq!(trace["effects"], 0);
    Ok(next)
}
fn marks(state: &Value) -> &Value {
    &state["directory"]["annotations"]
}

pub(super) fn target() -> Result<()> {
    let temp = Scratch::new();
    let key = signing_key(&temp.0)?;
    let mut h = fixtures_with(&temp.0, Access::Owner)?;
    let publish = cmd("Publish", json!({"profile":"brunch.synthetic/1"}), 0);
    assert_eq!(send(&mut h, &publish)?["status"], "committed");
    let show = h.projection("brunch", "set")?;
    let play = cmd(
        "Cue",
        json!({"manifest":show["published"]["manifest"],"sequence":0,"preview":1,"slot":"slot-glass"}),
        1,
    );
    assert_eq!(send(&mut h, &play)?["status"], "committed");
    let running = h.projection("brunch", "set")?;
    apply(&mut h, &schedule(0))?;
    apply(
        &mut h,
        &gig_cmd(
            "RecordGigTimes",
            json!({"startMs":1800000000000i64,"endMs":null}),
            1,
        ),
    )?;
    apply(
        &mut h,
        &gig_cmd(
            "SavePerson",
            json!({"id":"p-c73b1d","roles":["Singer","Guitarist"]}),
            2,
        ),
    )?;
    for (n, line, role, label) in [
        (3, "brunch.guitar", "Guitarist", "Acoustic"),
        (4, "brunch.vocal", "Singer", "Lead vocal"),
    ] {
        apply(
            &mut h,
            &gig_cmd(
                "BindLine",
                json!({"line":line,"role":role,"person":"p-c73b1d","device":"A","channel":n-2,"width":1,"label":label,"monitor":"meter"}),
                n,
            ),
        )?;
    }
    let clean = h.projection("brunch", "gig")?;
    let check = json!({"op":"soundcheck","target":"gig","scope":"brunch"});
    let read = |h: &mut Host| -> Result<Value> {
        let doc = respond(h, &key, check.clone())?;
        Ok(serde_json::from_str(
            doc["body"].as_str().ok_or("no signed soundcheck")?,
        )?)
    };
    let input = read(&mut h)?;
    let a = note(5, 7, "Confirm the load in");
    let mut b = note(6, 2, "Watch for the nod");
    b.payload["change"]["kind"] = json!("cue");
    let c = note(7, 7, "Confirm the count");
    apply(&mut h, &a)?;
    apply(&mut h, &b)?;
    let mut state = apply(&mut h, &c)?;
    let list = marks(&state).as_array().unwrap();
    assert_eq!(list.len(), 3);
    assert_eq!(list[0]["kind"], "cue");
    assert_eq!(list[0]["id"], json!(b.operation_id));
    assert!(list[1]["id"].as_str() < list[2]["id"].as_str());
    for item in list {
        assert_eq!(item["target"], json!({"id":"brunch","kind":"gig"}));
        assert_eq!(item["scope"], "owner");
        assert!(item.get("song").is_none());
    }
    state["directory"]
        .as_object_mut()
        .unwrap()
        .remove("annotations");
    assert_eq!(state, clean);
    let mut after = read(&mut h)?;
    assert_eq!(after["gigRevision"], 8);
    after["gigRevision"] = input["gigRevision"].clone();
    assert_eq!(after, input);
    assert_eq!(h.projection("brunch", "set")?, running);
    Ok(())
}

pub(super) fn guard() -> Result<()> {
    let temp = Scratch::new();
    let key = signing_key(&temp.0)?;
    let mut h = fixtures(&temp.0)?;
    let create = note(0, 1, "Check after the break");
    for op in ["test", "send", "assert"] {
        let r = respond(
            &mut h,
            &key,
            json!({"op":op,"scope":"brunch","target":"gig","command":create,"directoryOwner":true}),
        )?;
        assert_eq!(r["error"], "PermissionDenied");
    }
    assert_eq!(send(&mut h, &create)?["error"], "PermissionDenied");
    drop(h);
    let mut h = fixtures_with(&temp.0, Access::Owner)?;
    for (field, bad) in [
        ("scope", json!("studio")),
        ("scope", json!("stage")),
        ("order", json!(0)),
        ("order", json!(1000)),
        ("kind", json!("chord")),
        ("id", json!("unknown")),
        ("text", json!("bad\nline")),
        ("text", json!("é".repeat(181))),
        ("text", json!(" ")),
        ("unknown", json!(true)),
        ("target", json!({"kind":"set","id":"set"})),
        ("target", json!({"kind":"gig","id":"home"})),
    ] {
        let mut malformed = note(0, 1, "Example");
        malformed.payload["change"][field] = bad;
        assert_eq!(send(&mut h, &malformed)?["status"], "rejected");
    }
    assert_eq!(
        send(&mut h, &note(1, 1, "Too soon"))?["error"],
        "VersionConflict"
    );
    assert_eq!(count(&h, "work")?, 0);
    h.control("brunch", true, None)?;
    let queued = note(0, 2, "Needs an owner");
    assert_eq!(
        h.submit("brunch", &queued, Lane::Interactive)?["status"],
        "accepted"
    );
    drop(h);
    let mut h = fixtures(&temp.0)?;
    h.control("brunch", false, None)?;
    h.drain("brunch")?;
    assert_eq!(
        h.get_receipt("brunch", &queued.operation_id.to_string())?["error"],
        "PermissionDenied"
    );
    assert_eq!(h.projection("brunch", "gig")?, gig::initial());
    drop(h);
    let mut h = fixtures_with(&temp.0, Access::Retain)?;
    apply(&mut h, &create)?;
    let mut dupe = create.clone();
    dupe.payload["change"]["text"] = json!("Different");
    assert_eq!(send(&mut h, &dupe)?["error"], "OperationConflict");
    let cursor = h.view("brunch", "gig", 0)?["cursor"].clone();
    let cleared = apply(&mut h, &remove(&create, 1))?;
    assert_eq!(*marks(&cleared), json!([]));
    drop(h);
    let mut h = fixtures(&temp.0)?;
    for op in [
        "state",
        "test",
        "send",
        "compare",
        "control",
        "replay",
        "soundcheck",
    ] {
        let r = respond(
            &mut h,
            &key,
            json!({"op":op,"scope":"brunch","target":"gig","cursor":cursor,"command":schedule(2)}),
        )?;
        assert_eq!(r["error"], "PermissionDenied", "{op}");
        assert!(!r.to_string().contains("Check after the break"));
    }
    let r = respond(
        &mut h,
        &key,
        json!({"op":"state","scope":"brunch","target":"set"}),
    )?;
    assert_eq!(r["revision"], 0);
    let receipt = respond(
        &mut h,
        &key,
        json!({"op":"receipt","scope":"brunch","id":create.operation_id}),
    )?;
    assert_eq!(receipt["error"], "PermissionDenied");
    assert!(receipt.get("input").is_none());
    assert!(r["state"]["rows"].is_array());
    Ok(())
}

pub(super) fn undo_history() -> Result<()> {
    let temp = Scratch::new();
    let key = signing_key(&temp.0)?;
    let mut h = fixtures_with(&temp.0, Access::Owner)?;
    let create = note(0, 3, "Owner count");
    apply(&mut h, &create)?;
    let undone = apply(&mut h, &undo(&create, 1))?;
    assert_eq!(*marks(&undone), json!([]));
    drop(h);
    let mut h = fixtures(&temp.0)?;
    assert_eq!(
        respond(
            &mut h,
            &key,
            json!({"op":"replay","scope":"brunch","target":"gig","cursor":1})
        )?["error"],
        "PermissionDenied"
    );
    drop(h);
    let mut h = fixtures_with(&temp.0, Access::Owner)?;
    let another = note(2, 7, "Reserve chairs");
    let initial = apply(&mut h, &another)?;
    let mut change = note(3, 1, "Check chairs");
    change.payload["change"]["id"] = json!(another.operation_id);
    let edited = apply(&mut h, &change)?;
    assert_eq!(marks(&edited)[0]["id"], json!(another.operation_id));
    assert_eq!(marks(&edited)[0]["order"], 1);
    drop(h);
    let mut h = fixtures_with(&temp.0, Access::Owner)?;
    assert_eq!(send(&mut h, &change)?["revision"], 4);
    assert_eq!(h.projection("brunch", "gig")?, edited);
    assert_eq!(send(&mut h, &undo(&another, 4))?["error"], "NoHistory");
    assert_eq!(apply(&mut h, &undo(&change, 4))?, initial);
    let clear = remove(&another, 5);
    apply(&mut h, &clear)?;
    assert_eq!(apply(&mut h, &undo(&clear, 6))?, initial);
    let add = note(7, 1, "Check the door");
    apply(&mut h, &add)?;
    let scheduled = apply(&mut h, &schedule(8))?;
    assert_eq!(send(&mut h, &undo(&add, 9))?["error"], "NoHistory");
    assert_eq!(h.projection("brunch", "gig")?, scheduled);
    Ok(())
}
