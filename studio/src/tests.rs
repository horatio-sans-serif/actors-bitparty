use super::*;
#[path = "section_checks.rs"]
mod section_checks;
#[test]
fn section_order() -> Result<()> {
    section_checks::order()
}
#[test]
fn section_repeat() -> Result<()> {
    section_checks::repeat()
}
#[test]
fn section_guard() -> Result<()> {
    section_checks::guard()
}
#[path = "metadata_checks.rs"]
mod metadata_checks;
#[test]
fn metadata_patch() -> Result<()> {
    metadata_checks::patch()
}
#[test]
fn metadata_guard() -> Result<()> {
    metadata_checks::guard()
}
#[test]
fn metadata_history() -> Result<()> {
    metadata_checks::history()
}
#[path = "assignment_checks.rs"]
mod assignment_checks;
#[test]
fn assignment_routes() -> Result<()> {
    assignment_checks::routes()
}
#[test]
fn assignment_guard() -> Result<()> {
    assignment_checks::guard()
}
#[test]
fn assignment_replay() -> Result<()> {
    assignment_checks::replay()
}
#[path = "directory_checks.rs"]
mod directory_checks;
#[test]
fn directory_roles() -> Result<()> {
    directory_checks::roles()
}
#[test]
fn directory_venue() -> Result<()> {
    directory_checks::venue()
}
#[test]
fn directory_scope() -> Result<()> {
    directory_checks::scope()
}
#[test]
fn directory_history() -> Result<()> {
    directory_checks::history()
}
#[path = "gig_checks.rs"]
mod gig_checks;
#[test]
fn gig_plan() -> Result<()> {
    gig_checks::plan()
}
#[test]
fn gig_guard() -> Result<()> {
    gig_checks::guard()
}
#[test]
fn gig_replay() -> Result<()> {
    gig_checks::replay()
}
#[path = "revision_checks.rs"]
mod revision_checks;
#[test]
fn revision_hold() -> Result<()> {
    revision_checks::hold()
}
#[test]
fn revision_apply() -> Result<()> {
    revision_checks::apply()
}
#[path = "notes_checks.rs"]
mod notes;
#[test]
fn notes_fields() -> Result<()> {
    notes::fields()
}
#[test]
fn notes_pin() -> Result<()> {
    notes::pin()
}
#[test]
fn notes_guard() -> Result<()> {
    notes::guard()
}
#[path = "feed_checks.rs"]
mod feed;
#[path = "quota_checks.rs"]
mod quota;

#[test]
fn quota_count() -> Result<()> {
    quota::messages()
}
#[test]
fn quota_bytes() -> Result<()> {
    quota::bytes()
}
#[test]
fn quota_reserve() -> Result<()> {
    quota::reserve()
}
#[test]
fn quota_stage() -> Result<()> {
    quota::stage()
}
#[test]
fn quota_notice() -> Result<()> {
    quota::notice()
}

#[test]
fn retry_busy() -> Result<()> {
    feed::busy()
}
#[test]
fn retry_budget() -> Result<()> {
    feed::budget()
}
#[test]
fn retry_expiry() -> Result<()> {
    feed::expiry()
}

#[test]
fn feed_commit() -> Result<()> {
    feed::commit()
}
#[test]
fn feed_order() -> Result<()> {
    feed::order()
}
#[test]
fn feed_replay() -> Result<()> {
    feed::replay()
}
#[test]
fn feed_guard() -> Result<()> {
    feed::guard()
}
#[test]
fn feed_crash() -> Result<()> {
    feed::crash()
}
#[path = "checkpoint_probe.rs"]
mod checkpoint_probe;
#[path = "mixed_writer.rs"]
pub(crate) mod mixed_writer;
#[test]
fn mixed_controls() -> Result<()> {
    mixed_writer::controls()
}
#[path = "writer_profile.rs"]
mod writer;

#[test]
fn checkpoint_abba() -> Result<()> {
    checkpoint_probe::compare()
}

#[test]
fn checkpoint_reader() -> Result<()> {
    checkpoint_probe::reader()
}

#[test]
fn checkpoint_kill() -> Result<()> {
    checkpoint_probe::crash()
}

#[path = "snapshot_checks.rs"]
mod snapshots;

#[test]
fn snapshot_count() -> Result<()> {
    snapshots::count_boundary()
}
#[test]
fn snapshot_age() -> Result<()> {
    snapshots::age()
}
#[test]
fn snapshot_tail() -> Result<()> {
    snapshots::tail()
}
#[test]
fn snapshot_refusal() -> Result<()> {
    snapshots::refusal()
}
#[test]
fn snapshot_atomic() -> Result<()> {
    snapshots::atomic()
}

#[test]
fn writer_profile() -> Result<()> {
    writer::run()
}
use host::{PHASES, hash};
use std::{
    env, fs,
    io::Read,
    os::unix::process::ExitStatusExt,
    path::PathBuf,
    process::{Command as Process, Stdio},
    time::{Duration, Instant},
};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let path = env::temp_dir().join(format!("studio-test-{}", Uuid::new_v4()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn cmd(action: &str, payload: Value, rev: i64) -> Command {
    Command {
        operation_id: Uuid::new_v4(),
        scope_id: "brunch".into(),
        target_actor_id: "set".into(),
        exchange_id: "brunch.exchange".into(),
        graph_revision: 1,
        authority_epoch: 1,
        expected_revision: rev,
        schema_version: 1,
        action: action.into(),
        payload,
    }
}
fn edit() -> Command {
    cmd("SetReverb", json!({"slot":"slot-glass","wet":50}), 0)
}
fn send(h: &mut Host, c: &Command) -> Result<Value> {
    let r = h.submit("brunch", c, Lane::Interactive)?;
    if r["status"] == "rejected" {
        return Ok(r);
    }
    h.drain("brunch")?;
    h.get_receipt("brunch", &c.operation_id.to_string())
}
fn count(h: &Host, table: &str) -> Result<i64> {
    Ok(h.db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?)
}
pub fn barrier(name: &str) -> Result<()> {
    if env::var("STUDIO_TEST_BOUNDARY").as_deref() == Ok(name) {
        let path = PathBuf::from(env::var_os("STUDIO_TEST_DIR").unwrap());
        fs::write(path.join("ready"), name)?;
        io::stdin().read_exact(&mut [0u8; 1])?;
        return Err("test barrier released".into());
    }
    Ok(())
}
#[test]
fn atomic() -> Result<()> {
    if let Some(root) = env::var_os("STUDIO_TEST_DIR") {
        let mut h = fixtures(Path::new(&root))?;
        let mut c = edit();
        c.operation_id = Uuid::from_u128(777);
        h.submit("brunch", &c, Lane::Interactive)?;
        barrier("outbox")?;
        for step in &PHASES[1..] {
            assert!(h.step("brunch", false)?);
            barrier(step)?;
        }
        panic!("barrier skipped");
    }
    let mut reference = None;
    for boundary in [
        "outbox",
        "edge.inbox",
        "edge.outbox",
        "target.inbox",
        "before-commit",
        "committed",
    ] {
        let temp = Scratch::new();
        let mut child = Process::new(env::current_exe()?)
            .args(["--exact", "tests::atomic"])
            .env("STUDIO_TEST_BOUNDARY", boundary)
            .env("STUDIO_TEST_DIR", &temp.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()?;
        let start = Instant::now();
        while !temp.0.join("ready").exists() {
            if let Some(code) = child.try_wait()? {
                panic!("worker exited early: {code}");
            }
            if start.elapsed() > Duration::from_secs(15) {
                child.kill()?;
                child.wait()?;
                panic!("test setup failed");
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        child.kill()?;
        assert_eq!(child.wait()?.signal(), Some(9));
        let mut c = edit();
        c.operation_id = Uuid::from_u128(777);
        {
            let raw = Host::open(&temp.0)?;
            let view = raw.view("brunch", "set", 0)?;
            let published = i64::from(boundary == "committed");
            assert_eq!(view["revision"], published);
            assert_eq!(count(&raw, "intents")?, published);
            assert_eq!(count(&raw, "events")?, published);
            assert_eq!(view["pending"], 1 - published);
        }
        let copy = Scratch::new();
        fs::copy(temp.0.join("studio.sqlite"), copy.0.join("studio.sqlite"))?;
        for dir in [&temp.0, &copy.0] {
            let mut h = fixtures(dir)?;
            let r = h.get_receipt("brunch", &c.operation_id.to_string())?;
            assert_eq!(r["status"], "committed");
            assert_eq!(send(&mut h, &c)?, r);
            let v = h.view("brunch", "set", 0)?;
            assert_eq!(v["revision"], 1);
            assert_eq!(v["state"]["rows"][1]["guitar"], 50);
            assert_eq!(v["pending"], 0);
            assert_eq!(count(&h, "events")?, 1);
            assert_eq!(count(&h, "intents")?, 1);
            assert_eq!(count(&h, "trace")?, 5);
            let digest = hash(&v);
            assert_eq!(reference.get_or_insert(digest.clone()), &digest);
        }
        println!(
            "crash {boundary} signal=9 revision=1 intents=1 restored_digest={}",
            reference.as_ref().unwrap()
        );
    }
    Ok(())
}
#[test]
fn authority() -> Result<()> {
    let temp = Scratch::new();
    let mut h = fixtures(&temp.0)?;
    assert!(Host::open(&temp.0).is_err());
    let mut c = edit();
    assert_eq!(
        h.submit("home", &c, Lane::Interactive)?["error"],
        "PermissionDenied"
    );
    c.exchange_id = "home.exchange".into();
    assert_eq!(send(&mut h, &c)?["error"], "NoRoute");
    c = edit();
    c.authority_epoch = 0;
    assert_eq!(send(&mut h, &c)?["error"], "StaleEpoch");
    c = edit();
    c.graph_revision = 0;
    assert_eq!(send(&mut h, &c)?["error"], "RouteChanged");
    c = edit();
    c.payload["wet"] = json!(101);
    assert_eq!(send(&mut h, &c)?["error"], "BadSchema");
    c = edit();
    c.payload["capability"] = json!("publish");
    assert_eq!(send(&mut h, &c)?["error"], "BadSchema");
    assert_eq!(count(&h, "events")?, 0);
    c = edit();
    h.submit("brunch", &c, Lane::Interactive)?;
    h.db.execute("UPDATE actors SET epoch=2 WHERE scope='brunch'", [])?;
    h.drain("brunch")?;
    assert_eq!(
        h.get_receipt("brunch", &c.operation_id.to_string())?["error"],
        "StaleEpoch"
    );
    assert!(
        h.get_receipt("home", &c.operation_id.to_string())?
            .is_null()
    );
    c = edit();
    c.authority_epoch = 2;
    let accepted = send(&mut h, &c)?;
    assert_eq!(accepted["status"], "committed");
    let mut changed = c.clone();
    changed.payload["wet"] = json!(99);
    assert_eq!(send(&mut h, &changed)?["error"], "OperationConflict");
    assert_eq!(send(&mut h, &c)?, accepted);
    assert_eq!(count(&h, "audit")?, 8);
    assert_eq!(count(&h, "events")?, 1);
    Ok(())
}
#[test]
fn replay() -> Result<()> {
    let temp = Scratch::new();
    let mut h = fixtures(&temp.0)?;
    let c = edit();
    h.control("brunch", true, None)?;
    assert_eq!(send(&mut h, &c)?["status"], "accepted");
    for phase in PHASES {
        let v = h.view("brunch", "set", 0)?;
        assert_eq!(
            v["trace"].as_array().unwrap().last().unwrap()["step"],
            phase
        );
        if phase != "committed" {
            assert!(h.step("brunch", true)?);
        }
    }
    h.control("brunch", false, Some("SetReverb"))?;
    let mut second = edit();
    second.expected_revision = 1;
    second.payload["wet"] = json!(0);
    assert_eq!(send(&mut h, &second)?["status"], "accepted");
    let v = h.view("brunch", "set", 0)?;
    assert_eq!(v["paused"], true);
    assert_eq!(v["revision"], 1);
    let cursor = v["cursor"].as_i64().unwrap();
    assert!(h.step("brunch", true)?);
    let after = h.view("brunch", "set", cursor)?;
    assert_eq!(after["trace"].as_array().unwrap().len(), 1);
    assert_eq!(after["state"]["rows"][1]["guitar"], 0);
    let total = h.db.total_changes();
    let r = h.replay("brunch", "set", cursor)?;
    assert_eq!(r["state"], v["state"]);
    assert_eq!(
        h.replay("brunch", "set", i64::MAX)?["state"],
        after["state"]
    );
    assert_eq!(h.replay("brunch", "set", cursor)?, r);
    assert_eq!(total, h.db.total_changes());
    Ok(())
}
pub struct StepTiming {
    pub op: String,
    pub phase: u8,
    pub started: Instant,
    pub committing: Instant,
    pub finished: Instant,
}

#[path = "paired_load.rs"]
pub(crate) mod paired;

#[test]
fn paired_load() -> Result<()> {
    mixed(true)
}

#[test]
fn paired_wait() -> Result<()> {
    paired::delayed()
}

#[test]
fn load() -> Result<()> {
    mixed(false)
}

fn mixed(subscribed: bool) -> Result<()> {
    let temp = Scratch::new();
    let mut h = Host::open(&temp.0)?;
    let mut durations = Vec::new();
    let mut ids = Vec::new();
    for i in 0..100 {
        let target = format!("room-{i}");
        h.install(
            "load",
            &target,
            "thermostat/1",
            thermostat::initial(),
            thermostat::reduce,
        )?;
        ids.push(target);
    }
    let mut delivery = if subscribed {
        Some(paired::Run::new(&mut h, &temp.0)?)
    } else {
        None
    };
    let mut last = vec![0; 100];
    let mut outcomes = Vec::new();
    let mut spans = Vec::with_capacity(10000);
    h.timings = Some(Vec::with_capacity(40000));
    let origin = Instant::now();
    if !subscribed && env::var_os("STUDIO_LOAD_TRACE").is_some() {
        h.mixed = Some(mixed_writer::Recorder::new(&h.db, origin)?);
    }
    for rev in 0..100 {
        for batch in ids.chunks(8) {
            let mut pending = vec![];
            for id in batch {
                let i = id[5..].parse::<usize>()?;
                let mut c = cmd(
                    if rev % 2 == 0 {
                        "SetTarget"
                    } else {
                        "ReadSensor"
                    },
                    json!({"degrees":15+(i as i64+rev)%14}),
                    rev,
                );
                c.scope_id = "load".into();
                c.exchange_id = "load.exchange".into();
                c.target_actor_id = id.clone();
                let lane = [
                    Lane::Interactive,
                    Lane::Stage,
                    Lane::Background,
                    Lane::Emergency,
                ][i % 4];
                let start = Instant::now();
                let r = h.submit("load", &c, lane)?;
                let admitted = Instant::now();
                assert_eq!(r["status"], "accepted");
                if rev % 10 == 0 {
                    assert_eq!(r, h.submit("load", &c, lane)?);
                    if let Some(run) = &mut delivery {
                        run.duplicate(&c, lane);
                    }
                }
                pending.push((i, c.operation_id.to_string(), lane, start, admitted));
            }
            h.drain("load")?;
            for (i, op, lane, start, admitted) in pending {
                let r = h.get_receipt("load", &op)?;
                let observed = Instant::now();
                durations.push(observed.duration_since(start).as_micros());
                spans.push((lane as u8, start, admitted, observed));
                assert_eq!(r["status"], "committed");
                assert_eq!(r["revision"], last[i] + 1);
                last[i] += 1;
                assert!(h.get_receipt("other", &op)?.is_null());
                outcomes.push((i, rev, op, durations.last().copied().unwrap()));
            }
            if let Some(run) = &mut delivery {
                run.flush(&mut h)?;
            }
        }
    }
    assert_eq!(count(&h, "work")?, 10000);
    assert_eq!(count(&h, "events")?, 10000);
    assert_eq!(count(&h, "intents")?, 10000);
    assert_eq!(count(&h, "trace")?, 50000);
    assert!(last.iter().all(|n| *n == 100));
    durations.sort_unstable();
    if let Some(run) = delivery {
        run.verify(h, &temp.0, origin, outcomes, spans)?;
        assert!(durations[9499] <= 150000);
        return Ok(());
    }
    println!(
        "mixed commands=10000 actors=100 duplicates=1000 batch<=8 p50_us={} p95_us={} max_us={} losses=0",
        durations[4999], durations[9499], durations[9999]
    );
    if let Some(file) = env::var_os("STUDIO_LOAD_TRACE") {
        let file = PathBuf::from(file);
        fs::write(&file, serde_json::to_vec(&outcomes)?)?;
        h.mixed.take().unwrap().save(&h.db, &file)?;
        // Assemble and serialize only after the workload. The original receipt trace
        // is still measured at exactly the same point after the batch drain.
        let ns = |t: Instant| t.duration_since(origin).as_nanos();
        let mut steps = std::collections::BTreeMap::<String, Vec<_>>::new();
        for step in h.timings.take().unwrap() {
            let times = steps.entry(step.op).or_default();
            assert_eq!(times.len(), step.phase as usize);
            times.push([ns(step.started), ns(step.committing), ns(step.finished)]);
        }
        let mut timing = Vec::with_capacity(10000);
        for ((_, _, op, _), (lane, start, admitted, observed)) in outcomes.iter().zip(spans) {
            let hops = steps.remove(op).unwrap();
            assert_eq!(hops.len(), 4);
            timing.push((op, lane, ns(start), ns(admitted), hops, ns(observed)));
        }
        assert!(steps.is_empty());
        fs::write(
            file.with_file_name("timing.json"),
            serde_json::to_vec(&timing)?,
        )?;
    }
    assert!(durations[9499] <= 150000);
    Ok(())
}

#[test]
fn lanes() -> Result<()> {
    let temp = Scratch::new();
    let mut h = fixtures(&temp.0)?;
    // A saturated low-priority lane cannot take the reserved stage and emergency slots.
    let mut first = vec![];
    for i in 0..1000 {
        let c = edit();
        if i < 3 {
            first.push(c.operation_id.to_string());
        }
        let lane = if i % 2 == 0 {
            Lane::Interactive
        } else {
            Lane::Background
        };
        assert_eq!(h.submit("brunch", &c, lane)?["status"], "accepted");
    }
    assert_eq!(
        h.submit("brunch", &edit(), Lane::Background)?["error"],
        "QueueFull"
    );
    let mut stage = edit();
    // The emergency turn commits first. Exercise payload validation on its new revision.
    stage.expected_revision = 1;
    stage.payload["wet"] = json!(120);
    assert_eq!(
        h.submit("brunch", &stage, Lane::Stage)?["status"],
        "accepted"
    );
    let urgent = edit();
    assert_eq!(
        h.submit("brunch", &urgent, Lane::Emergency)?["status"],
        "accepted"
    );
    for _ in 0..45 {
        assert!(h.step("brunch", false)?);
    }
    let receipt = |c: &Command| h.get_receipt("brunch", &c.operation_id.to_string());
    assert_eq!(receipt(&urgent)?["status"], "committed");
    assert_eq!(receipt(&stage)?["error"], "BadSchema");
    assert_eq!(h.get_receipt("brunch", &first[1])?["status"], "rejected");
    // A new operation causally follows the failed input with a current revision.
    let repaired = cmd("SetReverb", json!({"slot":"slot-glass","wet":23}), 1);
    h.submit("brunch", &repaired, Lane::Stage)?;
    for _ in 0..15 {
        h.step("brunch", false)?;
    }
    assert_eq!(
        h.get_receipt("brunch", &repaired.operation_id.to_string())?["status"],
        "committed"
    );
    let pending =
        h.db.prepare("SELECT op FROM work WHERE phase<4 ORDER BY seq DESC LIMIT 3")?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
    for (i, dep, deadline) in [(0, 1, 100), (1, 0, 100), (2, 0, 20)] {
        h.db.execute(
            "INSERT INTO waits VALUES('brunch',?,?,?)",
            rusqlite::params![pending[i], pending[dep], deadline],
        )?;
    }
    let issues = h.diagnostics("brunch")?;
    assert_eq!(issues["WaitCycle"].as_array().unwrap().len(), 2);
    assert_eq!(issues["WorkflowStalled"], json!([pending[2]]));
    assert_eq!(h.diagnostics("home")?["WaitCycle"], json!([]));
    h.db.execute("DELETE FROM waits WHERE scope='brunch'", [])?;
    assert_eq!(
        h.diagnostics("brunch")?,
        json!({"WaitCycle":[],"WorkflowStalled":[]})
    );
    let mut bad = edit();
    bad.exchange_id = "other".into();
    assert_eq!(
        h.submit("brunch", &bad, Lane::Interactive)?["error"],
        "NoRoute"
    );
    println!(
        "Accepted=1000 reserved stage and emergency verified. Rejected invalid value. WaitCycle=2 WorkflowStalled=1 cleared=3."
    );
    Ok(())
}

#[test]
fn domain() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let copy = cmd("Duplicate", json!({"slot":"slot-glass"}), 0);
    let ghost = h.predict("brunch", "set", &copy)?;
    assert_eq!(count(&h, "work")?, 0);
    let r = send(&mut h, &copy)?;
    assert_eq!(r["digest"], ghost["digest"]);
    let id = copy.operation_id;
    for (i, (action, payload)) in [
        ("Move", json!({"slot":id,"before":"slot-glass"})),
        ("SetReverb", json!({"slot":id,"wet":50})),
        ("Publish", json!({})),
        (
            "InsertWord",
            json!({"song":"glass","before":"glass.w1","text":"blue"}),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            send(&mut h, &cmd(action, payload, 1 + i as i64))?["status"],
            "committed"
        );
    }
    let state = h.view("brunch", "set", 0)?;
    let pinned = &state["state"]["published"];
    assert!(pinned["body"].get("inputs").is_none());
    assert_eq!(pinned["body"]["rows"][1]["guitar"], 50);
    assert_eq!(pinned["body"]["rows"][2]["guitar"], 15);
    assert_eq!(pinned["body"]["rows"][2]["vocal"], 8);
    assert_eq!(pinned["body"]["rows"][1]["vocal"], 8);
    assert_eq!(
        state["state"]["charts"]["glass"]["words"][2]["id"],
        "glass.w1"
    );
    assert_eq!(state["state"]["charts"]["glass"]["chords"]["glass.w1"], "G");
    let cue = json!({"slot":id,"manifest":pinned["manifest"],"preview":4,"sequence":0});
    assert_eq!(
        send(&mut h, &cmd("Cue", cue.clone(), 4))?["error"],
        "VersionConflict"
    );
    assert_eq!(send(&mut h, &cmd("Cue", cue, 5))?["status"], "committed");
    send(
        &mut h,
        &cmd("RemoveWord", json!({"song":"glass","word":"glass.w1"}), 6),
    )?;
    let view = h.view("brunch", "set", 0)?;
    assert_eq!(view["state"]["orphans"][0]["chord"], "G");
    assert_eq!(&view["state"]["published"], pinned);
    assert_eq!(
        view["state"]["active"]["slot"]["chart"]["words"][1]["id"],
        "glass.w1"
    );
    assert_eq!(
        send(&mut h, &cmd("Publish", json!({}), 7))?["error"],
        "MissingAnchor"
    );
    assert_eq!(h.replay("brunch", "set", i64::MAX)?["state"], view["state"]);
    let other = Scratch::new();
    let mut fresh = fixtures(&other.0)?;
    let unknown = cmd("Publish", json!({"profile":"external"}), 0);
    assert_eq!(send(&mut fresh, &unknown)?["error"], "UnknownProfile");

    let publish = cmd("Publish", json!({"profile":"brunch.synthetic/1"}), 0);
    assert_eq!(send(&mut fresh, &publish)?["status"], "committed");
    let state = fresh.view("brunch", "set", 0)?;
    let body = &state["state"]["published"]["body"];
    assert_eq!(body["inputs"]["lines"][0]["id"], "brunch.guitar");
    assert_eq!(body["inputs"]["lines"][1]["id"], "brunch.vocal");
    assert_eq!(
        fresh.replay("brunch", "set", i64::MAX)?["state"],
        state["state"]
    );
    Ok(())
}

#[test]
fn condition() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let key = signing_key(&tmp.0)?;
    let rule =
        json!({"op":"control","scope":"brunch","mode":"break","action":"SetReverb","equals":50});
    for (field, value) in [
        ("action", json!("SetTarget")),
        ("action", json!("SetReverb=5")),
        ("equals", json!(false)),
        ("equals", json!(101)),
        ("equals", json!(-1)),
        ("equals", json!("50")),
        ("equals", Value::Null),
    ] {
        let mut bad = rule.clone();
        bad[field] = value;
        assert_eq!(respond(&mut h, &key, bad)?["error"], "BadSchema");
    }
    assert_eq!(
        respond(&mut h, &key, rule.clone())?["breakpoint"],
        "SetReverb=50"
    );
    assert_eq!(
        send(
            &mut h,
            &cmd("SetReverb", json!({"slot":"slot-glass","wet":49}), 0)
        )?["status"],
        "committed"
    );
    let matched = cmd("SetReverb", json!({"slot":"slot-glass","wet":50}), 1);
    assert_eq!(send(&mut h, &matched)?["phase"], "target.inbox");
    drop(h);
    let mut h = fixtures(&tmp.0)?;
    let view = h.view("brunch", "set", 0)?;
    assert_eq!(view["paused"], true);
    assert_eq!(view["breakpoint"], "SetReverb=50");
    assert_eq!(view["pending"], 1);
    assert_eq!(view["state"]["rows"][1]["guitar"], 49);
    assert_eq!(h.view("home", "room", 0)?["paused"], false);
    assert_eq!(respond(&mut h, &key, rule)?["error"], "BadSchema");
    assert_eq!(h.view("brunch", "set", 0)?["paused"], true);
    let after = respond(
        &mut h,
        &key,
        json!({"op":"control","scope":"brunch","mode":"step"}),
    )?;
    assert_eq!(after["state"]["rows"][1]["guitar"], 50);
    assert_eq!(after["pending"], 0);
    assert_eq!(after["paused"], true);
    assert_eq!(after["revision"], 2);
    assert_eq!(count(&h, "events")?, 2);
    Ok(())
}

#[test]
fn assertions() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let key = signing_key(&tmp.0)?;
    let c = edit();
    let request = json!({"op":"assert","scope":"brunch","command":c,"expected":49});
    let before = h.view("brunch", "set", 0)?;
    let record = respond(&mut h, &key, request.clone())?;
    assert_eq!(record["result"], "fail");
    assert_eq!(record["actual"], 50);
    assert_eq!(record["expected"], 49);
    assert_eq!(record["revision"], 0);
    assert_eq!(record["steps"].as_array().unwrap().len(), 5);
    assert_eq!(record["effects"], 0);
    assert_eq!(record["input"], hash(&json!(c)));
    assert_eq!(record["output"], h.predict("brunch", "set", &c)?["digest"]);
    assert_eq!(h.view("brunch", "set", 0)?, before);
    assert!(h.latest_check("home", "room")?.is_null());
    assert!(h.latest_check("brunch", "logic")?.is_null());
    drop(h);
    let mut h = fixtures(&tmp.0)?;
    assert_eq!(h.latest_check("brunch", "set")?, record);
    assert_eq!(respond(&mut h, &key, request.clone())?, record);
    assert_eq!(count(&h, "assertions")?, 1);
    let mut altered = request.clone();
    altered["expected"] = json!(50);
    assert_eq!(
        respond(&mut h, &key, altered)?["error"],
        "OperationConflict"
    );
    assert_eq!(
        h.submit("brunch", &c, Lane::Interactive)?["error"],
        "OperationConflict"
    );
    let ok = edit();
    let saved = h.check("brunch", "set", &ok, 50)?;
    assert_eq!(saved["result"], "pass");
    assert_eq!(h.latest_check("brunch", "set")?, saved);
    for table in ["work", "trace", "events", "intents"] {
        assert_eq!(count(&h, table)?, 0);
    }
    let committed = edit();
    assert_eq!(send(&mut h, &committed)?["status"], "committed");
    assert_eq!(
        h.check("brunch", "set", &committed, 50)?["error"],
        "OperationConflict"
    );
    assert_eq!(respond(&mut h, &key, request)?, record);
    assert_eq!(
        h.check("brunch", "set", &edit(), 50)?["error"],
        "VersionConflict"
    );
    assert_eq!(h.latest_check("brunch", "set")?, saved);
    assert_eq!(count(&h, "assertions")?, 2);
    Ok(())
}

#[test]
fn poison() -> Result<()> {
    for phase in 0..4 {
        for damaged in ["{", "swap"] {
            let tmp = Scratch::new();
            let mut h = fixtures(&tmp.0)?;
            let bad = edit();
            let op = bad.operation_id.to_string();
            assert_eq!(
                h.submit("brunch", &bad, Lane::Interactive)?["status"],
                "accepted"
            );
            for _ in 0..phase {
                assert!(h.step("brunch", false)?);
            }
            let mut changed = bad.clone();
            changed.payload["wet"] = json!(91);
            let input = if damaged == "swap" {
                serde_json::to_string(&changed)?
            } else {
                damaged.to_string()
            };
            h.db.execute(
                "UPDATE work SET input=? WHERE op=?",
                rusqlite::params![input, op],
            )?;
            let good = edit();
            h.submit("brunch", &good, Lane::Interactive)?;
            drop(h);
            let mut h = fixtures(&tmp.0)?;
            let receipt = h.get_receipt("brunch", &op)?;
            assert_eq!(receipt["error"], "PoisonedInput");
            assert_eq!(receipt["revision"], 0);
            assert_eq!(send(&mut h, &bad)?, receipt);
            assert_eq!(count(&h, "audit")?, 1);
            assert_eq!(count(&h, "events")?, 1);
            assert_eq!(count(&h, "intents")?, 1);
            let view = h.view("brunch", "set", 0)?;
            assert_eq!(view["pending"], 0);
            assert_eq!(view["revision"], 1);
            assert_eq!(view["state"]["rows"][1]["guitar"], 50);
            assert_eq!(view["quarantine"]["latest"][0]["operation_id"], op);
            assert_eq!(
                view["trace"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|row| row["operation_id"] == op && row["error"] == "PoisonedInput")
                    .count(),
                1
            );
            assert_eq!(h.replay("brunch", "set", i64::MAX)?["state"], view["state"]);
        }
    }
    println!(
        "Truncated and changed inputs isolated at all four pending phases. Good queue successor committed once."
    );
    Ok(())
}

#[test]
fn fault() -> Result<()> {
    fn guard(c: &Command) -> std::result::Result<bool, ()> {
        match c.action.as_str() {
            "Deny" => Ok(false),
            "Unavailable" => Err(()),
            "BadCheck" => panic!("injected dispatch hook fault"),
            _ => Ok(true),
        }
    }
    fn reduce(
        state: &Value,
        c: &Command,
        previous: Option<&actor::Previous>,
    ) -> std::result::Result<Value, &'static str> {
        if c.action == "BadTurn" {
            panic!("injected reducer fault")
        }
        band::reduce(state, c, previous)
    }
    let tmp = Scratch::new();
    let mut h = Host::open(&tmp.0)?;
    h.install_guarded(
        "brunch",
        "set",
        "bandplan.set/1",
        band::initial(),
        reduce,
        guard,
    )?;
    for (action, expected) in [
        ("Deny", "PermissionDenied"),
        ("Unavailable", "PolicyFault"),
        ("BadCheck", "PolicyFault"),
        ("BadTurn", "HandlerFault"),
    ] {
        let bad = cmd(action, json!({}), 0);
        let before = h.view("brunch", "set", 0)?;
        let preview = h.predict("brunch", "set", &bad)?;
        assert_eq!(preview["error"], expected);
        assert_eq!(h.view("brunch", "set", 0)?, before);
        let receipt = send(&mut h, &bad)?;
        assert_eq!(receipt["error"], expected);
        assert_eq!(send(&mut h, &bad)?, receipt);
        assert_eq!(h.view("brunch", "set", 0)?["state"], band::initial());
        assert_eq!(count(&h, "events")? + count(&h, "intents")?, 0);
    }
    assert_eq!(count(&h, "audit")?, 4);
    assert_eq!(send(&mut h, &edit())?["status"], "committed");
    assert_eq!(count(&h, "events")?, 1);
    assert_eq!(count(&h, "intents")?, 1);
    let view = h.view("brunch", "set", 0)?;
    assert_eq!(view["quarantine"]["count"], 3);
    assert_eq!(view["revision"], 1);
    assert_eq!(view["pending"], 0);
    println!(
        "Explicit deny, unavailable policy, unwinding policy and handler isolated in sandbox and journal."
    );
    Ok(())
}

#[test]
fn history() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let bad = edit();
    let key = bad.operation_id.to_string();
    h.submit("brunch", &bad, Lane::Interactive)?;
    h.db.execute("UPDATE work SET input=x'ff' WHERE op=?", [&key])?;
    h.drain("brunch")?;
    let mut first = String::new();
    for i in 0..24 {
        let mut change = edit();
        change.expected_revision = i;
        if i == 0 {
            first = change.operation_id.to_string();
        }
        assert_eq!(send(&mut h, &change)?["status"], "committed");
    }
    drop(h);
    let mut h = fixtures(&tmp.0)?;
    let view = h.view("brunch", "set", 0)?;
    assert_eq!(view["trace"].as_array().unwrap().len(), 100);
    assert!(
        !view["trace"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["operation_id"] == key)
    );
    assert_eq!(view["quarantine"]["latest"][0]["operation_id"], key);
    for (scope, id) in [("home", "room"), ("brunch", "logic")] {
        assert!(h.view(scope, id, 0)?.get("quarantine").is_none());
    }
    assert_eq!(h.replay("brunch", "set", i64::MAX)?["revision"], 24);
    // A different ID produces the same guitar state. Replaying it would
    // incorrectly attest to a history that was never admitted.
    h.db.execute(
        "UPDATE work SET input=replace(input,?,?) WHERE op=?",
        rusqlite::params![first, Uuid::new_v4().to_string(), first],
    )?;
    assert_eq!(
        h.replay("brunch", "set", i64::MAX).unwrap_err().to_string(),
        "replay input mismatch"
    );
    assert_eq!(count(&h, "intents")?, 24);
    assert_eq!(h.view("brunch", "set", 0)?, view);
    println!(
        "One damaged command remains visible after 120 new trace rows. Replay refused substituted command identity."
    );
    Ok(())
}

#[test]
fn undo_draft() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let publish = cmd("Publish", json!({"profile":"brunch.synthetic/1"}), 0);
    send(&mut h, &publish)?;
    let manifest = h.projection("brunch", "set")?["published"]["manifest"].clone();
    let cue = cmd(
        "Cue",
        json!({"slot":"slot-glass","manifest":manifest,"preview":1,"sequence":0}),
        1,
    );
    send(&mut h, &cue)?;
    let before = h.projection("brunch", "set")?;
    let mut c = edit();
    c.expected_revision = 2;
    let receipt = send(&mut h, &c)?;
    let rev = cmd("UndoDraft", json!({"operation":c.operation_id}), 3);
    drop(h);
    let mut h = fixtures(&tmp.0)?;
    let live = h.view("brunch", "set", 0)?;
    assert_eq!(live["state"]["rows"][1]["guitar"], 50);
    assert_eq!(live["state"]["active"]["slot"]["guitar"], 15);
    assert_eq!(live["undo"]["operation"], receipt["operation_id"]);
    let writes = h.db.total_changes();
    let review = h.predict("brunch", "set", &rev)?;
    assert_eq!(review["state"], before);
    assert_eq!(writes, h.db.total_changes());
    assert_eq!(h.view("brunch", "set", 0)?, live);
    let confirmed = send(&mut h, &rev)?;
    assert_eq!(confirmed["status"], "committed");
    assert_eq!(confirmed["revision"], 4);
    assert_eq!(confirmed["digest"], review["digest"]);
    assert_eq!(h.projection("brunch", "set")?, before);
    assert_eq!(send(&mut h, &c)?, receipt);
    assert_eq!(send(&mut h, &rev)?, confirmed);
    assert_eq!(count(&h, "intents")?, 4);
    assert_eq!(count(&h, "events")?, 4);
    assert_eq!(count(&h, "trace")?, 20);
    assert!(h.view("brunch", "set", 0)?.get("undo").is_none());
    let result = h.replay("brunch", "set", i64::MAX)?;
    assert_eq!(result["state"], before);
    assert_eq!(result["effects"], 0);
    println!(
        "Draft reversal committed once at r4. Signed publication, active cue and original receipts unchanged."
    );
    Ok(())
}
#[test]
fn undo_guard() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let undo = |c: &Command, rev| cmd("UndoDraft", json!({"operation":c.operation_id}), rev);
    let c = edit();
    send(&mut h, &c)?;
    let original = h.projection("brunch", "set")?;
    let mut injected = undo(&c, 1);
    injected.payload["state"] = json!({"show_seq":999});
    assert_eq!(send(&mut h, &injected)?["error"], "BadSchema");
    assert_eq!(send(&mut h, &undo(&edit(), 1))?["error"], "NoHistory");
    let stale = undo(&c, 1);
    assert_eq!(h.predict("brunch", "set", &stale)?["status"], "tested");
    let next = cmd("SetTempo", json!({"slot":"slot-glass","bpm":92}), 1);
    send(&mut h, &next)?;
    assert_eq!(send(&mut h, &stale)?["error"], "VersionConflict");
    assert_eq!(send(&mut h, &undo(&c, 2))?["error"], "NoHistory");
    let current = h.projection("brunch", "set")?;
    let valid = undo(&next, 2);
    assert_eq!(h.predict("brunch", "set", &valid)?["status"], "tested");
    h.submit("brunch", &valid, Lane::Interactive)?;
    for _ in 0..3 {
        assert!(h.step("brunch", false)?);
    }
    h.db.execute("UPDATE draft_base SET prior=x'FF'", [])?;
    assert!(h.view("brunch", "set", 0)?.get("undo").is_none());
    assert_eq!(h.predict("brunch", "set", &valid)?["error"], "NoHistory");
    assert_eq!(send(&mut h, &valid)?["error"], "NoHistory");
    assert_eq!(h.projection("brunch", "set")?, current);
    h.db.execute("UPDATE draft_base SET prior=?", [original.to_string()])?;
    assert_eq!(send(&mut h, &valid)?["error"], "NoHistory");
    let valid = undo(&next, 2);
    assert_eq!(send(&mut h, &valid)?["status"], "committed");
    assert_eq!(send(&mut h, &undo(&valid, 3))?["error"], "NoHistory");
    assert_eq!(h.projection("brunch", "set")?, original);
    let publish = cmd("Publish", json!({}), 3);
    send(&mut h, &publish)?;
    assert_eq!(send(&mut h, &undo(&publish, 4))?["error"], "NoHistory");
    let manifest = h.projection("brunch", "set")?["published"]["manifest"].clone();
    let cue = cmd(
        "Cue",
        json!({"slot":"slot-glass","manifest":manifest,"preview":4,"sequence":0}),
        4,
    );
    send(&mut h, &cue)?;
    let staged = h.projection("brunch", "set")?;
    assert_eq!(send(&mut h, &undo(&cue, 5))?["error"], "NoHistory");
    assert_eq!(h.projection("brunch", "set")?, staged);
    assert_eq!(count(&h, "events")?, 5);
    assert_eq!(count(&h, "intents")?, 5);
    println!("Forged, competing, corrupted and non-draft reversals rejected.");
    Ok(())
}
#[test]
fn undo_fields() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    for (i, (field, value)) in [("gainTenthsDb", json!(0)), ("mute", json!(false))]
        .into_iter()
        .enumerate()
    {
        let save = cmd(
            "SaveScene",
            json!({"layer":"slot","slot":"slot-glass","line":"brunch.guitar","field":field,"value":value}),
            i as i64,
        );
        send(&mut h, &save)?;
    }
    let before = h.projection("brunch", "set")?;
    let remove = cmd("Remove", json!({"slot":"slot-glass"}), 2);
    send(&mut h, &remove)?;
    let rev = cmd("UndoDraft", json!({"operation":remove.operation_id}), 3);
    assert_eq!(send(&mut h, &rev)?["status"], "committed");
    assert_eq!(h.projection("brunch", "set")?, before);
    let cut = cmd("RemoveWord", json!({"song":"glass","word":"glass.w1"}), 4);
    send(&mut h, &cut)?;
    assert_eq!(
        h.projection("brunch", "set")?["orphans"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let restore = cmd("UndoDraft", json!({"operation":cut.operation_id}), 5);
    send(&mut h, &restore)?;
    let restored = h.projection("brunch", "set")?;
    assert_eq!(restored["orphans"], json!([]));
    assert_eq!(restored["charts"]["glass"]["revision"], 3);
    assert_eq!(
        restored["charts"]["glass"]["words"],
        before["charts"]["glass"]["words"]
    );
    assert_eq!(restored["charts"]["glass"]["chords"]["glass.w1"], "G");
    assert_eq!(h.replay("brunch", "set", 10)?["state"], before);
    assert_eq!(h.replay("brunch", "set", i64::MAX)?["state"], restored);
    println!(
        "Original slot, position, zero gain, false mute and G anchor restored. Chart advanced to r3."
    );
    Ok(())
}
#[test]
fn pinned_change() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let c = edit();
    let before = h.projection("brunch", "set")?;
    let receipt = send(&mut h, &c)?;
    let after = h.projection("brunch", "set")?;
    let row = h.view("brunch", "set", 0)?["trace"][4].clone();
    assert_eq!(row["step"], "committed");
    assert_eq!(row["operation_id"], receipt["operation_id"]);
    assert_eq!(row["revision"], 1);
    for i in 1..=24 {
        let mut next = edit();
        next.expected_revision = i;
        assert_eq!(send(&mut h, &next)?["digest"], receipt["digest"]);
    }
    drop(h);
    let mut h = fixtures(&tmp.0)?;
    let live = h.view("brunch", "set", 0)?;
    assert_eq!(live["revision"], 25);
    assert!(live["trace"][0]["cursor"].as_i64() > row["cursor"].as_i64());
    let writes = h.db.total_changes();
    let pair = h.compare(
        "brunch",
        "set",
        row["cursor"].as_i64().unwrap(),
        row["pin"].as_str().unwrap(),
    )?;
    assert_eq!(pair["before"], before);
    assert_eq!(pair["after"], after);
    assert_eq!(pair["event"], row);
    assert_eq!(pair["effects"], 0);
    assert_eq!(h.view("brunch", "set", 0)?, live);
    assert_eq!(writes, h.db.total_changes());
    println!("Exact revision 0 to 1 after restart, 120 newer rows, zero writes.");
    Ok(())
}
#[test]
fn reject_change() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let cmd = edit();
    send(&mut h, &cmd)?;
    let mut next = edit();
    next.expected_revision = 1;
    send(&mut h, &next)?;
    let view = h.view("brunch", "set", 0)?;
    let row = &view["trace"][9];
    let cursor = row["cursor"].as_i64().unwrap();
    let pin = row["pin"].as_str().unwrap();
    assert!(view["trace"][8].get("pin").is_none());
    for (scope, target, index, token) in [
        ("home", "room", cursor, pin),
        ("brunch", "logic", cursor, pin),
        ("brunch", "set", cursor - 5, pin),
        ("brunch", "set", cursor - 1, pin),
        ("brunch", "set", cursor + 1, pin),
        ("brunch", "set", cursor, "invalid"),
    ] {
        let writes = h.db.total_changes();
        assert_eq!(
            h.compare(scope, target, index, token)?,
            json!({"error":"HistoryMismatch"})
        );
        assert_eq!(writes, h.db.total_changes());
    }
    for sql in [
        "UPDATE trace SET op='substitute' WHERE cursor=10",
        "UPDATE trace SET rev=9 WHERE cursor=10",
        "UPDATE trace SET action='Other' WHERE cursor=10",
        "UPDATE events SET digest='wrong' WHERE cursor=10",
        "UPDATE events SET digest='wrong' WHERE cursor=5",
        "UPDATE work SET state_hash='wrong' WHERE result_rev=2",
        "UPDATE work SET input='{}' WHERE result_rev=1",
        "DELETE FROM events WHERE cursor=10",
    ] {
        h.db.execute_batch("SAVEPOINT damage")?;
        assert_eq!(h.db.execute(sql, [])?, 1);
        let writes = h.db.total_changes();
        let result = h.compare("brunch", "set", cursor, pin);
        assert!(result.is_err() || result? == json!({"error":"HistoryMismatch"}));
        assert_eq!(writes, h.db.total_changes());
        h.db.execute_batch("ROLLBACK TO damage; RELEASE damage")?;
    }
    assert_eq!(h.compare("brunch", "set", cursor, pin)?["event"], *row);
    println!("Six invalid references and eight journal changes produced no state or writes.");
    Ok(())
}
#[test]
fn scenes() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let copy = cmd("Duplicate", json!({"slot":"slot-glass"}), 0);
    let id = copy.operation_id.to_string();
    assert_eq!(send(&mut h, &copy)?["status"], "committed");
    let def = |field: &str, value: Value| json!({"layer":"show","line":"brunch.guitar","field":field,"value":value});
    let patch = |field: &str, value: Value| json!({"layer":"slot","slot":id,"line":"brunch.guitar","field":field,"value":value});
    let save = |payload: Value, rev| cmd("SaveScene", payload, rev);
    for (i, payload) in [
        def("gainTenthsDb", json!(-180)),
        def("mute", json!(true)),
        patch("gainTenthsDb", json!(0)),
        patch("mute", json!(false)),
    ]
    .into_iter()
    .enumerate()
    {
        let c = save(payload, i as i64 + 1);
        let expected = h.predict("brunch", "set", &c)?;
        assert_eq!(send(&mut h, &c)?["digest"], expected["digest"]);
    }
    let mut no_value = def("mute", Value::Null);
    no_value.as_object_mut().unwrap().remove("value");
    for invalid in [
        no_value,
        def("gainTenthsDb", json!(1)),
        def("gainTenthsDb", json!(-605)),
        def("gainTenthsDb", json!(-21)),
        def("gainTenthsDb", json!(false)),
        def("mute", json!(0)),
        def("masterMuted", json!(false)),
        def("route", json!("B")),
        json!({"layer":"show","slot":id,"line":"brunch.guitar","field":"mute","value":false}),
        json!({"layer":"slot","line":"brunch.guitar","field":"mute","value":false}),
        json!({"layer":"slot","slot":"gone","line":"brunch.guitar","field":"mute","value":false}),
        json!({"layer":"show","line":"master","field":"mute","value":false}),
    ] {
        assert_eq!(send(&mut h, &save(invalid, 5))?["status"], "rejected");
    }
    assert_eq!(
        send(&mut h, &cmd("Publish", json!({}), 5))?["error"],
        "UnknownProfile"
    );
    let publish = cmd("Publish", json!({"profile":"brunch.synthetic/1"}), 5);
    assert_eq!(send(&mut h, &publish)?["status"], "committed");
    let view = h.view("brunch", "set", 0)?;
    let pinned = &view["state"]["published"];
    let body = &pinned["body"];
    assert_eq!(body["schema"], "bandplan.show/2");
    assert_eq!(pinned["manifest"], hash(body));
    assert_eq!(
        body["mix"],
        json!({"defaults":{"brunch.guitar":{"gainTenthsDb":-180,"mute":true}},
        "slots":{(id.clone()):{"brunch.guitar":{"gainTenthsDb":0,"mute":false}}}})
    );
    assert_eq!(
        send(&mut h, &save(patch("gainTenthsDb", Value::Null), 6))?["status"],
        "committed"
    );
    drop(h);
    let mut h = fixtures(&tmp.0)?;
    let state = h.view("brunch", "set", 0)?["state"].clone();
    assert_eq!(
        state["slots"][2]["mix"],
        json!({"brunch.guitar":{"mute":false}})
    );
    assert_eq!(state["published"], *pinned);
    assert_eq!(h.replay("brunch", "set", i64::MAX)?["state"], state);
    assert_eq!(
        send(&mut h, &save(patch("mute", Value::Null), 7))?["status"],
        "committed"
    );
    assert!(
        h.view("brunch", "set", 0)?["state"]["slots"][2]
            .get("mix")
            .is_none()
    );
    assert_eq!(
        send(&mut h, &save(def("mute", Value::Null), 8))?["status"],
        "committed"
    );
    assert_eq!(
        send(&mut h, &save(def("gainTenthsDb", Value::Null), 9))?["status"],
        "committed"
    );
    assert_eq!(
        send(&mut h, &cmd("Publish", json!({}), 10))?["status"],
        "committed"
    );
    let fresh = h.view("brunch", "set", 0)?;
    assert_eq!(
        fresh["state"]["published"]["body"]["schema"],
        "bandplan.show/1"
    );
    assert!(fresh["state"].get("mix").is_none());
    assert_eq!(
        h.replay("brunch", "set", i64::MAX)?["state"],
        fresh["state"]
    );
    Ok(())
}

#[test]
fn receipt_binding() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let first = edit();
    let op = first.operation_id.to_string();
    let input = hash(&json!(first));
    assert_eq!(h.predict("brunch", "set", &first)?["input"], input);
    let pending = h.submit("brunch", &first, Lane::Interactive)?;
    assert_eq!(pending["status"], "accepted");
    assert_eq!(pending["input"], input);
    assert!(h.get_receipt("home", &op)?.is_null());
    h.drain("brunch")?;
    drop(h);
    let mut h = fixtures(&tmp.0)?;
    let done = h.get_receipt("brunch", &op)?;
    assert_eq!(done["operation_id"], op);
    assert_eq!(done["target"], "set");
    assert_eq!(done["scope"], "brunch");
    assert_eq!(done["input"], input);
    assert_eq!(done["status"], "committed");
    assert_eq!(done["revision"], 1);
    assert_eq!(send(&mut h, &first)?, done);
    let mut changed = first.clone();
    changed.payload["wet"] = json!(25);
    assert_eq!(send(&mut h, &changed)?["error"], "OperationConflict");
    assert_eq!(h.get_receipt("brunch", &op)?, done);
    let stale = edit();
    let denied = send(&mut h, &stale)?;
    assert_eq!(denied["status"], "rejected");
    assert_eq!(denied["error"], "VersionConflict");
    assert_eq!(denied["input"], hash(&json!(stale)));
    assert_eq!(
        h.get_receipt("brunch", &stale.operation_id.to_string())?,
        denied
    );
    assert_eq!(h.view("brunch", "set", 0)?["revision"], 1);
    Ok(())
}

#[test]
fn expiry_boundary() -> Result<()> {
    // The 10-minute boundary is inclusive. Sample again at the last hop.
    for age in [599_999, 600_000, 600_001] {
        let scratch = Scratch::new();
        let mut h = fixtures(&scratch.0)?;
        h.clock.test_now_ms = Some(1_000_000);
        let c = edit();
        h.submit("brunch", &c, Lane::Interactive)?;
        for _ in 0..3 {
            assert!(h.step("brunch", false)?);
        }
        h.clock.test_now_ms = Some(1_000_000 + age);
        h.drain("brunch")?;
        let r = h.get_receipt("brunch", &c.operation_id.to_string())?;
        let fresh = age < 600_000;
        assert_eq!(r["status"], if fresh { "committed" } else { "expired" });
        assert_eq!(r["revision"], i64::from(fresh));
        assert_eq!(count(&h, "events")?, i64::from(fresh));
        assert_eq!(count(&h, "intents")?, i64::from(fresh));
    }
    let scratch = Scratch::new();
    let mut h = fixtures(&scratch.0)?;
    h.clock.test_now_ms = Some(1_000_000);
    send(&mut h, &cmd("Publish", json!({}), 0))?;
    let before = h.projection("brunch", "set")?;
    let cue = cmd(
        "Cue",
        json!({"slot":"slot-cedar","manifest":before["published"]["manifest"],"preview":1,"sequence":0}),
        1,
    );
    assert_eq!(h.predict("brunch", "set", &cue)?["status"], "tested");
    h.submit("brunch", &cue, Lane::Stage)?;
    h.clock.test_now_ms = Some(1_600_000);
    h.drain("brunch")?;
    assert_eq!(
        h.get_receipt("brunch", &cue.operation_id.to_string())?["error"],
        "Expired"
    );
    assert_eq!(h.projection("brunch", "set")?, before);
    Ok(())
}

#[test]
fn expiry_restart() -> Result<()> {
    for hops in 0..4 {
        let scratch = Scratch::new();
        let c = edit();
        let op = c.operation_id.to_string();
        let mut h = fixtures(&scratch.0)?;
        h.clock.test_now_ms = Some(10_000_000);
        h.submit("brunch", &c, Lane::Interactive)?;
        for _ in 0..hops {
            assert!(h.step("brunch", false)?);
        }
        h.control("brunch", true, None)?;
        h.clock.test_now_ms = Some(10_599_999);
        assert_eq!(
            h.submit("brunch", &c, Lane::Interactive)?["status"],
            "accepted"
        );
        drop(h);
        let mut h = fixtures(&scratch.0)?;
        h.clock.test_now_ms = Some(10_600_000);
        assert_eq!(h.get_receipt("brunch", &op)?["status"], "accepted");
        h.control("brunch", false, Some("SetReverb"))?;
        h.drain("brunch")?;
        let receipt = h.get_receipt("brunch", &op)?;
        assert_eq!(receipt["status"], "expired");
        assert_eq!(receipt["phase"], "expired");
        assert_eq!(receipt["error"], "Expired");
        assert_eq!(receipt["revision"], 0);
        drop(h);
        let mut h = fixtures(&scratch.0)?;
        assert_eq!(send(&mut h, &c)?, receipt);
        let view = h.view("brunch", "set", 0)?;
        assert_eq!(view["quarantine"]["latest"][0]["operation_id"], op);
        assert_eq!(view["pending"], 0);
        assert_eq!(view["state"], crate::band::initial());
        assert_eq!(view["trace"].as_array().unwrap().len(), hops + 2);
        assert_eq!(view["trace"][hops + 1]["step"], "expired");
        for table in ["events", "intents", "draft_base"] {
            assert_eq!(count(&h, table)?, 0);
        }
        assert_eq!(count(&h, "audit")?, 1);
        assert_eq!(h.replay("brunch", "set", i64::MAX)?["revision"], 0);
        let mut changed = c.clone();
        changed.payload["wet"] = json!(32);
        assert_eq!(send(&mut h, &changed)?["error"], "OperationConflict");
    }
    Ok(())
}

#[test]
fn expiry_wait() -> Result<()> {
    let scratch = Scratch::new();
    let mut h = fixtures(&scratch.0)?;
    h.clock.test_now_ms = Some(10_000_000);
    let older = edit();
    let fresh = edit();
    let old_id = older.operation_id.to_string();
    let new_id = fresh.operation_id.to_string();
    h.submit("brunch", &older, Lane::Interactive)?;
    h.clock.test_now_ms = Some(10_500_000);
    h.submit("brunch", &fresh, Lane::Interactive)?;
    for (a, b) in [(&old_id, &new_id), (&new_id, &old_id)] {
        h.db.execute("INSERT INTO waits VALUES('brunch',?,?,20)", [a, b])?;
    }
    assert!(!h.step("brunch", false)?);
    h.clock.test_now_ms = Some(10_600_000);
    h.drain("home")?;
    assert_eq!(h.get_receipt("brunch", &old_id)?["status"], "accepted");
    h.drain("brunch")?;
    assert_eq!(h.get_receipt("brunch", &old_id)?["status"], "expired");
    assert_eq!(h.get_receipt("brunch", &new_id)?["status"], "committed");
    assert_eq!(count(&h, "waits")?, 0);
    assert_eq!(count(&h, "intents")?, 1);
    // A local clock rollback must not extend a command's life.
    let c = cmd("SetReverb", json!({"slot":"slot-glass","wet":34}), 1);
    h.submit("brunch", &c, Lane::Interactive)?;
    h.clock.test_now_ms = Some(10_599_999);
    h.drain("brunch")?;
    assert_eq!(
        h.get_receipt("brunch", &c.operation_id.to_string())?["error"],
        "ClockInvalid"
    );
    assert_eq!(count(&h, "intents")?, 1);
    // Reopen the previous table shape with a queued edit and an existing receipt.
    h.control("brunch", true, None)?;
    let pending = cmd("SetReverb", json!({"slot":"slot-glass","wet":49}), 1);
    h.submit("brunch", &pending, Lane::Interactive)?;
    h.db.execute_batch("ALTER TABLE work DROP COLUMN admitted_ms")?;
    drop(h);
    let mut h = fixtures(&scratch.0)?;
    h.control("brunch", false, None)?;
    h.drain("brunch")?;
    assert_eq!(
        h.get_receipt("brunch", &pending.operation_id.to_string())?["status"],
        "committed"
    );
    assert_eq!(h.get_receipt("brunch", &old_id)?["status"], "expired");
    assert_eq!(count(&h, "intents")?, 2);
    Ok(())
}

#[path = "annotation_checks.rs"]
mod annotation_checks;
#[test]
fn annotation_target() -> Result<()> {
    annotation_checks::target()
}
#[test]
fn annotation_copy() -> Result<()> {
    annotation_checks::copy()
}
#[test]
fn annotation_guard() -> Result<()> {
    annotation_checks::guard()
}

#[path = "chord_checks.rs"]
mod chord_checks;
#[test]
fn chord_target() -> Result<()> {
    chord_checks::target()
}
#[test]
fn chord_repeat() -> Result<()> {
    chord_checks::repeat()
}
#[test]
fn chord_guard() -> Result<()> {
    chord_checks::guard()
}

#[test]
fn setnote_target() -> Result<()> {
    annotation_checks::set_target()
}
#[test]
fn setnote_repair() -> Result<()> {
    annotation_checks::set_repair()
}
#[test]
fn setnote_guard() -> Result<()> {
    annotation_checks::set_guard()
}

#[path = "gig_note_checks.rs"]
mod gig_note_checks;
#[test]
fn gignote_target() -> Result<()> {
    gig_note_checks::target()
}
#[test]
fn gignote_guard() -> Result<()> {
    gig_note_checks::guard()
}
#[test]
fn gignote_undo() -> Result<()> {
    gig_note_checks::undo_history()
}

#[path = "sealed_checks.rs"]
mod sealed_checks;
#[test]
fn sealed_actor() -> Result<()> {
    sealed_checks::actor()
}
#[test]
fn sealed_guard() -> Result<()> {
    sealed_checks::guard()
}
#[test]
fn sealed_restart() -> Result<()> {
    sealed_checks::restart()
}
#[test]
fn mail_format() -> Result<()> {
    sealed_checks::format()
}

#[path = "logic_checks.rs"]
mod logic_checks;
#[test]
fn logic_paths() -> Result<()> {
    logic_checks::paths()
}
#[test]
fn logic_guards() -> Result<()> {
    logic_checks::guards()
}
#[test]
fn logic_journal() -> Result<()> {
    logic_checks::journal()
}

#[path = "state_checks.rs"]
mod state_checks;
#[test]
fn logic_state() -> Result<()> {
    state_checks::state()
}
#[test]
fn logic_rollback() -> Result<()> {
    state_checks::rollback()
}
#[test]
fn logic_interrupt() -> Result<()> {
    state_checks::interrupt()
}
