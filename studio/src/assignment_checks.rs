use super::*;
const P: &str = "p-c73b1d";
const Q: &str = "p-36daf2";
const G: &str = "brunch.guitar";
const V: &str = "brunch.vocal";

fn change(name: &str, rev: i64, payload: Value) -> Command {
    let mut c = cmd(name, payload, rev);
    c.target_actor_id = "gig".into();
    c
}
fn duo(rev: i64, id: &str) -> Command {
    change(
        "SavePerson",
        rev,
        json!({"id":id,"roles":["Guitarist","Singer","Stagehand"]}),
    )
}
fn bind(rev: i64, line: &str) -> Command {
    let (label, role, channel, width) = if line == G {
        ("Acoustic", "Guitarist", 1, 2)
    } else {
        ("Lead vocal", "Singer", 3, 1)
    };
    change(
        "BindLine",
        rev,
        json!({"line":line,"person":P,"role":role,"label":label,"device":"A","channel":channel,"width":width,"monitor":"meter"}),
    )
}
fn apply(h: &mut Host, c: &Command) -> Result<Value> {
    let before = h.projection("brunch", "gig")?;
    let tested = h.predict("brunch", "gig", c)?;
    assert_eq!(tested["effects"], 0, "{tested}");
    assert_eq!(h.projection("brunch", "gig")?, before);
    let receipt = send(h, c)?;
    assert_eq!(receipt["status"], "committed", "{receipt}");
    assert_eq!(receipt["digest"], tested["digest"]);
    let after = h.projection("brunch", "gig")?;
    assert_eq!(after, tested["state"]);
    Ok(after["directory"]["assignments"].clone())
}
pub(super) fn routes() -> Result<()> {
    let t = Scratch::new();
    let mut h = fixtures_with(&t.0, Access::Owner)?;
    let key = signing_key(&t.0)?;
    let doc = json!({"scope":"brunch","target":"gig","op":"soundcheck"});
    apply(&mut h, &duo(0, P))?;
    let guitar = bind(1, G);
    apply(&mut h, &guitar)?;
    assert_eq!(
        respond(&mut h, &key, doc.clone())?["error"],
        "NoInputProfile"
    );
    let publish = cmd("Publish", json!({"profile":"brunch.synthetic/1"}), 0);
    assert_eq!(send(&mut h, &publish)?["status"], "committed");
    let set = h.projection("brunch", "set")?;
    assert_eq!(respond(&mut h, &key, doc.clone())?["error"], "UnboundLine");
    let both = apply(&mut h, &bind(2, V))?;
    assert_eq!(both[G]["id"], json!(guitar.operation_id));
    assert_ne!(both[G]["id"], both[V]["id"]);
    assert_eq!(both[G]["person"], both[V]["person"]);
    assert_eq!(
        both[G]["line"],
        json!({"id":G,"strip":1,"source":"Instrument","label":"Acoustic","device":"A","interface":"sim-A-4","channels":[1,2],"route":"desk","monitor":"meter","chain":"dry/1"})
    );
    let signed = respond(&mut h, &key, doc.clone())?;
    let body: Value = serde_json::from_str(signed["body"].as_str().unwrap())?;
    assert_eq!(body["lines"], json!([both[G]["line"], both[V]["line"]]));
    assert_eq!(body["setManifest"], set["published"]["manifest"]);
    assert_eq!(body["gigRevision"], 3);
    for word in [P, "name", "role", "email", "Kit Example", "Stagehand"] {
        assert!(!signed["body"].as_str().unwrap().contains(word));
    }
    let mut edit = bind(3, G);
    edit.payload["label"] = json!("Electric");
    let changed = apply(&mut h, &edit)?;
    assert_eq!(changed[G]["id"], both[G]["id"]);
    assert_eq!(changed[G]["line"]["label"], "Electric");
    let cleared = apply(&mut h, &change("ClearLine", 4, json!({"line":G})))?;
    assert_eq!(cleared, json!({V:both[V]}));
    assert_eq!(respond(&mut h, &key, doc)?["error"], "UnboundLine");
    let again = apply(&mut h, &bind(5, G))?;
    assert_ne!(again[G]["id"], both[G]["id"]);
    assert_eq!(again[G]["line"]["id"], both[G]["line"]["id"]);
    assert_eq!(h.projection("brunch", "set")?, set);
    Ok(())
}
pub(super) fn guard() -> Result<()> {
    let t = Scratch::new();
    let mut h = fixtures_with(&t.0, Access::Owner)?;
    apply(&mut h, &duo(0, P))?;
    apply(&mut h, &duo(1, Q))?;
    apply(&mut h, &bind(2, G))?;
    let s = h.projection("brunch", "gig")?;
    for (field, val, err) in [
        ("channel", json!(2), "ChannelOccupied"),
        ("channel", json!(0), "BadChannel"),
        ("width", json!(0), "BadChannel"),
        ("width", json!(3), "BadChannel"),
        ("device", json!("B"), "PlayerDevice"),
        ("device", json!("C"), "UnknownDevice"),
        ("person", json!(Q), "DeviceOccupied"),
        ("person", json!("p-045fb9"), "UnknownPerson"),
        ("role", json!("Guitarist"), "RoleMismatch"),
        ("role", json!("Backup Singer"), "RoleMismatch"),
        ("role", json!("Stagehand"), "RoleMismatch"),
        ("label", json!("kit@harbor.invalid"), "BadSchema"),
        ("monitor", json!("speakers"), "BadSchema"),
        ("route", json!("live"), "BadSchema"),
        ("line", json!("other"), "MissingLine"),
    ] {
        let mut c = bind(3, V);
        c.payload[field] = val;
        assert_eq!(h.predict("brunch", "gig", &c)?["error"], err, "{field}");
        assert_eq!(send(&mut h, &c)?["error"], err, "{field}");
    }
    let mut boundary = bind(3, V);
    boundary.payload["channel"] = json!(4);
    boundary.payload["width"] = json!(2);
    assert_eq!(send(&mut h, &boundary)?["error"], "BadChannel");
    let mut role = duo(3, P);
    role.payload["roles"] = json!(["Singer"]);
    assert_eq!(send(&mut h, &role)?["error"], "RoleInUse");
    assert_eq!(
        send(&mut h, &change("ClearLine", 3, json!({"line":V})))?["error"],
        "UnboundLine"
    );
    assert_eq!(count(&h, "work")?, 3);
    assert_eq!(s, h.projection("brunch", "gig")?);
    let mut other = bind(3, V);
    other.payload["person"] = json!(Q);
    other.payload["device"] = json!("B");
    other.payload["channel"] = json!(1);
    let result = apply(&mut h, &other)?;
    assert_eq!(result[V]["line"]["channels"], json!([1]));
    assert_eq!(result[V]["line"]["interface"], "sim-B-4");
    Ok(())
}
pub(super) fn replay() -> Result<()> {
    let t = Scratch::new();
    let mut h = fixtures_with(&t.0, Access::Owner)?;
    apply(&mut h, &duo(0, P))?;
    let guitar = bind(1, G);
    let old = bind(1, V);
    assert_eq!(h.predict("brunch", "gig", &old)?["status"], "tested");
    apply(&mut h, &guitar)?;
    assert_eq!(send(&mut h, &old)?["error"], "VersionConflict");
    let vocal = bind(2, V);
    apply(&mut h, &vocal)?;
    let s = h.projection("brunch", "gig")?;
    let saved = h.get_receipt("brunch", &vocal.operation_id.to_string())?;
    let clear = change("ClearLine", 3, json!({"line":V}));
    h.control("brunch", true, None)?;
    assert_eq!(
        h.submit("brunch", &clear, Lane::Interactive)?["status"],
        "accepted"
    );
    drop(h);
    let mut h = fixtures(&t.0)?;
    h.control("brunch", false, None)?;
    h.drain("brunch")?;
    assert_eq!(
        h.get_receipt("brunch", &clear.operation_id.to_string())?["error"],
        "PermissionDenied"
    );
    assert_eq!(send(&mut h, &bind(3, G))?["error"], "PermissionDenied");
    assert_eq!(
        respond(
            &mut h,
            &signing_key(&t.0)?,
            json!({"op":"soundcheck","scope":"brunch","target":"gig"})
        )?["error"],
        "PermissionDenied"
    );
    drop(h);
    let mut h = fixtures_with(&t.0, Access::Owner)?;
    assert_eq!(send(&mut h, &vocal)?, saved);
    let replay = h.replay("brunch", "gig", i64::MAX)?;
    assert_eq!(replay["effects"], 0);
    assert_eq!(replay["digest"], hash(&s));
    assert_eq!(replay["state"], s);
    assert_eq!(h.projection("brunch", "gig")?, s);
    assert_eq!(count(&h, "intents")?, 3);
    assert_eq!(count(&h, "events")?, 3);
    Ok(())
}
