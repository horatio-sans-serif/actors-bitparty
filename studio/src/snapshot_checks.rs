use super::*;
use rusqlite::params;

fn change(rev: i64) -> Command {
    cmd(
        "SetReverb",
        json!({"slot":"slot-glass","wet":20+rev%60}),
        rev,
    )
}

fn seed(h: &mut Host, n: i64) -> Result<()> {
    for rev in 0..n {
        let r = send(h, &change(rev))?;
        assert_eq!(r["revision"], rev + 1);
        assert_eq!(r["status"], "committed");
    }
    Ok(())
}

fn current(h: &Host) -> Result<i64> {
    Ok(h.db.query_row(
        "SELECT coalesce(max(rev),0) FROM actor_snapshots WHERE scope='brunch' AND target='set'",
        [],
        |r| r.get(0),
    )?)
}

pub fn count_boundary() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    seed(&mut h, 999)?;
    let stale = change(998);
    assert_eq!(send(&mut h, &stale)?["error"], "VersionConflict");
    let mut other = cmd("SetTarget", json!({"degrees":22}), 0);
    other.scope_id = "home".into();
    other.target_actor_id = "room".into();
    other.exchange_id = "home.exchange".into();
    h.submit("home", &other, Lane::Interactive)?;
    h.drain("home")?;
    assert_eq!(count(&h, "actor_snapshots")?, 0);
    let before = h.projection("brunch", "set")?;
    let c = change(999);
    let receipt = send(&mut h, &c)?;
    assert_eq!(receipt["revision"], 1000);
    assert_eq!(send(&mut h, &c)?, receipt);
    assert_eq!(current(&h)?, 1000);
    assert_eq!(count(&h, "actor_snapshots")?, 1);
    assert_eq!(count(&h, "events")?, 1001);
    assert_eq!(count(&h, "intents")?, 1001);
    let view = h.view("brunch", "set", 0)?;
    let event = view["trace"].as_array().unwrap().last().unwrap();
    let cursor = event["cursor"].as_i64().unwrap();
    let changes = h.db.total_changes();
    let pair = h.compare("brunch", "set", cursor, event["pin"].as_str().unwrap())?;
    assert_eq!(pair["before"], before);
    assert_eq!(pair["after"], view["state"]);
    assert_eq!(h.replay("brunch", "set", cursor - 1)?["state"], before);
    assert_eq!(
        h.replay("brunch", "set", cursor)?["digest"],
        receipt["digest"]
    );
    assert_eq!(h.db.total_changes(), changes);
    println!(
        "Snapshot r1000 at cursor {cursor}. r999 and r1000 match the pinned comparison. 1001 events across two actors."
    );
    Ok(())
}

pub fn age() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let now = h.clock.now()?;
    h.clock.test_now_ms = Some(now);
    send(&mut h, &edit())?;
    h.clock.test_now_ms = Some(now + 600_000);
    send(&mut h, &change(1))?;
    h.control("brunch", true, None)?;
    let waiting = change(2);
    assert_eq!(send(&mut h, &waiting)?["status"], "accepted");
    drop(h);
    let mut h = fixtures(&tmp.0)?;
    h.clock.test_now_ms = Some(now + 899_999);
    assert_eq!(h.snapshot_wait()?, Duration::from_millis(1));
    assert_eq!(current(&h)?, 0);
    h.clock.test_now_ms = Some(now + 900_000);
    assert_eq!(h.snapshot_wait()?, Duration::from_secs(900));
    assert_eq!(current(&h)?, 2);
    let writes = h.db.total_changes();
    h.clock.test_now_ms = Some(now + 1_800_000);
    h.snapshot_wait()?;
    assert_eq!(h.db.total_changes(), writes);
    assert_eq!(
        h.get_receipt("brunch", &waiting.operation_id.to_string())?["phase"],
        "outbox"
    );
    assert_eq!(h.view("brunch", "set", 0)?["paused"], true);
    println!(
        "Restart preserved dirty time. Absent at 899999 ms, r2 at 900000 ms, no writes on clean idle or dispatch while paused."
    );
    Ok(())
}

pub fn tail() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    seed(&mut h, 999)?;
    let prior = h.projection("brunch", "set")?;
    let last = change(999);
    send(&mut h, &last)?;
    let reverse = cmd("UndoDraft", json!({"operation":last.operation_id}), 1000);
    assert_eq!(send(&mut h, &reverse)?["status"], "committed");
    assert_eq!(h.projection("brunch", "set")?, prior);
    let tempo = cmd("SetTempo", json!({"slot":"slot-glass","bpm":92}), 1001);
    send(&mut h, &tempo)?;
    let pending = cmd("UndoDraft", json!({"operation":tempo.operation_id}), 1002);
    h.control("brunch", true, None)?;
    h.submit("brunch", &pending, Lane::Interactive)?;
    for _ in 0..3 {
        assert!(h.step("brunch", true)?);
    }
    let view = h.view("brunch", "set", 0)?;
    assert_eq!(view["pending"], 1);
    let original = h.replay("brunch", "set", i64::MAX)?;
    assert_eq!(original["state"], view["state"]);
    assert_eq!(current(&h)?, 1000);
    h.db.execute(
        "UPDATE actors SET state='{}' WHERE scope='brunch' AND id='set'",
        [],
    )?;
    h.db.execute(
        "DELETE FROM draft_base WHERE scope='brunch' AND target='set'",
        [],
    )?;
    drop(h);
    let mut h = fixtures(&tmp.0)?;
    assert_eq!(h.view("brunch", "set", 0)?, view);
    assert_eq!(h.recover_projection("brunch", "set")?, (1000, 2));
    assert_eq!(h.replay("brunch", "set", i64::MAX)?, original);
    assert_eq!(
        h.get_receipt("brunch", &pending.operation_id.to_string())?["phase"],
        "target.inbox"
    );
    assert_eq!(count(&h, "intents")?, 1002);
    assert!(h.step("brunch", true)?);
    assert_eq!(h.projection("brunch", "set")?, prior);
    let r = send(&mut h, &pending)?;
    assert_eq!(r["revision"], 1003);
    assert_eq!(r["digest"], hash(&prior));
    drop(h);
    let mut h = fixtures(&tmp.0)?;
    assert_eq!(send(&mut h, &pending)?, r);
    assert_eq!(count(&h, "events")?, 1003);
    assert_eq!(count(&h, "intents")?, 1003);
    assert_eq!(h.replay("brunch", "set", i64::MAX)?["state"], prior);
    println!(
        "Repaired the live and undo projections from r1000 plus two events. Pending Undo resumed once at r1003 with digest {}",
        hash(&prior)
    );
    Ok(())
}

pub fn refusal() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    send(&mut h, &edit())?;
    // Simulate the previous schema with committed history and no time marker.
    h.db.execute_batch("DROP TABLE snapshot_dirty; DROP TABLE actor_snapshots")?;
    drop(h);
    let mut h = fixtures(&tmp.0)?;
    let timer = h.clock.now()?;
    h.clock.test_now_ms = Some(timer + 900_000);
    h.snapshot_wait()?;
    assert_eq!(current(&h)?, 1);
    send(&mut h, &change(1))?;
    assert_eq!(h.recover_projection("brunch", "set")?, (1, 1));
    let valid = h.view("brunch", "set", 0)?;
    let damage = [
        "UPDATE actor_snapshots SET body='{}'",
        "UPDATE actor_snapshots SET checksum='bad'",
        "UPDATE actor_snapshots SET rev=2",
        "UPDATE actor_snapshots SET cursor=10",
        "UPDATE actors SET graph=8 WHERE scope='brunch' AND id='set'",
        "UPDATE actors SET epoch=9 WHERE scope='brunch' AND id='set'",
        "UPDATE events SET digest='bad' WHERE rev=1",
        "UPDATE work SET state_hash='bad' WHERE result_rev=1",
        "UPDATE work SET input='{}' WHERE result_rev=2",
        "UPDATE trace SET action='Other' WHERE cursor=10",
        "DELETE FROM intents WHERE rev=1",
        "DELETE FROM intents WHERE rev=2",
        "DELETE FROM events WHERE rev=2",
    ];
    for sql in damage {
        h.db.execute_batch("SAVEPOINT fault")?;
        assert_eq!(h.db.execute(sql, [])?, 1);
        let writes = h.db.total_changes();
        assert!(h.recover_projection("brunch", "set").is_err(), "{sql}");
        assert_eq!(writes, h.db.total_changes());
        h.db.execute_batch("ROLLBACK TO fault; RELEASE fault")?;
    }
    // Even a recomputed file checksum cannot override independent journal fields.
    let body: String =
        h.db.query_row("SELECT body FROM actor_snapshots", [], |r| r.get(0))?;
    for path in [
        "/target",
        "/scope",
        "/kind",
        "/state/rows/1/guitar",
        "/previous/state/rows/1/guitar",
        "/previous/operation",
    ] {
        let mut doc: Value = serde_json::from_str(&body)?;
        *doc.pointer_mut(path).unwrap() = match path {
            "/previous/operation" => json!(Uuid::new_v4()),
            p if p.ends_with("guitar") => json!(17),
            _ => json!("other"),
        };
        h.db.execute_batch("SAVEPOINT fault")?;
        h.db.execute(
            "UPDATE actor_snapshots SET body=?,checksum=?",
            params![doc.to_string(), hash(&doc)],
        )?;
        assert!(h.recover_projection("brunch", "set").is_err(), "{path}");
        h.db.execute_batch("ROLLBACK TO fault; RELEASE fault")?;
    }
    assert_eq!(h.view("brunch", "set", 0)?, valid);
    h.db.execute("UPDATE actor_snapshots SET checksum='bad'", [])?;
    drop(h);
    assert!(fixtures(&tmp.0).is_err());
    println!(
        "Previous schema upgraded. Rejected 13 journal or metadata changes and 6 rehashed content changes. Corrupt startup refused."
    );
    Ok(())
}

pub fn atomic() -> Result<()> {
    let mut c = change(999);
    c.operation_id = Uuid::from_u128(777);
    if let Some(path) = env::var_os("STUDIO_TEST_DIR") {
        let mut h = fixtures(Path::new(&path))?;
        h.submit("brunch", &c, Lane::Interactive)?;
        h.drain("brunch")?;
        barrier("committed")?;
        panic!("snapshot barrier skipped");
    }
    let original = Scratch::new();
    seed(&mut fixtures(&original.0)?, 999)?;
    for (boundary, rev) in [("before-commit", 999), ("committed", 1000)] {
        let target = Scratch::new();
        fs::copy(
            original.0.join("studio.sqlite"),
            target.0.join("studio.sqlite"),
        )?;
        let mut child = Process::new(env::current_exe()?)
            .args(["--exact", "tests::snapshot_atomic"])
            .env("STUDIO_TEST_BOUNDARY", boundary)
            .env("STUDIO_TEST_DIR", &target.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()?;
        let start = Instant::now();
        while !target.0.join("ready").exists() {
            if let Some(code) = child.try_wait()? {
                panic!("snapshot child failed {code}");
            }
            if start.elapsed() > Duration::from_secs(20) {
                child.kill()?;
                child.wait()?;
                panic!("snapshot barrier timeout");
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        child.kill()?;
        assert_eq!(child.wait()?.signal(), Some(9));
        let raw = Host::open(&target.0)?;
        assert_eq!(current(&raw)?, if rev == 999 { 0 } else { 1000 });
        assert_eq!(count(&raw, "events")?, rev);
        assert_eq!(count(&raw, "intents")?, rev);
        assert_eq!(
            raw.view("brunch", "set", 0)?["pending"],
            i64::from(rev == 999)
        );
        drop(raw);
        let mut h = fixtures(&target.0)?;
        let r = send(&mut h, &c)?;
        assert_eq!(r["revision"], 1000);
        assert_eq!(current(&h)?, 1000);
        assert_eq!(count(&h, "events")?, 1000);
        assert_eq!(count(&h, "intents")?, 1000);
        assert_eq!(h.replay("brunch", "set", i64::MAX)?["digest"], r["digest"]);
        println!("Killed {boundary} at r{rev}, resumed r1000, exactly 1000 intents.");
    }
    Ok(())
}
