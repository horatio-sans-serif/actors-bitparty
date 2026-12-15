use super::*;

const T: i64 = 1_800_000_000_000;
const M: i64 = 60_000;
fn plan_at(rev: i64, finish: Value) -> Command {
    let mut c = cmd(
        "ScheduleGig",
        json!({"venue":"harbor","zone":"America/New_York","startMs":T,"finish":finish}),
        rev,
    );
    c.target_actor_id = "gig".into();
    c
}
fn actual(rev: i64, start: Value, end: Value) -> Command {
    let mut c = cmd("RecordGigTimes", json!({"startMs":start,"endMs":end}), rev);
    c.target_actor_id = "gig".into();
    c
}
fn commit(h: &mut Host, c: &Command) -> Result<Value> {
    let old = h.projection("brunch", "gig")?;
    let predicted = h.predict("brunch", "gig", c)?;
    assert_eq!(predicted["effects"], 0, "{predicted}");
    assert_eq!(h.projection("brunch", "gig")?, old);
    let r = send(h, c)?;
    assert_eq!(r["status"], "committed", "{r}");
    assert_eq!(r["digest"], predicted["digest"]);
    let applied = h.projection("brunch", "gig")?;
    assert_eq!(applied, predicted["state"]);
    Ok(applied)
}
pub(super) fn plan() -> Result<()> {
    let temp = Scratch::new();
    let mut h = fixtures(&temp.0)?;
    let set = h.projection("brunch", "set")?;
    let first = commit(&mut h, &plan_at(0, json!({"durationMinutes":90})))?;
    assert_eq!(first["schedule"]["endMs"], T + 90 * M);
    let actuals = actual(1, json!(T - 5 * M), json!(T + 85 * M));
    let observed = commit(&mut h, &actuals)?;
    assert_eq!(observed["actual"], actuals.payload);
    assert_eq!(observed["schedule"], first["schedule"]);
    let mut moved = plan_at(2, json!({"endMs":T+190*M}));
    moved.payload["startMs"] = json!(T + 60 * M);
    moved.payload["venue"] = json!("patan");
    moved.payload["zone"] = json!("Asia/Kathmandu");
    let edited = commit(&mut h, &moved)?;
    assert_eq!(edited["schedule"]["durationMinutes"], 130);
    assert_eq!(edited["schedule"]["zone"], "Asia/Kathmandu");
    assert_eq!(edited["actual"], observed["actual"]);
    let clear = commit(&mut h, &actual(3, Value::Null, Value::Null))?;
    assert_eq!(clear["schedule"], edited["schedule"]);
    assert_eq!(clear["actual"], json!({"startMs":null,"endMs":null}));
    assert_eq!(h.projection("brunch", "set")?, set);
    Ok(())
}
pub(super) fn guard() -> Result<()> {
    let temp = Scratch::new();
    let mut h = fixtures(&temp.0)?;
    let key = signing_key(&temp.0)?;
    let first = plan_at(0, json!({"durationMinutes":90}));
    for (scope, target, error) in [
        ("home", "gig", "NoRoute"),
        ("brunch", "set", "PermissionDenied"),
    ] {
        let denied = respond(
            &mut h,
            &key,
            json!({"op":"send","scope":scope,"target":target,"command":first}),
        )?;
        assert_eq!(denied["error"], error);
    }
    let state = commit(&mut h, &first)?;
    for (field, v, code) in [
        ("venue", json!("other"), "UnknownVenue"),
        ("zone", json!("UTC"), "VenueZone"),
        ("startMs", json!(T + 1), "BadInstant"),
        ("startMs", json!(i64::MAX), "BadInstant"),
        ("finish", json!({"durationMinutes":0}), "BadDuration"),
        ("finish", json!({"durationMinutes":-1}), "BadDuration"),
        ("finish", json!({"durationMinutes":i64::MAX}), "BadDuration"),
        ("finish", json!({"durationMinutes":1.25}), "BadSchema"),
        (
            "finish",
            json!({"endMs":T,"durationMinutes":45}),
            "BadSchema",
        ),
        ("finish", json!({"endMs":T}), "EndBeforeStart"),
        ("finish", json!({"endMs":T-M}), "EndBeforeStart"),
        ("finish", json!({"endMs":T+1}), "BadInstant"),
        ("contact", json!("not allowed"), "BadSchema"),
    ] {
        let mut c = plan_at(1, json!({"durationMinutes":90}));
        c.payload[field] = v;
        assert_eq!(send(&mut h, &c)?["error"], code, "{field} {c:?}");
    }
    assert_eq!(
        send(&mut h, &actual(1, json!(T), json!(T - M)))?["error"],
        "EndBeforeStart"
    );
    let mut partial = actual(1, Value::Null, Value::Null);
    partial.payload = json!({"endMs":null});
    assert_eq!(send(&mut h, &partial)?["error"], "BadSchema");
    assert_eq!(h.projection("brunch", "gig")?, state);
    assert_eq!(count(&h, "events")?, 1);
    Ok(())
}
pub(super) fn replay() -> Result<()> {
    let temp = Scratch::new();
    let mut h = fixtures(&temp.0)?;
    let first = plan_at(0, json!({"durationMinutes":60}));
    let planned = commit(&mut h, &first)?;
    let cursor = h.view("brunch", "gig", 0)?["cursor"].as_i64().unwrap();
    let old = send(&mut h, &first)?;
    let end = actual(1, Value::Null, json!(T + 35 * M));
    let state = commit(&mut h, &end)?;
    assert_eq!(state["actual"]["endMs"], T + 35 * M);
    assert_eq!(
        send(&mut h, &plan_at(1, json!({"endMs":T+30*M})))?["error"],
        "VersionConflict"
    );
    drop(h);
    let mut h = fixtures(&temp.0)?;
    assert_eq!(send(&mut h, &first)?, old);
    assert_eq!(h.projection("brunch", "gig")?, state);
    for (at, expected) in [(cursor, planned), (i64::MAX, state)] {
        let p = h.replay("brunch", "gig", at)?;
        assert_eq!(p["digest"], hash(&expected));
        assert_eq!(p["effects"], 0);
        assert_eq!(p["state"], expected);
    }
    assert_eq!(count(&h, "events")?, 2);
    assert_eq!(count(&h, "intents")?, 2);
    Ok(())
}
