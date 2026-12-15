use super::*;

fn update(pin: &str, rev: i64) -> Command {
    cmd(
        "Publish",
        json!({"profile":"brunch.synthetic/1","basedOn":pin}),
        rev,
    )
}
fn switch(old: &Value, new: &Value, seq: i64, rev: i64) -> Command {
    cmd(
        "Rebase",
        json!({"loaded":old["manifest"],"incoming":new["manifest"],"sequence":seq}),
        rev,
    )
}
fn commit(h: &mut Host, c: &Command) -> Result<Value> {
    let expected = h.predict("brunch", "set", c)?;
    let r = send(h, c)?;
    assert_eq!(r["status"], "committed", "{r}");
    assert_eq!(r["digest"], expected["digest"]);
    Ok(r)
}
fn cue(h: &mut Host, pin: &Value, seq: i64, rev: i64) -> Result<()> {
    commit(
        h,
        &cmd(
            "Cue",
            json!({"slot":"slot-glass","manifest":pin["manifest"],"preview":pin["body"]["revision"],"sequence":seq}),
            rev,
        ),
    )?;
    Ok(())
}
pub(super) fn hold() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let key = signing_key(&tmp.0)?;
    let read = |h: &mut Host, op: &str| {
        respond(
            h,
            &key,
            json!({"op":op,"scope":"brunch","challenge":"aa929405-110d-4595-adcf-8dc2572f9fef"}),
        )
    };
    let mut first = cmd("Publish", json!({"profile":"brunch.synthetic/1"}), 0);
    let send_rpc = |h: &mut Host, c: &Command| {
        respond(h, &key, json!({"op":"send","scope":"brunch","command":c}))
    };
    first.expected_revision = 1;
    assert_eq!(send_rpc(&mut h, &first)?["error"], "VersionConflict");
    first.expected_revision = 0;
    let receipt = send_rpc(&mut h, &first)?;
    assert_eq!(receipt["status"], "committed");
    let pin = h.projection("brunch", "set")?["published"].clone();
    let signed = read(&mut h, "bundle")?;
    cue(&mut h, &pin, 0, 1)?;
    let stage = read(&mut h, "stage")?;
    let active = read(&mut h, "activation")?;
    commit(
        &mut h,
        &cmd("SetTempo", json!({"slot":"slot-glass","bpm":108}), 2),
    )?;
    let mut bypass = cmd("Publish", first.payload.clone(), 3);
    let denied = send_rpc(&mut h, &bypass)?;
    assert_eq!(denied["error"], "VersionConflict");
    assert_eq!(denied["operation_id"], bypass.operation_id.to_string());
    bypass.payload["basedOn"] = Value::Null;
    assert_eq!(send_rpc(&mut h, &bypass)?["error"], "VersionConflict");
    assert_eq!(send_rpc(&mut h, &first)?, receipt);
    let wrong = update("wrong", 3);
    let missing = cmd("Publish", json!({"basedOn":pin["manifest"]}), 3);
    assert_eq!(send(&mut h, &missing)?["error"], "UnknownProfile");
    assert_eq!(send(&mut h, &wrong)?["error"], "VersionConflict");
    let next = update(pin["manifest"].as_str().unwrap(), 3);
    assert_eq!(send_rpc(&mut h, &next)?["status"], "committed");
    let candidate = read(&mut h, "candidate")?;
    assert_ne!(candidate["manifest"], pin["manifest"]);
    let body: Value = serde_json::from_str(candidate["body"].as_str().unwrap())?;
    assert_eq!(body["rows"][1]["bpm"], 108);
    assert_eq!(candidate["manifest"], hash(&body));
    drop(h);
    let mut h = fixtures(&tmp.0)?;
    assert_eq!(read(&mut h, "stage")?, stage);
    assert_eq!(read(&mut h, "activation")?, active);
    assert_eq!(read(&mut h, "bundle")?, signed);
    assert_eq!(read(&mut h, "candidate")?, candidate);
    assert_eq!(
        send(
            &mut h,
            &cmd(
                "Cue",
                json!({"slot":"slot-glass","manifest":candidate["manifest"],"preview":4,"sequence":1}),
                4
            )
        )?["error"],
        "VersionConflict"
    );
    cue(&mut h, &pin, 1, 4)?;
    let s = h.projection("brunch", "set")?;
    assert_eq!(s["active"]["slot"]["bpm"], 96);
    assert_eq!(h.replay("brunch", "set", i64::MAX)?["state"], s);
    Ok(())
}

pub(super) fn apply() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    commit(
        &mut h,
        &cmd("Publish", json!({"profile":"brunch.synthetic/1"}), 0),
    )?;
    let pin = h.projection("brunch", "set")?["published"].clone();
    let manifest = pin["manifest"].as_str().unwrap();
    let arm = |armed: bool, sequence: i64, rev: i64| {
        cmd(
            "SetArmed",
            json!({"manifest":manifest,"sequence":sequence,"armed":armed}),
            rev,
        )
    };
    commit(&mut h, &arm(true, 0, 1))?;
    commit(&mut h, &update(manifest, 2))?;
    let pending = h.projection("brunch", "set")?["candidate"].clone();
    assert_eq!(
        send(&mut h, &switch(&pin, &pending, 0, 3))?["error"],
        "ShowLocked"
    );
    cue(&mut h, &pin, 0, 3)?;
    let live = h.projection("brunch", "set")?;
    assert_eq!(live["lock"], "live");
    assert_eq!(
        send(&mut h, &switch(&pin, &pending, 1, 4))?["error"],
        "ShowLocked"
    );
    assert_eq!(send(&mut h, &arm(false, 0, 4))?["error"], "VersionConflict");
    assert_eq!(h.projection("brunch", "set")?, live);
    commit(&mut h, &arm(false, 1, 4))?;
    let stale = switch(&pin, &pending, 1, 5);
    let preview = h.predict("brunch", "set", &stale)?;
    assert_eq!(preview["state"]["published"], pending);
    assert_eq!(h.projection("brunch", "set")?["published"], pin);
    commit(&mut h, &update(manifest, 5))?;
    let next = h.projection("brunch", "set")?["candidate"].clone();
    for c in [
        stale,
        switch(&pin, &pending, 1, 6),
        switch(&pending, &next, 1, 6),
        switch(&pin, &next, 0, 6),
    ] {
        assert_eq!(send(&mut h, &c)?["error"], "VersionConflict");
    }
    let c = switch(&pin, &next, 1, 6);
    let r = commit(&mut h, &c)?;
    drop(h);
    let mut h = fixtures(&tmp.0)?;
    assert_eq!(send(&mut h, &c)?, r);
    let s = h.projection("brunch", "set")?;
    assert!(s["active"].is_null() && s.get("candidate").is_none());
    assert_eq!(s["show_seq"], 1);
    assert_eq!(s["published"], next);
    cue(&mut h, &next, 1, 7)?;
    let s = h.projection("brunch", "set")?;
    assert_eq!(s["active"]["sequence"], 2);
    assert_eq!(s["active"]["manifest"], next["manifest"]);
    assert_eq!(h.replay("brunch", "set", i64::MAX)?["state"], s);
    Ok(())
}
