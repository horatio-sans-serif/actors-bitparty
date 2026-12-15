use super::*;
use host::feed::LocalFeed;
use rusqlite::{Connection, params};

fn connected(d: &Scratch) -> Result<(Host, LocalFeed)> {
    let mut h = fixtures(&d.0)?;
    let f = LocalFeed::open(&mut h, &d.0)?;
    Ok((h, f))
}
fn independent(d: &Scratch) -> Result<Connection> {
    Ok(Connection::open_with_flags(
        d.0.join("local-changes.sqlite"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
    )?)
}
fn totals(d: &Scratch, scope: &str) -> Result<(i64, i64)> {
    Ok(independent(d)?.query_row(
        "SELECT coalesce((SELECT sum(total) FROM counters WHERE scope=?1),0),
         (SELECT count(*) FROM received WHERE scope=?1)",
        [scope],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?)
}
fn change(h: &Host, c: &Command) -> Result<Value> {
    let id = c.operation_id.to_string();
    let v = h.view(&c.scope_id, &c.target_actor_id, 0)?;
    Ok(v["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["step"] == "committed" && e["operation_id"] == id)
        .map(|e| e["delivery"].clone())
        .unwrap_or_default())
}
fn assert_once(d: &Scratch, h: &Host, c: &Command) -> Result<String> {
    let s = change(h, c)?;
    let (body, id): (String, String) = independent(d)?.query_row(
        "SELECT body,receipt FROM received WHERE scope=? AND op=?",
        params![c.scope_id, c.operation_id.to_string()],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let body: Value = serde_json::from_str(&body)?;
    assert_eq!(s["state"], "confirmed");
    assert_eq!(s["receipt"], id);
    assert_eq!(body["operation"], c.operation_id.to_string());
    assert_eq!(body["actor"], c.target_actor_id);
    assert_eq!(body["scope"], c.scope_id);
    assert_eq!(body["revision"], c.expected_revision + 1);
    assert_eq!(body["ordinal"], s["ordinal"]);
    assert_eq!(body["changed"], s["changed"]);
    assert_eq!(body["schema"], "ActorChanged/1");
    assert!(body.get("payload").is_none() && body.get("state").is_none());
    assert_eq!(totals(d, &c.scope_id)?, (1, 1));
    Ok(id)
}
pub fn commit() -> Result<()> {
    let d = Scratch::new();
    let (mut h, mut f) = connected(&d)?;
    let c = edit();
    h.db.execute_batch("CREATE TEMP TRIGGER fail_delivery BEFORE INSERT ON feed_outbox BEGIN SELECT raise(ABORT,'interrupt'); END;")?;
    h.submit("brunch", &c, Lane::Interactive)?;
    for _ in 0..3 {
        assert!(h.step("brunch", false)?)
    }
    assert!(h.step("brunch", false).is_err());
    assert_eq!(
        h.get_receipt("brunch", &c.operation_id.to_string())?["phase"],
        "target.inbox"
    );
    assert_eq!(h.projection("brunch", "set")?, band::initial());
    assert!(!f.pass(&mut h)?);
    for table in ["intents", "events", "draft_base", "feed_outbox"] {
        assert_eq!(count(&h, table)?, 0)
    }
    h.db.execute_batch("DROP TRIGGER fail_delivery")?;
    h.drain("brunch")?;
    let before = h.get_receipt("brunch", &c.operation_id.to_string())?;
    assert_eq!(change(&h, &c)?["state"], "queued");
    assert_eq!(change(&h, &c)?["changed"], json!(["rows", "slots"]));
    assert_eq!(totals(&d, "brunch")?, (0, 0));
    assert!(f.advance(&mut h, "brunch", "set", None)?);
    let id = assert_once(&d, &h, &c)?;
    assert_eq!(send(&mut h, &c)?, before);
    assert_eq!(send(&mut h, &edit())?["error"], "VersionConflict");
    assert!(!f.pass(&mut h)?);
    assert_eq!(count(&h, "feed_outbox")?, 1);
    assert_eq!(assert_once(&d, &h, &c)?, id);
    println!(
        "Rollback kept the final hop. One change, two field names, one independent increment and receipt {id}."
    );
    Ok(())
}

pub fn replay() -> Result<()> {
    let d = Scratch::new();
    let mut h = fixtures(&d.0)?;
    let original = edit();
    send(&mut h, &original)?;
    let second = cmd("SetTempo", json!({"slot":"slot-glass","bpm":93}), 1);
    h.control("brunch", true, None)?;
    send(&mut h, &second)?;
    let mut f = LocalFeed::open(&mut h, &d.0)?;
    h.control("brunch", false, None)?;
    h.drain("brunch")?;
    assert_eq!(count(&h, "feed_outbox")?, 0);
    assert!(!f.pass(&mut h)?);
    let third = cmd("SetTempo", json!({"slot":"slot-glass","bpm":94}), 2);
    let receipt = send(&mut h, &third)?;
    let event = h.view("brunch", "set", 0)?["trace"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    let pos = event["cursor"].as_i64().unwrap();
    let pin = event["pin"].as_str().unwrap();
    let changes = h.db.total_changes();
    let next = cmd("SetTempo", json!({"slot":"slot-glass","bpm":95}), 3);
    assert_eq!(h.predict("brunch", "set", &next)?["effects"], 0);
    assert_eq!(h.replay("brunch", "set", pos)?["digest"], receipt["digest"]);
    assert_eq!(h.compare("brunch", "set", pos, pin)?["effects"], 0);
    assert_eq!(h.db.total_changes(), changes);
    assert_eq!(totals(&d, "brunch")?, (0, 0));
    assert!(f.pass(&mut h)?);
    let ack = assert_once(&d, &h, &third)?;
    assert_eq!(change(&h, &third)?["ordinal"], 1);
    assert_eq!(h.compare("brunch", "set", pos, pin)?["effects"], 0);
    drop((h, f));
    let (mut h, mut f) = connected(&d)?;
    assert!(!f.pass(&mut h)?);
    assert_eq!(send(&mut h, &third)?, receipt);
    assert_eq!(assert_once(&d, &h, &third)?, ack);
    println!(
        "Skipped an old commit and an old pending admission. r3 was delivery 1. Pins stable during acknowledgement and replay."
    );
    Ok(())
}

pub fn order() -> Result<()> {
    let d = Scratch::new();
    let (mut h, mut f) = connected(&d)?;
    let c = edit();
    let second = cmd("SetTempo", json!({"slot":"slot-glass","bpm":93}), 1);
    send(&mut h, &c)?;
    send(&mut h, &second)?;
    let mut room = cmd("SetTarget", json!({"degrees":19}), 0);
    room.scope_id = "home".into();
    room.target_actor_id = "room".into();
    room.exchange_id = "home.exchange".into();
    room.operation_id = c.operation_id;
    h.submit("home", &room, Lane::Interactive)?;
    h.drain("home")?;
    h.control("brunch", true, None)?;
    assert!(f.pass(&mut h)?);
    let home = assert_once(&d, &h, &room)?;
    assert_eq!(totals(&d, "brunch")?, (0, 0));
    h.control("brunch", false, None)?;
    // A failure inside the recipient transaction follows the durable claim.
    let db = independent(&d)?;
    db.execute_batch("CREATE TRIGGER stop_accept BEFORE INSERT ON received BEGIN SELECT raise(ABORT,'interrupt'); END;")?;
    assert!(f.advance(&mut h, "brunch", "set", None).is_err());
    db.execute_batch("DROP TRIGGER stop_accept")?;
    assert_eq!(change(&h, &c)?["state"], "unknown");
    assert_eq!(change(&h, &second)?["state"], "queued");
    assert!(!f.pass(&mut h)?);
    assert!(
        f.advance(&mut h, "brunch", "set", Some(second.operation_id))
            .is_err()
    );
    assert!(f.advance(&mut h, "brunch", "set", Some(c.operation_id))?);
    let first = assert_once(&d, &h, &c)?;
    assert_ne!(home, first);
    let backup = d.0.join("earlier.sqlite");
    h.db.execute("VACUUM INTO ?", [backup.to_str().unwrap()])?;
    assert!(f.pass(&mut h)?);
    let confirmed = change(&h, &second)?;
    assert_eq!(confirmed["ordinal"], 2);
    assert_eq!(totals(&d, "brunch")?, (2, 2));
    drop((h, f));
    // Restore the sender only. Retain the later authoritative receiver.
    fs::copy(backup, d.0.join("studio.sqlite"))?;
    let (mut h, mut f) = connected(&d)?;
    assert_eq!(change(&h, &second)?["state"], "queued");
    assert!(f.pass(&mut h)?);
    assert_eq!(change(&h, &second)?, confirmed);
    let attempts: i64 = h.db.query_row(
        "SELECT attempts FROM feed_outbox WHERE ordinal=2",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(attempts, 0);
    assert_eq!(totals(&d, "brunch")?, (2, 2));
    assert_eq!(assert_once(&d, &h, &room)?, home);
    println!(
        "Two scopes reused one operation ID. Pause and held head preserved order. Restored sender recovered receipt 2 with no new call."
    );
    Ok(())
}
pub fn guard() -> Result<()> {
    let d = Scratch::new();
    let (mut h, mut f) = connected(&d)?;
    let c = edit();
    send(&mut h, &c)?;
    let foreign = Scratch::new();
    let (_other, mut wrong) = connected(&foreign)?;
    assert!(wrong.advance(&mut h, "brunch", "set", None).is_err());
    let damage = [
        "UPDATE feed_outbox SET body='{}'",
        "UPDATE feed_outbox SET ordinal=2",
        "UPDATE feed_outbox SET digest='bad'",
        "UPDATE feed_binding SET recipient='bad'",
        "UPDATE actors SET epoch=4 WHERE id='set'",
        "UPDATE actors SET graph=4 WHERE id='set'",
        "UPDATE intents SET message='{}'",
        "UPDATE work SET input='{}'",
        "UPDATE events SET digest='bad'",
        "UPDATE trace SET action='Other' WHERE step='committed'",
    ];
    for sql in damage {
        h.db.execute_batch("SAVEPOINT fault")?;
        assert_eq!(h.db.execute(sql, [])?, 1);
        let writes = h.db.total_changes();
        assert!(f.advance(&mut h, "brunch", "set", None).is_err(), "{sql}");
        assert_eq!(h.db.total_changes(), writes);
        h.db.execute_batch("ROLLBACK TO fault; RELEASE fault")?;
    }
    assert_eq!(totals(&d, "brunch")?, (0, 0));
    assert_eq!(totals(&foreign, "brunch")?, (0, 0));
    assert!(f.pass(&mut h)?);
    let ack = assert_once(&d, &h, &c)?;
    h.db.execute_batch("SAVEPOINT wrong_ack")?;
    h.db.execute(
        "UPDATE feed_outbox SET receipt=?",
        [Uuid::new_v4().to_string()],
    )?;
    assert!(change(&h, &c)?.is_null());
    assert_eq!(h.view("brunch", "set", 0)?["deliveryFault"], true);
    h.db.execute_batch("ROLLBACK TO wrong_ack; RELEASE wrong_ack")?;
    // Simulate an interrupted write-back. The independent receipt must match.
    h.db.execute(
        "UPDATE feed_outbox SET state='unknown',receipt=NULL,stamp=NULL",
        [],
    )?;
    let r = independent(&d)?;
    r.execute(
        "UPDATE received SET receipt=?",
        [Uuid::new_v4().to_string()],
    )?;
    assert!(
        f.advance(&mut h, "brunch", "set", Some(c.operation_id))
            .is_err()
    );
    assert_eq!(totals(&d, "brunch")?, (1, 1));
    r.execute("UPDATE received SET receipt=?", [&ack])?;
    assert!(f.pass(&mut h)?);
    assert_eq!(assert_once(&d, &h, &c)?, ack);
    h.db.execute(
        "UPDATE feed_outbox SET state='unknown',receipt=NULL,stamp=NULL",
        [],
    )?;
    r.execute("DELETE FROM received", [])?;
    assert!(
        f.advance(&mut h, "brunch", "set", Some(c.operation_id))
            .is_err()
    );
    assert_eq!(totals(&d, "brunch")?, (1, 0));
    drop((f, r));
    let absent = Scratch::new();
    assert!(LocalFeed::open(&mut h, &absent.0).is_err());
    assert!(!absent.0.join("local-changes.sqlite").exists());
    assert!(LocalFeed::open(&mut h, &foreign.0).is_err());
    h.db.execute("DELETE FROM feed_binding", [])?;
    drop(h);
    let mut unbound = Host::open(&d.0)?;
    assert!(LocalFeed::open(&mut unbound, &absent.0).is_err());
    assert!(!absent.0.join("local-changes.sqlite").exists());
    println!(
        "Refused ten source faults, a foreign pair, a changed acknowledgement and a missing receipt or destination."
    );
    Ok(())
}

pub fn crash() -> Result<()> {
    let mut c = edit();
    c.operation_id = Uuid::from_u128(548);
    if let Some(path) = env::var_os("STUDIO_TEST_DIR") {
        let path = Path::new(&path);
        let mut h = fixtures(path)?;
        let mut f = LocalFeed::open(&mut h, path)?;
        send(&mut h, &c)?;
        barrier("feed-source")?;
        assert!(f.pass(&mut h)?);
        panic!("no interruption");
    }
    for (boundary, initial, received) in [
        ("before-commit", "absent", 0),
        ("feed-source", "queued", 0),
        ("feed-claimed", "unknown", 0),
        ("feed-receiving", "unknown", 0),
        ("feed-received", "unknown", 1),
        ("feed-confirmed", "confirmed", 1),
    ] {
        let d = Scratch::new();
        let mut child = Process::new(env::current_exe()?)
            .args(["--exact", "tests::feed_crash"])
            .env("STUDIO_TEST_DIR", &d.0)
            .env("STUDIO_TEST_BOUNDARY", boundary)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()?;
        let start = Instant::now();
        while !d.0.join("ready").exists() {
            if let Some(code) = child.try_wait()? {
                panic!("crash child failed at {boundary} {code}")
            }
            if start.elapsed() > Duration::from_secs(20) {
                child.kill()?;
                child.wait()?;
                panic!("barrier timeout at {boundary}")
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        child.kill()?;
        assert_eq!(child.wait()?.signal(), Some(9));
        let raw = Host::open(&d.0)?;
        let phase: String = raw.db.query_row(
            "SELECT coalesce((SELECT state FROM feed_outbox),'absent')",
            [],
            |r| r.get(0),
        )?;
        assert_eq!(phase, initial);
        for table in ["events", "intents", "feed_outbox"] {
            assert_eq!(count(&raw, table)?, i64::from(initial != "absent"))
        }
        assert_eq!(totals(&d, "brunch")?, (received, received));
        drop(raw);
        let (mut h, mut f) = connected(&d)?;
        let redrive = initial == "unknown" && received == 0;
        let progressed = f.pass(&mut h)?;
        if redrive {
            assert!(!progressed);
            assert!(!f.pass(&mut h)?);
            assert_eq!(totals(&d, "brunch")?, (0, 0));
            assert!(f.advance(&mut h, "brunch", "set", Some(c.operation_id))?);
        }
        let stable = assert_once(&d, &h, &c)?;
        let attempts: i64 =
            h.db.query_row("SELECT attempts FROM feed_outbox", [], |r| r.get(0))?;
        assert_eq!(attempts, 1 + i64::from(redrive));
        assert_eq!(count(&h, "audit")?, i64::from(redrive));
        assert_eq!(send(&mut h, &c)?["revision"], 1);
        assert!(!f.pass(&mut h)?);
        assert_eq!(assert_once(&d, &h, &c)?, stable);
        assert_eq!(count(&h, "events")?, 1);
        println!(
            "{boundary} sender={initial} receiver={received} redrive={redrive} attempts={attempts} total=1 receipt={stable}"
        );
    }
    Ok(())
}

fn delay_view(h: &Host) -> Result<Value> {
    Ok(h.view("brunch", "set", 0)?["deliveryDelay"].clone())
}

fn attempts(h: &Host) -> Result<i64> {
    Ok(h.db.query_row("SELECT sum(attempts) FROM feed_outbox", [], |r| r.get(0))?)
}

pub fn busy() -> Result<()> {
    let d = Scratch::new();
    let (mut h, mut f) = connected(&d)?;
    let c = edit();
    h.clock.test_now_ms = Some(1_000_000);
    let receipt = send(&mut h, &c)?;
    let other = independent(&d)?;
    other.execute_batch("BEGIN IMMEDIATE")?;
    assert!(!f.pass(&mut h)?);
    let blocked = delay_view(&h)?;
    assert_eq!(blocked["reason"], "Busy");
    assert_eq!(blocked["retry"], 1);
    assert_eq!(blocked["operation"], c.operation_id.to_string());
    let due = blocked["dueMs"].as_i64().unwrap();
    assert!((1_000_200..1_000_400).contains(&due));
    assert_eq!(attempts(&h)?, 0);
    other.execute_batch("ROLLBACK")?;
    drop((other, h, f));
    let (mut h, mut f) = connected(&d)?;
    h.clock.test_now_ms = Some(due - 1);
    assert!(!f.pass(&mut h)?);
    assert_eq!(host::feed::due_in(Some(&f), &h)?.as_millis(), 1);
    assert_eq!(delay_view(&h)?, blocked);
    h.control("brunch", true, None)?;
    h.clock.test_now_ms = Some(due);
    assert!(!f.pass(&mut h)?);
    assert_eq!(host::feed::due_in(Some(&f), &h)?, Duration::MAX);
    assert_eq!(attempts(&h)?, 0);
    assert_eq!(totals(&d, "brunch")?, (0, 0));
    h.control("brunch", false, None)?;
    assert!(f.pass(&mut h)?);
    assert!(delay_view(&h)?.is_null());
    assert_once(&d, &h, &c)?;
    assert_eq!(attempts(&h)?, 1);
    assert_eq!(send(&mut h, &c)?, receipt);
    println!("Persisted retry {blocked} through restart and pause. One recipient call.");
    Ok(())
}

pub fn budget() -> Result<()> {
    let d = Scratch::new();
    let (mut h, mut f) = connected(&d)?;
    let c = edit();
    let next = cmd("SetTempo", json!({"slot":"slot-glass","bpm":90}), 1);
    let mut now = 1_000_000;
    h.clock.test_now_ms = Some(now);
    send(&mut h, &c)?;
    send(&mut h, &next)?;
    let other = independent(&d)?;
    other.execute_batch("BEGIN IMMEDIATE")?;
    for (i, width) in [200, 400, 800, 1600, 3200].into_iter().enumerate() {
        assert!(!f.pass(&mut h)?);
        let wait = delay_view(&h)?;
        let at = wait["dueMs"].as_i64().unwrap();
        assert_eq!(wait["reason"], "Busy");
        assert_eq!(wait["observedMs"], now);
        assert_eq!(wait["retry"], i + 1);
        assert!((width..2 * width).contains(&(at - now)));
        h.clock.test_now_ms = Some(at - 1);
        assert!(!f.pass(&mut h)?);
        assert_eq!(delay_view(&h)?, wait);
        assert_eq!(attempts(&h)?, 0);
        println!("Retry {wait}");
        now = at;
        h.clock.test_now_ms = Some(now);
    }
    assert!(!f.pass(&mut h)?);
    other.execute_batch("ROLLBACK")?;
    assert_eq!(delay_view(&h)?["reason"], "Exhausted");
    assert_eq!(count(&h, "feed_delay")?, 6);
    assert_eq!(attempts(&h)?, 0);
    drop((h, f));
    let (mut h, mut f) = connected(&d)?;
    h.clock.test_now_ms = Some(now + 100);
    assert!(!f.pass(&mut h)?);
    assert_eq!(totals(&d, "brunch")?, (0, 0));
    assert!(
        f.advance(&mut h, "brunch", "set", Some(next.operation_id))
            .is_err()
    );
    assert!(f.advance(&mut h, "brunch", "set", Some(c.operation_id))?);
    assert_once(&d, &h, &c)?;
    assert!(f.pass(&mut h)?);
    assert_eq!(totals(&d, "brunch")?, (2, 2));
    assert_eq!(change(&h, &next)?["ordinal"], 2);
    assert_eq!(count(&h, "audit")?, 1);
    println!(
        "Stopped at five retries, two queued. Operator released position one, two then followed."
    );
    Ok(())
}

pub fn expiry() -> Result<()> {
    for (now, reason) in [(1_600_000, "Expired"), (1_599_998, "ClockInvalid")] {
        let d = Scratch::new();
        let (mut h, mut f) = connected(&d)?;
        let c = edit();
        h.clock.test_now_ms = Some(1_000_000);
        let receipt = send(&mut h, &c)?;
        h.clock.test_now_ms = Some(1_599_999);
        let other = independent(&d)?;
        other.execute_batch("BEGIN IMMEDIATE")?;
        assert!(!f.pass(&mut h)?);
        assert_eq!(delay_view(&h)?["dueMs"], 1_600_000);
        other.execute_batch("ROLLBACK")?;
        h.clock.test_now_ms = Some(now);
        assert!(!f.pass(&mut h)?);
        assert_eq!(delay_view(&h)?["reason"], reason);
        h.clock.test_now_ms = Some(1_600_001);
        for rev in 1..=22 {
            send(
                &mut h,
                &cmd("SetTempo", json!({"slot":"slot-glass","bpm":92+rev}), rev),
            )?;
        }
        let view = h.view("brunch", "set", 0)?;
        assert_eq!(view["trace"].as_array().unwrap().len(), 100);
        assert!(
            view["trace"]
                .as_array()
                .unwrap()
                .iter()
                .all(|row| row["operation_id"] != c.operation_id.to_string())
        );
        assert_eq!(
            view["deliveryDelay"]["operation"],
            c.operation_id.to_string()
        );
        assert_eq!(send(&mut h, &c)?, receipt);
        assert!(!f.pass(&mut h)?);
        assert!(
            f.advance(&mut h, "brunch", "set", Some(c.operation_id))
                .is_err()
        );
        assert_eq!(attempts(&h)?, 0);
        assert_eq!(totals(&d, "brunch")?, (0, 0));
        println!(
            "{reason} at {now} after last millisecond wait. No effect, original receipt retained past trace window."
        );
    }
    Ok(())
}
