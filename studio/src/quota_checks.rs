//! A pending command moves into the feed in the same transaction as commit.
use super::*;
use host::feed::LocalFeed;
use rusqlite::Connection;

fn room(rev: i64) -> Command {
    let mut c = cmd("SetTarget", json!({"degrees":15+rev%14}), rev);
    c.scope_id = "home".into();
    c.target_actor_id = "room".into();
    c.exchange_id = "home.exchange".into();
    c
}
fn accept(h: &mut Host, c: &Command, lane: Lane) -> Result<Value> {
    let r = h.submit(&c.scope_id, c, lane)?;
    assert_eq!(r["status"], "accepted", "{r}");
    Ok(r)
}
fn refuse(h: &mut Host, c: &Command, lane: Lane) -> Result<()> {
    let op = c.operation_id.to_string();
    let before = h.db.total_changes();
    let r = h.submit(&c.scope_id, c, lane)?;
    assert_eq!(r["error"], "QueueFull", "{r}");
    assert_eq!(r["status"], "rejected");
    assert_eq!(r["operation_id"], op);
    assert!(h.get_receipt(&c.scope_id, &op)?.is_null());
    assert_eq!(h.db.total_changes(), before + 1); // only the required audit
    assert_eq!(
        h.db.query_row(
            "SELECT code FROM audit WHERE scope=? AND op=? ORDER BY seq DESC LIMIT 1",
            [&c.scope_id, &op],
            |r| r.get::<_, String>(0)
        )?,
        "QueueFull"
    );
    Ok(())
}
fn summary(h: &Host) -> Result<Value> {
    Ok(h.view("home", "room", 0)?["queue"].clone())
}

pub fn messages() -> Result<()> {
    let d = Scratch::new();
    let mut h = fixtures(&d.0)?;
    let mut f = LocalFeed::open(&mut h, &d.0)?;
    h.clock.test_now_ms = Some(2_000_000);
    let lock = Connection::open(d.0.join("local-changes.sqlite"))?;
    lock.execute_batch("BEGIN IMMEDIATE")?;
    let first = room(0);
    for i in 0..999 {
        let c = if i == 0 { first.clone() } else { room(i) };
        accept(&mut h, &c, Lane::Interactive)?;
        h.drain("home")?;
        if i == 0 {
            assert!(!f.pass(&mut h)?);
        }
    }
    let due = h.view("home", "room", 0)?["deliveryDelay"]["dueMs"]
        .as_i64()
        .unwrap();
    let original = h.get_receipt("home", &first.operation_id.to_string())?;
    let last = room(999);
    let accepted = accept(&mut h, &last, Lane::Background)?;
    let next = room(1000);
    refuse(&mut h, &next, Lane::Interactive)?;
    assert_eq!(h.submit("home", &first, Lane::Interactive)?, original);
    assert_eq!(h.submit("home", &last, Lane::Interactive)?, accepted);
    let mut conflict = first.clone();
    conflict.payload["degrees"] = json!(29);
    assert_eq!(
        h.submit("home", &conflict, Lane::Interactive)?["error"],
        "OperationConflict"
    );
    assert_eq!(summary(&h)?["unconfirmed"], 999);
    h.drain("home")?;
    refuse(&mut h, &next, Lane::Background)?;
    let full = summary(&h)?;
    assert_eq!(full["unconfirmed"], 1000);
    assert_eq!(full["ordinaryFull"], true);
    assert_eq!(count(&h, "events")?, 1000);
    assert_eq!(count(&h, "feed_outbox")?, 1000);
    assert_eq!(count(&h, "trace")?, 5000);
    assert_eq!(count(&h, "actor_snapshots")?, 1);
    assert_eq!(h.replay("home", "room", i64::MAX)?["effects"], 0);
    drop((f, h, lock));
    let mut h = fixtures(&d.0)?;
    h.clock.test_now_ms = Some(due - 1);
    let mut f = LocalFeed::open(&mut h, &d.0)?;
    assert_eq!(summary(&h)?, full);
    assert!(!f.pass(&mut h)?);
    refuse(&mut h, &next, Lane::Interactive)?;
    h.clock.test_now_ms = Some(due);
    assert!(f.pass(&mut h)?);
    assert_eq!(summary(&h)?["ordinaryFull"], false);
    accept(&mut h, &next, Lane::Interactive)?;
    h.drain("home")?;
    assert_eq!(
        h.get_receipt("home", &next.operation_id.to_string())?["revision"],
        1001
    );
    assert_eq!(summary(&h)?["unconfirmed"], 1000);
    assert_eq!(
        h.get_receipt("home", &first.operation_id.to_string())?,
        original
    );
    println!(
        "999 waiting plus 1 admitted. Snapshot, replay and restart held all 1000. One confirmation admitted revision 1001. {full}"
    );
    Ok(())
}

fn sized(id: Uuid, charge: usize) -> Command {
    let mut c = room(1);
    c.operation_id = id;
    c.payload = json!({"data":"é"});
    let size = serde_json::to_vec(&c).unwrap().len();
    c.payload["data"] = json!(format!("é{}", "x".repeat(charge - 1024 - size)));
    assert_eq!(serde_json::to_vec(&c).unwrap().len() + 1024, charge);
    c
}
pub fn bytes() -> Result<()> {
    let d = Scratch::new();
    let mut h = fixtures(&d.0)?;
    // This older paused work keeps the original admission contract.
    let prior = room(0);
    accept(&mut h, &prior, Lane::Background)?;
    let _f = LocalFeed::open(&mut h, &d.0)?;
    h.drain("home")?;
    assert_eq!(count(&h, "feed_outbox")?, 0);
    accept(&mut h, &room(1), Lane::Interactive)?;
    h.drain("home")?;
    let actual: String =
        h.db.query_row("SELECT body FROM feed_outbox", [], |r| r.get(0))?;
    for _ in 0..59 {
        accept(&mut h, &sized(Uuid::new_v4(), 262144), Lane::Background)?;
    }
    let id = Uuid::new_v4();
    let remaining = 262144 - actual.len();
    refuse(&mut h, &sized(id, remaining + 1), Lane::Interactive)?;
    accept(&mut h, &sized(id, remaining), Lane::Interactive)?;
    assert_eq!(summary(&h)?["reservedBytes"], 15 * 1024 * 1024);
    refuse(&mut h, &room(2), Lane::Background)?;
    for _ in 0..3 {
        accept(&mut h, &sized(Uuid::new_v4(), 262144), Lane::Stage)?;
    }
    accept(&mut h, &sized(Uuid::new_v4(), 196608), Lane::Stage)?;
    refuse(&mut h, &room(2), Lane::Stage)?;
    accept(&mut h, &sized(Uuid::new_v4(), 65536), Lane::Emergency)?;
    refuse(&mut h, &room(2), Lane::Emergency)?;
    let q = summary(&h)?;
    assert_eq!(q["reservedBytes"], 16 * 1024 * 1024);
    println!(
        "One notice of {} bytes and 65 pending envelopes. Exact boundaries 15728640, 16711680, 16777216. {q}",
        actual.len()
    );
    Ok(())
}

pub fn reserve() -> Result<()> {
    let d = Scratch::new();
    let mut h = fixtures(&d.0)?;
    let mut f = LocalFeed::open(&mut h, &d.0)?;
    let first = room(0);
    accept(&mut h, &first, Lane::Interactive)?;
    h.drain("home")?;
    h.db.execute_batch("CREATE TEMP TRIGGER no_reply BEFORE UPDATE ON feed_outbox WHEN NEW.state='confirmed' AND NEW.scope='home' AND NEW.target='room' BEGIN SELECT RAISE(ABORT,'lost');END;")?;
    assert!(f.advance(&mut h, "home", "room", None).is_err());
    let reader = Connection::open(d.0.join("local-changes.sqlite"))?;
    let receipt = || {
        reader.query_row(
            "SELECT receipt FROM received WHERE scope='home' AND actor='room'",
            [],
            |r| r.get::<_, String>(0),
        )
    };
    let id = receipt()?;
    assert_eq!(
        h.view("home", "room", 0)?["uncertainDelivery"],
        first.operation_id.to_string()
    );
    // Another actor in this scope and the same ID in a different scope can progress.
    h.install(
        "home",
        "attic",
        "thermostat/1",
        thermostat::initial(),
        thermostat::reduce,
    )?;
    h.install(
        "other",
        "room",
        "thermostat/1",
        thermostat::initial(),
        thermostat::reduce,
    )?;
    for _ in 1..1000 {
        accept(&mut h, &room(1), Lane::Interactive)?;
    }
    refuse(&mut h, &room(1), Lane::Interactive)?;
    for _ in 1000..1016 {
        accept(&mut h, &room(1), Lane::Stage)?;
    }
    refuse(&mut h, &room(1), Lane::Stage)?;
    for _ in 1016..1024 {
        accept(&mut h, &room(1), Lane::Emergency)?;
    }
    let next = room(1);
    refuse(&mut h, &next, Lane::Emergency)?;
    // Hold just the saturated actor's admitted commands at a dependency.
    h.db.execute_batch("INSERT INTO waits SELECT scope,op,'held',9223372036854775807 FROM work WHERE scope='home' AND target='room' AND phase<4")?;
    let mut attic = room(0);
    attic.target_actor_id = "attic".into();
    accept(&mut h, &attic, Lane::Interactive)?;
    h.drain("home")?;
    assert!(f.advance(&mut h, "home", "attic", None)?);
    let mut other = first.clone();
    other.scope_id = "other".into();
    other.exchange_id = "other.exchange".into();
    accept(&mut h, &other, Lane::Interactive)?;
    h.drain("other")?;
    assert!(f.advance(&mut h, "other", "room", None)?);
    // Preserve the full paused domain through restart. Do not run its pending edits.
    h.control("home", true, None)?;
    let before = summary(&h)?;
    drop((f, h));
    let mut h = fixtures(&d.0)?;
    let mut f = LocalFeed::open(&mut h, &d.0)?;
    assert_eq!(summary(&h)?, before);
    refuse(&mut h, &next, Lane::Emergency)?;
    h.control("home", false, None)?;
    assert!(f.advance(&mut h, "home", "room", None)?);
    assert_eq!(receipt()?, id);
    assert_eq!(
        h.db.query_row(
            "SELECT receipt FROM feed_outbox WHERE scope='home' AND target='room'",
            [],
            |r| r.get::<_, String>(0)
        )?,
        id
    );
    accept(&mut h, &next, Lane::Emergency)?;
    refuse(&mut h, &room(1), Lane::Emergency)?;
    assert_eq!(
        reader.query_row("SELECT count(*) FROM received", [], |r| r.get::<_, i64>(0))?,
        3
    );
    println!(
        "Held one unknown across restart. Ceilings 1000 / 1016 / 1024. Two other confirmations across two scopes. Recovered {id} once. {before}"
    );
    Ok(())
}

pub fn notice() -> Result<()> {
    let d = Scratch::new();
    let mut h = fixtures(&d.0)?;
    let mut f = LocalFeed::open(&mut h, &d.0)?;
    h.install("home", "wide", "wide/1", json!({}), |_, _, _| {
        Ok(json!({("έ".repeat(8192)):true}))
    })?;
    let mut c = room(0);
    c.target_actor_id = "wide".into();
    accept(&mut h, &c, Lane::Interactive)?;
    let size = serde_json::to_vec(&c)?.len() + 1024;
    h.drain("home")?;
    let raw: String =
        h.db.query_row("SELECT body FROM feed_outbox", [], |r| r.get(0))?;
    assert!(raw.len() <= size);
    let msg: Value = serde_json::from_str(&raw)?;
    assert_eq!(msg["changed"], json!(["$"]));
    assert!(msg.get("state").is_none());
    assert!(f.pass(&mut h)?);
    assert!(!f.pass(&mut h)?);
    let replay = h.replay("home", "wide", i64::MAX)?;
    assert_eq!(replay["state"], h.projection("home", "wide")?);
    assert_eq!(replay["effects"], 0);
    println!(
        "16384-byte field name. Whole-state notification {} bytes within {size}.",
        raw.len()
    );
    Ok(())
}

pub fn stage() -> Result<()> {
    let d = Scratch::new();
    let mut h = fixtures(&d.0)?;
    let mut f = LocalFeed::open(&mut h, &d.0)?;
    let key = SigningKey::from_bytes(&[3u8; 32]);
    let publish = cmd("Publish", json!({}), 0);
    assert_eq!(send(&mut h, &publish)?["status"], "committed");
    assert!(f.pass(&mut h)?);
    let s = h.projection("brunch", "set")?;
    let pinned = &s["published"];
    let cue = cmd(
        "Cue",
        json!({"slot":"slot-glass","manifest":pinned["manifest"],
        "preview":pinned["body"]["revision"],"sequence":s["show_seq"]}),
        1,
    );
    for _ in 0..1000 {
        let mut c = edit();
        c.expected_revision = 1;
        accept(&mut h, &c, Lane::Interactive)?;
    }
    h.db.execute_batch(
        "INSERT INTO waits SELECT scope,op,'held',9223372036854775807 FROM work WHERE phase<4",
    )?;
    let post = |h: &mut Host, c: &Command| {
        respond(
            h,
            &key,
            json!({"op":"send","scope":"brunch","target":"set","command":c}),
        )
    };
    let invalid = cmd("Cue", json!({"slot":"slot-glass"}), 1);
    assert_eq!(post(&mut h, &invalid)?["error"], "QueueFull");
    assert!(
        h.get_receipt("brunch", &invalid.operation_id.to_string())?
            .is_null()
    );
    let saved = post(&mut h, &cue)?;
    assert_eq!(saved["status"], "committed");
    assert_eq!(post(&mut h, &cue)?, saved);
    let mut stale = cue.clone();
    stale.operation_id = Uuid::new_v4();
    stale.expected_revision = 2;
    assert_eq!(post(&mut h, &stale)?["error"], "VersionConflict");
    let after = h.view("brunch", "set", 0)?;
    assert_eq!(after["revision"], 2);
    assert_eq!(after["pending"], 1000);
    assert_eq!(after["queue"]["unconfirmed"], 1);
    assert_eq!(after["state"]["active"]["slot"]["id"], "slot-glass");
    assert_eq!(after["state"]["active"]["manifest"], pinned["manifest"]);
    assert_eq!(after["state"]["show_seq"], 1);
    assert!(f.pass(&mut h)?);
    assert!(!f.pass(&mut h)?);
    println!(
        "1000 waiting edits. One pinned slot-glass cue advanced. Rejected malformed and stale cues. Duplicate matched."
    );
    Ok(())
}
