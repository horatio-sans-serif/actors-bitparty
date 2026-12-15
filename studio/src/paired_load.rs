//! Time the real subscription separately from the original no-feed baseline.
//! Serialize the trace only after both stores are closed and reopened.
use super::*;
use host::feed::LocalFeed;
use rusqlite::{Connection, OpenFlags, params};
use std::collections::HashMap;

pub(crate) struct Span {
    pub op: Uuid,
    pub entered: Instant,
    pub writing: Instant,
    pub claimed: Instant,
    pub received: Instant,
    pub confirmed: Instant,
}

pub struct Run {
    feed: LocalFeed,
    duplicates: Vec<(Command, Lane)>,
}

fn receiver(path: &Path) -> Result<Connection> {
    Ok(Connection::open_with_flags(
        path.join("local-changes.sqlite"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?)
}

fn save(name: &str, record: &Value) -> Result<()> {
    if let Some(path) = env::var_os("STUDIO_LOAD_TRACE") {
        fs::write(
            PathBuf::from(path).with_file_name(name),
            serde_json::to_vec(record)?,
        )?;
    }
    Ok(())
}

fn install(h: &mut Host, scope: &str, i: usize) -> Result<()> {
    h.install(
        scope,
        &format!("room-{i}"),
        "thermostat/1",
        thermostat::initial(),
        thermostat::reduce,
    )
}

type Outcome = (usize, i64, String, u128);
type Request = (u8, Instant, Instant, Instant);
impl Run {
    pub fn new(h: &mut Host, path: &Path) -> Result<Self> {
        let mut feed = LocalFeed::open(h, path)?;
        feed.timings = Some(Vec::with_capacity(10000));
        Ok(Self {
            feed,
            duplicates: Vec::with_capacity(1000),
        })
    }

    pub fn duplicate(&mut self, c: &Command, lane: Lane) {
        self.duplicates.push((c.clone(), lane));
    }

    pub fn flush(&mut self, h: &mut Host) -> Result<()> {
        assert!(self.feed.pass(h)?);
        Ok(())
    }

    pub fn verify(
        mut self,
        mut h: Host,
        path: &Path,
        origin: Instant,
        outcomes: Vec<Outcome>,
        requests: Vec<Request>,
    ) -> Result<()> {
        let mut deliveries: HashMap<_, _> = self
            .feed
            .timings
            .take()
            .unwrap()
            .into_iter()
            .map(|t| (t.op.to_string(), t))
            .collect();
        let steps = h.timings.take().unwrap();
        assert_eq!(steps.len(), 40000);
        let mut commits: HashMap<_, _> = steps
            .iter()
            .filter(|t| t.phase == 3)
            .map(|t| (t.op.clone(), t.finished))
            .collect();
        assert_eq!(deliveries.len(), 10000);
        assert_eq!(commits.len(), 10000);
        assert_eq!(requests.len(), 10000);
        assert_eq!(self.duplicates.len(), 1000);
        assert!(!self.feed.pass(&mut h)?);
        let mut retried = Vec::new();
        let before = h.db.total_changes();
        for (cmd, lane) in &self.duplicates {
            let id = cmd.operation_id.to_string();
            let original = h.get_receipt("load", &id)?;
            assert_eq!(original["status"], "committed");
            assert_eq!(original, h.submit("load", cmd, *lane)?);
            retried.push(id);
        }
        assert_eq!(before, h.db.total_changes());
        assert!(!self.feed.pass(&mut h)?);
        drop((self, h));

        let mut h = Host::open(path)?;
        for i in 0..100 {
            install(&mut h, "load", i)?;
        }
        let mut feed = LocalFeed::open(&mut h, path)?;
        assert!(!feed.pass(&mut h)?);
        for table in ["work", "events", "intents", "feed_outbox"] {
            assert_eq!(count(&h, table)?, 10000);
        }
        assert_eq!(count(&h, "feed_delay")?, 0);
        assert_eq!(count(&h, "trace")?, 50000);
        let db = receiver(path)?;
        let recipient: String = db.query_row("SELECT recipient FROM identity", [], |r| r.get(0))?;
        for store in [&h.db, &db] {
            assert_eq!(
                store.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))?,
                "ok"
            );
            assert!(!store.prepare("PRAGMA foreign_key_check")?.exists([])?);
        }
        assert_eq!(
            db.query_row("SELECT count(*) FROM received", [], |r| r.get::<_, i64>(0))?,
            10000
        );
        let counters = db
            .prepare("SELECT scope,actor,total FROM counters ORDER BY actor")?
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(counters.len(), 100);
        let mut sender=h.db.prepare("SELECT f.scope,f.target,f.ordinal,f.cursor,f.body,f.digest,f.receipt,f.stamp,f.attempts,e.digest
            FROM feed_outbox f JOIN events e ON (e.cursor,e.scope,e.target,e.op,e.rev)=(f.cursor,f.scope,f.target,f.op,f.ordinal)
            JOIN work w ON (w.scope,w.target,w.op,w.result_rev,w.state_hash)=(e.scope,e.target,e.op,e.rev,e.digest)
            WHERE f.scope='load' AND f.op=? AND f.state='confirmed' AND w.phase=4 AND w.outcome IS NULL")?;
        let mut saved=db.prepare("SELECT rowid,scope,actor,ordinal,body,digest,receipt,stamp FROM received WHERE scope='load' AND op=?")?;
        let mut rows = Vec::with_capacity(10000);
        let ns = |t: Instant| t.duration_since(origin).as_nanos() as u64;
        for ((i, rev, op, elapsed), (lane, start, admitted, read)) in
            outcomes.into_iter().zip(requests)
        {
            let t = deliveries.remove(&op).unwrap();
            let commit = commits.remove(&op).unwrap();
            assert_eq!(elapsed, read.duration_since(start).as_micros());
            let mut data = sender.query([&op])?;
            let a = data.next()?.ok_or("missing sender")?;
            let mut inbox = saved.query([&op])?;
            let b = inbox.next()?.ok_or("missing independent receipt")?;
            for (left, right) in [(0, 1), (1, 2), (2, 3), (4, 4), (5, 5), (6, 6), (7, 7)] {
                assert_eq!(a.get_ref(left)?, b.get_ref(right)?);
            }
            let position = b.get::<_, i64>(3)?;
            let attempts = a.get::<_, i64>(8)?;
            assert_eq!(position, rev + 1);
            assert_eq!(b.get::<_, String>(2)?, format!("room-{i}"));
            assert_eq!(attempts, 1);
            let digest = b.get::<_, String>(5)?;
            let notice: Value = serde_json::from_str(&b.get::<_, String>(4)?)?;
            assert_eq!(hash(&notice), digest);
            let receipt = b.get::<_, String>(6)?;
            let stamp = b.get::<_, String>(7)?;
            assert_eq!(hash(&json!([recipient, digest, receipt])), stamp);
            let times = [
                start,
                admitted,
                commit,
                read,
                t.entered,
                t.writing,
                t.claimed,
                t.received,
                t.confirmed,
            ]
            .map(ns);
            assert!(times.is_sorted());
            rows.push(json!([
                i,
                rev,
                op,
                lane,
                times,
                a.get::<_, i64>(3)?,
                a.get::<_, String>(9)?,
                position,
                b.get::<_, i64>(0)?,
                attempts,
                digest,
                receipt,
                stamp
            ]));
        }
        assert!(deliveries.is_empty() && commits.is_empty());

        // The driver has a single writer. Compare the observed order with the
        // durable trace after reopening both stores, before exporting any marks.
        // Admissions already have separate timestamps in paired.json.
        let mut query = h.db.prepare(
            "SELECT cursor,op,step FROM trace WHERE scope='load' AND step!='outbox' ORDER BY cursor"
        )?;
        let mut journal = query.query([])?;
        let mut measured = Vec::with_capacity(steps.len());
        let mut prior = origin;
        for step in steps {
            let event = journal.next()?.ok_or("missing paired trace row")?;
            let label = PHASES[usize::from(step.phase) + 1];
            assert_eq!(event.get::<_, String>(1)?, step.op);
            assert_eq!(event.get::<_, String>(2)?, label);
            assert!([prior, step.started, step.committing, step.finished].is_sorted());
            prior = step.finished;
            measured.push(json!([
                event.get::<_, i64>(0)?,
                step.op,
                label,
                ns(step.started),
                ns(step.committing),
                ns(step.finished)
            ]));
        }
        assert!(journal.next()?.is_none());
        save(
            "paired-steps.json",
            &json!({
                "schema":"paired-steps/1","recipient":recipient,"unit":"ns","steps":measured
            }),
        )?;
        println!(
            "Reopened 100 routes and checked 10000 paired notices, 1000 duplicate receipts, 0 waits and 0 extra calls."
        );
        save(
            "paired.json",
            &json!({"recipient":recipient,"counters":counters,"duplicates":retried,"rows":rows}),
        )
    }
}

fn delayed_command(h: &mut Host, scope: &str, i: usize, revision: i64) -> Result<()> {
    let mut c = cmd("SetTarget", json!({"degrees":19+revision}), revision);
    c.operation_id = Uuid::from_u128((1 + i * 2 + revision as usize) as u128);
    c.scope_id = scope.into();
    c.exchange_id = format!("{scope}.exchange");
    c.target_actor_id = format!("room-{i}");
    assert_eq!(
        h.submit(scope, &c, Lane::Interactive)?["status"],
        "accepted"
    );
    h.drain(scope)?;
    assert_eq!(
        h.get_receipt(scope, &c.operation_id.to_string())?["status"],
        "committed"
    );
    Ok(())
}

pub fn delayed() -> Result<()> {
    let dir = Scratch::new();
    let mut h = Host::open(&dir.0)?;
    for i in 0..100 {
        install(&mut h, "load", i)?;
    }
    install(&mut h, "other", 0)?;
    let mut f = LocalFeed::open(&mut h, &dir.0)?;
    h.clock.test_now_ms = Some(2_000_000);
    for rev in 0..2 {
        delayed_command(&mut h, "load", 0, rev)?;
    }
    let lock = Connection::open_with_flags(
        dir.0.join("local-changes.sqlite"),
        OpenFlags::SQLITE_OPEN_READ_WRITE,
    )?;
    lock.execute_batch("BEGIN IMMEDIATE")?;
    assert!(!f.pass(&mut h)?);
    lock.execute_batch("ROLLBACK")?;
    let wait = h.view("load", "room-0", 0)?["deliveryDelay"].clone();
    let due = wait["dueMs"].as_i64().unwrap();
    assert_eq!(wait["reason"], "Busy");
    h.clock.test_now_ms = Some(due - 1);
    for rev in 0..2 {
        delayed_command(&mut h, "other", 0, rev)?;
        for i in 1..100 {
            delayed_command(&mut h, "load", i, rev)?;
        }
        assert!(f.pass(&mut h)?);
    }
    assert!(!f.pass(&mut h)?);
    let held = lock.query_row("SELECT count(*) FROM received", [], |r| r.get::<_, i64>(0))?;
    assert_eq!(held, 200);
    assert_eq!(
        lock.query_row(
            "SELECT count(*) FROM received WHERE scope='load' AND actor='room-0'",
            [],
            |r| r.get::<_, i64>(0)
        )?,
        0
    );
    assert_eq!(h.db.query_row("SELECT count(*) FROM feed_outbox WHERE state='queued' AND attempts=0 AND scope='load' AND target='room-0'",[],|r|r.get::<_,i64>(0))?,2);
    h.clock.test_now_ms = Some(due);
    assert!(f.pass(&mut h)?);
    assert!(f.pass(&mut h)?);
    assert!(!f.pass(&mut h)?);
    let rows=lock.prepare("SELECT r.scope,r.actor,r.op,r.ordinal,r.receipt,c.total FROM received r JOIN counters c USING(scope,actor) ORDER BY r.rowid")?
        .query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,i64>(3)?,r.get::<_,String>(4)?,r.get::<_,i64>(5)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
    assert_eq!(rows.len(), 202);
    for (scope, actor, op, ordinal, receipt, total) in &rows {
        assert_eq!(*total, 2);
        assert_eq!(h.db.query_row("SELECT receipt FROM feed_outbox WHERE scope=? AND target=? AND op=? AND ordinal=? AND attempts=1 AND state='confirmed'",
           params![scope,actor,op,ordinal],|r|r.get::<_,String>(0))?,*receipt);
    }
    assert_eq!(count(&h, "feed_delay")?, 1);
    println!(
        "Another 100 routes delivered two changes each before the blocked route resumed, including reused IDs in a second scope."
    );
    save(
        "paused-route.json",
        &json!({"clockMs":due-1,"wait":wait,"before":held,"releaseMs":due,"rows":rows}),
    )
}
