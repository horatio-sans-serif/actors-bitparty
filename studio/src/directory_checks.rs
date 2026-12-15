use super::*;
const KIT: &str = "p-c73b1d";
fn gear(name: &str, payload: Value, rev: i64) -> Command {
    let mut c = cmd(name, payload, rev);
    c.target_actor_id = "gig".into();
    c
}
fn person(rev: i64) -> Command {
    gear(
        "SavePerson",
        json!({"id":KIT,"roles":[" manager ","Stage   Manager","OWNER"]}),
        rev,
    )
}
fn place(rev: i64, contact: Value) -> Command {
    gear(
        "SaveVenue",
        json!({"venue":"harbor","type":"Arena","contact":contact}),
        rev,
    )
}
fn remember(rev: i64) -> Command {
    gear(
        "RememberVenue",
        json!({"venue":"harbor","confirm":true}),
        rev,
    )
}
fn plan(rev: i64) -> Command {
    gear(
        "ScheduleGig",
        json!({"venue":"harbor","zone":"America/New_York","startMs":1800000000000i64,"finish":{"durationMinutes":90}}),
        rev,
    )
}
fn apply(h: &mut Host, c: &Command) -> Result<Value> {
    let before = h.projection("brunch", "gig")?;
    let test = h.predict("brunch", "gig", c)?;
    assert_eq!(test["effects"], 0, "{test}");
    assert_eq!(h.projection("brunch", "gig")?, before);
    let r = send(h, c)?;
    assert_eq!(r["status"], "committed", "{r}");
    assert_eq!(r["digest"], test["digest"]);
    assert_eq!(h.projection("brunch", "gig")?, test["state"]);
    Ok(test["state"].clone())
}
pub(super) fn roles() -> Result<()> {
    let temp = Scratch::new();
    let mut h = fixtures_with(&temp.0, Access::Owner)?;
    let catalog = directory::catalog(h.directory, &gig::initial());
    assert_eq!(catalog["roles"].as_array().unwrap().len(), 13);
    let s = apply(&mut h, &person(0))?;
    assert_eq!(
        s["directory"]["people"][KIT]["roles"],
        json!(["Manager", "Stage Manager", "OWNER"])
    );
    for (i, id) in ["p-36daf2", "p-045fb9"].iter().enumerate() {
        apply(
            &mut h,
            &gear(
                "SavePerson",
                json!({"id":id,"roles":catalog["roles"]}),
                i as i64 + 1,
            ),
        )?;
    }
    let s = h.projection("brunch", "gig")?;
    let people = &s["directory"]["people"];
    assert_eq!(people[KIT]["name"], people["p-36daf2"]["name"]);
    assert_ne!(people[KIT]["email"], people["p-36daf2"]["email"]);
    for field in ["email", "phone", "notes"] {
        assert!(people["p-045fb9"][field].is_null() && people[KIT][field].is_string());
    }
    for roles in [
        json!([]),
        json!([" "]),
        json!(["--"]),
        json!(["Tech", " tech "]),
        json!(["kit@example.invalid"]),
        json!(["Stage\nHand"]),
        json!(["a".repeat(41)]),
        json!(vec!["one"; 25]),
    ] {
        let mut c = person(3);
        c.payload["roles"] = roles;
        assert_eq!(send(&mut h, &c)?["error"], "BadRole");
    }
    for (field, value, error) in [
        ("id", "fake", "UnknownPerson"),
        ("email", "fake", "BadSchema"),
        ("permission", "owner", "BadSchema"),
    ] {
        let mut c = person(3);
        c.payload[field] = json!(value);
        assert_eq!(send(&mut h, &c)?["error"], error);
    }
    assert_eq!(
        count(&h, "work")?,
        3,
        "invalid person fields must not enter the journal"
    );
    assert_eq!(h.projection("brunch", "gig")?, s);
    Ok(())
}
pub(super) fn venue() -> Result<()> {
    let temp = Scratch::new();
    let mut h = fixtures_with(&temp.0, Access::Owner)?;
    let scheduled = apply(&mut h, &plan(0))?;
    assert!(scheduled.get("directory").is_none());
    assert_eq!(
        send(&mut h, &place(1, json!(KIT)))?["error"],
        "UnknownPerson"
    );
    apply(&mut h, &person(1))?;
    for (field, v, code) in [
        ("venue", "fake", "UnknownVenue"),
        ("venue", "cedar", "WrongVenue"),
        ("type", "unknown", "BadVenueType"),
        ("contact", "other", "UnknownPerson"),
        ("zone", "UTC", "BadSchema"),
    ] {
        let mut c = place(2, json!(KIT));
        c.payload[field] = json!(v);
        assert_eq!(send(&mut h, &c)?["error"], code);
    }
    let mut c = place(2, Value::Null);
    c.payload.as_object_mut().unwrap().remove("contact");
    assert_eq!(send(&mut h, &c)?["error"], "BadSchema");
    for (i, kind) in ["Friend’s House", "Bar", "Backyard Party", "Other", "Arena"]
        .iter()
        .enumerate()
    {
        let mut c = place(i as i64 + 2, json!(KIT));
        c.payload["type"] = json!(kind);
        let state = apply(&mut h, &c)?;
        assert_eq!(state["venues"][0]["type"], *kind);
        assert_eq!(state["venues"][0]["contact"], KIT);
    }
    let clear = apply(&mut h, &place(7, Value::Null))?;
    assert_eq!(clear["schedule"], scheduled["schedule"]);
    assert_eq!(
        clear["venues"][0],
        json!({"id":"harbor","name":"Harbor Hall","contact":null,"type":"Arena","zone":"America/New_York","hours":"09:00–22:00","website":"https://harbor.invalid","address":"10 Example Pier","notes":"Load in at the east door."})
    );
    assert_eq!(clear["directory"]["people"][KIT]["id"], KIT);
    assert_eq!(clear["directory"]["history"], json!([]));
    Ok(())
}
pub(super) fn scope() -> Result<()> {
    let temp = Scratch::new();
    let key = signing_key(&temp.0)?;
    let mut h = fixtures(&temp.0)?;
    for action in ["send", "test", "assert"] {
        let request = json!({"op":action,"target":"gig","scope":"brunch","directoryOwner":true,"command":person(0)});
        assert_eq!(respond(&mut h, &key, request)?["error"], "PermissionDenied");
    }
    drop(h);
    let mut h = fixtures_with(&temp.0, Access::Owner)?;
    apply(&mut h, &plan(0))?;
    apply(&mut h, &person(1))?;
    let s = apply(&mut h, &place(2, json!(KIT)))?;
    let request = remember(3);
    assert_eq!(
        h.predict("brunch", "gig", &request)?["error"],
        "PermissionDenied"
    );
    assert_eq!(send(&mut h, &request)?["error"], "PermissionDenied");
    drop(h);
    let mut h = fixtures_with(&temp.0, Access::Retain)?;
    h.control("brunch", true, None)?;
    assert_eq!(
        h.submit("brunch", &request, Lane::Interactive)?["status"],
        "accepted"
    );
    drop(h);
    let mut h = fixtures_with(&temp.0, Access::Owner)?;
    h.control("brunch", false, None)?;
    h.drain("brunch")?;
    assert_eq!(
        h.get_receipt("brunch", &request.operation_id.to_string())?["error"],
        "PermissionDenied"
    );
    assert_eq!(h.projection("brunch", "gig")?, s);
    drop(h);
    let mut h = fixtures(&temp.0)?;
    for op in ["state", "replay", "compare", "control", "send", "test"] {
        let r = respond(
            &mut h,
            &key,
            json!({"op":op,"scope":"brunch","target":"gig","command":plan(3)}),
        )?;
        assert_eq!(r["error"], "PermissionDenied");
        assert!(r.get("state").is_none());
    }
    Ok(())
}
pub(super) fn history() -> Result<()> {
    let temp = Scratch::new();
    let mut h = fixtures_with(&temp.0, Access::Retain)?;
    let original = h.projection("brunch", "set")?;
    apply(&mut h, &plan(0))?;
    assert_eq!(send(&mut h, &remember(1))?["error"], "VenueIncomplete");
    apply(&mut h, &person(1))?;
    let s = apply(&mut h, &place(2, json!(KIT)))?;
    let mut refused = remember(3);
    refused.payload["confirm"] = json!(false);
    assert_eq!(send(&mut h, &refused)?["error"], "ConfirmationRequired");
    let stale = remember(3);
    assert_eq!(h.predict("brunch", "gig", &stale)?["status"], "tested");
    let keep = remember(3);
    let held = apply(&mut h, &keep)?;
    let copy = &held["directory"]["history"][0];
    assert_eq!(
        *copy,
        json!({"venue":s["venues"][0],"contact":s["directory"]["people"][KIT],"id":keep.operation_id,"schedule":s["schedule"],"revision":3})
    );
    let cursor = h.view("brunch", "gig", 0)?["cursor"].as_i64().unwrap();
    assert_eq!(send(&mut h, &stale)?["error"], "VersionConflict");
    let mut change = person(4);
    change.payload["roles"] = json!(["Singer"]);
    apply(&mut h, &change)?;
    apply(&mut h, &place(5, Value::Null))?;
    let second = apply(&mut h, &remember(6))?;
    assert!(second["directory"]["history"][1]["contact"].is_null());
    let mut moved = plan(7);
    moved.payload["venue"] = json!("cedar");
    moved.payload["zone"] = json!("America/Los_Angeles");
    let now = apply(&mut h, &moved)?;
    assert_eq!(send(&mut h, &keep)?["digest"], hash(&held));
    assert_eq!(now["directory"]["history"][0], *copy);
    drop(h);
    let mut h = fixtures_with(&temp.0, Access::Owner)?;
    for (v, t) in [(&held, cursor), (&now, i64::MAX)] {
        let r = h.replay("brunch", "gig", t)?;
        assert_eq!(r["digest"], hash(v));
        assert_eq!(r["state"], *v);
        assert_eq!(r["effects"], 0);
    }
    assert_eq!(h.projection("brunch", "gig")?, now);
    assert_eq!(h.projection("brunch", "set")?, original);
    assert_eq!(count(&h, "events")?, 8);
    Ok(())
}
