//! Test-only control-store experiment. Studio's release worker retains ordinary
//! SQLite automatic checkpoints. This adapter has ONE foreground writer.
use super::*;
use rusqlite::{Connection, OpenFlags, hooks::Wal};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering::SeqCst},
    mpsc::{self, SyncSender, TrySendError},
};
use std::thread;
use writer::stamp;

const LIMIT: u64 = 2_000;
const COUNT: i64 = 2_048;

fn integer(c: &Connection, sql: &str) -> Result<i64> {
    Ok(c.query_row(sql, [], |r| r.get(0))?)
}

fn full(c: &Connection) -> Result<i64> {
    assert_eq!(
        c.query_row("PRAGMA journal_mode", [], |r| r.get::<_, String>(0))?,
        "wal"
    );
    let sync = integer(c, "PRAGMA synchronous")?;
    assert_eq!(sync, 2);
    Ok(sync)
}

fn command(rev: i64) -> Command {
    let mut c = cmd("SetTarget", json!({"degrees":15+rev%14}), rev);
    c.scope_id = "home".into();
    c.exchange_id = "home.exchange".into();
    c.target_actor_id = "room".into();
    c.operation_id = Uuid::from_u128(0x60000 + rev as u128);
    c
}

type Copy = (u64, [u64; 2], [u64; 2], i32, i32, i32);
enum Request {
    Passive(u64),
    Fence(u64, mpsc::Sender<()>),
    Stop,
}
#[derive(Default)]
struct Watermark {
    writes: AtomicU64,
    copied: AtomicU64,
    pages: AtomicU64,
    offline: std::sync::atomic::AtomicBool,
}

// Never let an asynchronous scheduling error turn a committed write into
// a failed submit. A disconnected worker closes the next admission instead.
fn notify(tx: &SyncSender<Request>, state: &Watermark, ticket: u64) {
    if let Err(TrySendError::Disconnected(_)) = tx.try_send(Request::Passive(ticket)) {
        state.offline.store(true, SeqCst);
    }
}

struct Probe {
    state: Arc<Watermark>,
    tx: SyncSender<Request>,
    task: thread::JoinHandle<rusqlite::Result<Vec<Copy>>>,
    sync: i64,
}
impl Probe {
    fn open(h: &mut Host, dir: &Path, start: Instant) -> Result<Self> {
        let threshold = integer(&h.db, "PRAGMA wal_autocheckpoint")?;
        assert_eq!(threshold, 1000);
        let db = Connection::open_with_flags(
            dir.join("studio.sqlite"),
            OpenFlags::SQLITE_OPEN_READ_WRITE,
        )?;
        db.busy_timeout(Duration::ZERO)?;
        db.execute_batch("PRAGMA synchronous=FULL;")?;
        let sync = full(&db)?;
        let (tx, rx) = mpsc::sync_channel(1);
        let state = Arc::new(Watermark::default());
        let copied = state.clone();
        let task = thread::spawn(move || -> rusqlite::Result<Vec<Copy>> {
            let mut readings = Vec::new();
            while let Ok(request) = rx.recv() {
                let ticket = match request {
                    Request::Passive(n) | Request::Fence(n, _) => n,
                    Request::Stop => break,
                };
                let from = stamp(start)?;
                let (busy, log, pages): (i32, i32, i32) =
                    db.query_row("PRAGMA main.wal_checkpoint(PASSIVE)", [], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                    })?;
                let until = stamp(start)?;
                readings.push((ticket, from, until, busy, log, pages));
                // Do not release admissions for a newer write on an earlier result.
                if busy == 0 && log >= 0 && log == pages {
                    copied.copied.fetch_max(ticket, SeqCst);
                }
                if let Request::Fence(_, done) = request {
                    let _ = done.send(());
                }
            }
            Ok(readings)
        });
        let hook = tx.clone();
        let current = state.clone();
        h.db.wal_hook(Some(move |_: &mut Wal, frames| {
            let ticket = current.writes.fetch_add(1, SeqCst) + 1;
            // Notify on a new band of frames. A blocked reader otherwise
            // requests another copy on every commit above the threshold.
            let previous = current.pages.swap(frames as u64, SeqCst);
            if (frames as u64 / threshold as u64) > previous / threshold as u64 {
                notify(&hook, &current, ticket);
            }
            Ok(())
        }))?;
        Ok(Self {
            state,
            tx,
            task,
            sync,
        })
    }
    // Used only by the harness outside the timed calls to observe catch-up.
    fn fence(&self) -> Result<()> {
        let (tx, rx) = mpsc::channel();
        self.tx
            .send(Request::Fence(self.state.writes.load(SeqCst), tx))?;
        rx.recv_timeout(Duration::from_secs(15))?;
        Ok(())
    }
    fn blocked(&self) -> bool {
        let written = self.state.writes.load(SeqCst);
        if self.state.offline.load(SeqCst) || self.task.is_finished() {
            return true;
        }
        if self.state.pages.load(SeqCst) >= LIMIT && self.state.copied.load(SeqCst) < written {
            notify(&self.tx, &self.state, written);
            return true;
        }
        false
    }
    fn admit(&self, h: &mut Host, c: &Command) -> Result<Value> {
        if self.blocked() {
            // Reading an existing receipt takes priority over backpressure.
            let previous = h.get_receipt("home", &c.operation_id.to_string())?;
            if previous.is_null() {
                return Ok(
                    json!({"status":"rejected","error":"QueueFull","operation_id":c.operation_id}),
                );
            }
            if previous["input"] != hash(&json!(c)) {
                return Ok(
                    json!({"status":"rejected","error":"OperationConflict","operation_id":c.operation_id}),
                );
            }
            return Ok(previous);
        }
        h.submit("home", c, Lane::Interactive)
    }
    fn finish(self) -> Result<Vec<Copy>> {
        self.fence()?;
        assert_eq!(
            self.state.copied.load(SeqCst),
            self.state.writes.load(SeqCst)
        );
        self.tx.send(Request::Stop)?;
        Ok(self
            .task
            .join()
            .map_err(|_| "checkpoint worker panicked")??)
    }
}

fn save(name: &str, value: &Value) -> Result<()> {
    if let Some(path) = env::var_os("STUDIO_LOAD_TRACE") {
        fs::write(
            PathBuf::from(path).with_file_name(name),
            serde_json::to_vec(value)?,
        )?;
    }
    Ok(())
}

fn verify(h: &mut Host, n: i64) -> Result<Value> {
    assert_eq!(full(&h.db)?, 2);
    for table in ["work", "events", "intents"] {
        assert_eq!(count(h, table)?, n);
    }
    assert_eq!(count(h, "trace")?, n * 5);
    assert_eq!(integer(&h.db,"SELECT count(*) FROM events e JOIN intents i USING(scope,target,op,rev)
          JOIN work w USING(scope,target,op) WHERE w.phase=4 AND w.outcome IS NULL AND w.state_hash=e.digest AND w.result_rev=e.rev")?,n);
    let replay = h.replay("home", "room", i64::MAX)?;
    assert_eq!(replay["revision"], n);
    assert_eq!(replay["effects"], 0);
    assert_eq!(replay["digest"], hash(&h.projection("home", "room")?));
    let c = command(n - 1);
    let receipt = h.get_receipt("home", &c.operation_id.to_string())?;
    assert_eq!(receipt["digest"], replay["digest"]);
    assert_eq!(receipt, h.submit("home", &c, Lane::Interactive)?);
    assert_eq!(count(h, "events")?, n);
    Ok(replay)
}

fn trial(separate: bool) -> Result<Value> {
    let d = Scratch::new();
    let mut h = fixtures(&d.0)?;
    let sync = full(&h.db)?;
    let threshold = integer(&h.db, "PRAGMA wal_autocheckpoint")?;
    let start = Instant::now();
    let probe = if separate {
        Some(Probe::open(&mut h, &d.0, start)?)
    } else {
        None
    };
    let worker = probe.as_ref().map(|p| p.sync);
    let mut readings = Vec::new();
    let mut pauses = Vec::new();
    let mut ids = Vec::new();
    for rev in 0..COUNT {
        let c = command(rev);
        let mut points = [[0u64; 2]; 6];
        points[0] = stamp(start)?;
        let mut accepted = match &probe {
            Some(p) => p.admit(&mut h, &c)?,
            None => h.submit("home", &c, Lane::Interactive)?,
        };
        if let Some(p) = &probe
            && accepted["error"] == "QueueFull"
        {
            pauses.push(rev);
            p.fence()?;
            accepted = p.admit(&mut h, &c)?;
        }
        assert_eq!(accepted["status"], "accepted");
        points[1] = stamp(start)?;
        for point in &mut points[2..] {
            assert!(h.step("home", false)?);
            *point = stamp(start)?;
        }
        readings.push(points);
        let r = h.get_receipt("home", &c.operation_id.to_string())?;
        assert_eq!(r["revision"], rev + 1);
        ids.push((r["operation_id"].clone(), r["digest"].clone()));
    }
    let copies = if let Some(p) = probe {
        p.finish()?
    } else {
        Vec::new()
    };
    let end = stamp(start)?;
    let after = full(&h.db)?;
    drop(h);
    let mut restored = fixtures(&d.0)?;
    let replay = verify(&mut restored, COUNT)?;
    Ok(
        json!({"separate":separate,"journal":"wal","sync":[sync,after],"worker":worker,"threshold":threshold,
        "readings":readings,"copies":copies,"completed":end,"pauses":pauses,"outcomes":hash(&json!(ids)),"replay":replay}),
    )
}

pub fn compare() -> Result<()> {
    let mut runs = Vec::new();
    for separate in [false, true, true, false] {
        let data = trial(separate)?;
        if let Some(first) = runs.first() {
            let reference: &Value = first;
            assert_eq!(data["replay"], reference["replay"]);
            assert_eq!(data["outcomes"], reference["outcomes"]);
        }
        println!(
            "Background={separate} elapsed_ns={} checkpoints={} pauses={}",
            data["completed"][0],
            data["copies"].as_array().unwrap().len(),
            data["pauses"].as_array().unwrap().len()
        );
        runs.push(data);
    }
    save(
        "checkpoint-abba.json",
        &json!({"runs":runs,"sqlite":rusqlite::version()}),
    )
}

fn pinned(path: &Path, kill: bool) -> Result<Value> {
    let mut h = fixtures(path)?;
    // Put just the empty fixture on disk before the reader fixes its snapshot.
    // The main-file-only control must have the schema but none of the edits.
    let baseline: (i64, i64, i64) = h.db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    })?;
    assert_eq!(baseline, (0, 0, 0));
    let file = path.join("studio.sqlite-wal");
    let reader =
        Connection::open_with_flags(path.join("studio.sqlite"), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    reader.execute_batch("BEGIN")?;
    let select = "SELECT rev FROM actors WHERE scope='home' AND id='room'";
    assert_eq!(integer(&reader, select)?, 0);
    let page_size = integer(&h.db, "PRAGMA page_size")? as u64;
    let probe = Probe::open(&mut h, path, Instant::now())?;
    let mut n = 0;
    let mut receipts = Vec::new();
    let mut high = Vec::new();
    let mut attempts = Vec::new();
    loop {
        let c = command(n);
        let accepted = probe.admit(&mut h, &c)?;
        if accepted["error"] == "QueueFull" {
            attempts.push(accepted);
            break;
        }
        assert_eq!(accepted["status"], "accepted");
        h.drain("home")?;
        let receipt = h.get_receipt("home", &c.operation_id.to_string())?;
        assert_eq!(receipt["status"], "committed");
        receipts.push(receipt);
        high.push(probe.state.pages.load(SeqCst));
        n += 1;
        assert!(n < 500);
    }
    probe.fence()?;
    assert!(*high.last().unwrap() >= LIMIT);
    let before = fs::metadata(&file)?.len();
    let changes = h.db.total_changes();
    let c = command(n);
    for _ in 0..15 {
        attempts.push(probe.admit(&mut h, &c)?);
    }
    for r in &attempts {
        assert_eq!(r["error"], "QueueFull");
        assert_eq!(r["operation_id"], c.operation_id.to_string());
    }
    let mut last = command(n - 1);
    assert_eq!(probe.admit(&mut h, &last)?, receipts[n as usize - 1]);
    last.payload["degrees"] = json!(31);
    assert_eq!(probe.admit(&mut h, &last)?["error"], "OperationConflict");
    assert_eq!(integer(&reader, select)?, 0);
    assert_eq!(integer(&h.db, select)?, n);
    assert!(
        h.get_receipt("home", &c.operation_id.to_string())?
            .is_null()
    );
    let after = fs::metadata(&file)?.len();
    assert_eq!(before, after);
    assert!(after <= 32 + 2500 * (24 + page_size));
    assert_eq!(h.db.total_changes(), changes);
    for table in ["work", "events", "intents"] {
        assert_eq!(count(&h, table)?, n);
    }
    let mut record = json!({"count":n,"threshold":LIMIT,"pageBytes":page_size,"frames":high,"bytes":[before,after],
        "admitted":receipts,"rejections":attempts,"pinned":integer(&reader,select)?,
        "pending":integer(&h.db,"SELECT count(*) FROM work WHERE phase<4")?,
        "journal":"wal","writer":full(&h.db)?,"worker":probe.sync});
    if kill {
        fs::write(path.join("held.json"), serde_json::to_vec(&record)?)?;
        barrier("reader-pinned")?;
        return Err("child escaped barrier".into());
    }
    reader.execute_batch("ROLLBACK")?;
    probe.fence()?;
    assert_eq!(
        probe.state.copied.load(SeqCst),
        probe.state.writes.load(SeqCst)
    );
    assert_eq!(probe.admit(&mut h, &c)?["status"], "accepted");
    h.drain("home")?;
    let receipt = h.get_receipt("home", &c.operation_id.to_string())?;
    assert_eq!(receipt["revision"], n + 1);
    assert_eq!(probe.admit(&mut h, &c)?, receipt);
    record["resumed"] = receipt;
    record["reset"] = json!(probe.state.pages.load(SeqCst));
    assert!(record["reset"].as_u64().unwrap() < LIMIT);
    let checkpoints = probe.finish()?;
    assert!(checkpoints.iter().any(|c| c.4 > c.5 && c.4 >= 1000));
    record["checkpoints"] = json!(checkpoints);
    drop((reader, h));
    record["replay"] = verify(&mut fixtures(path)?, n + 1)?;
    Ok(record)
}

pub fn reader() -> Result<()> {
    let d = Scratch::new();
    let evidence = pinned(&d.0, false)?;
    println!(
        "Blocked at {} edits, {} WAL bytes across 16 refusals. Released and resumed once.",
        evidence["count"], evidence["bytes"][0]
    );
    save("checkpoint-reader.json", &evidence)
}

pub fn crash() -> Result<()> {
    if let Some(path) = env::var_os("STUDIO_TEST_DIR") {
        pinned(Path::new(&path), true)?;
        panic!("expected process interruption");
    }
    let d = Scratch::new();
    let mut child = Process::new(env::current_exe()?)
        .args(["--exact", "tests::checkpoint_kill"])
        .env("STUDIO_TEST_DIR", &d.0)
        .env("STUDIO_TEST_BOUNDARY", "reader-pinned")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    while !d.0.join("ready").exists() {
        if let Some(code) = child.try_wait()? {
            panic!("child exited {code}");
        }
        if start.elapsed() > Duration::from_secs(15) {
            child.kill()?;
            child.wait()?;
            panic!("no barrier");
        }
        thread::sleep(Duration::from_millis(4));
    }
    child.kill()?;
    let signal = child.wait()?.signal();
    assert_eq!(signal, Some(9));
    let mut data: Value = serde_json::from_slice(&fs::read(d.0.join("held.json"))?)?;
    let n = data["count"].as_i64().unwrap();
    assert_eq!(
        fs::metadata(d.0.join("studio.sqlite-wal"))?.len(),
        data["bytes"][0].as_u64().unwrap()
    );
    // The pinned reader started at revision zero. The main file alone must
    // lack the acknowledged changes. Read an isolated copy with no WAL.
    let control = Scratch::new();
    let bare = control.0.join("studio.sqlite");
    fs::copy(d.0.join("studio.sqlite"), &bare)?;
    let conn = Connection::open(&bare)?;
    let prior = integer(
        &conn,
        "SELECT rev FROM actors WHERE scope='home' AND id='room'",
    )?;
    assert_eq!(prior, 0);
    let mut h = fixtures(&d.0)?;
    data["mainOnly"] = json!(prior);
    data["signal"] = json!(signal);
    data["replay"] = verify(&mut h, n)?;
    let mut recovered = Vec::new();
    for (i, expected) in data["admitted"].as_array().unwrap().iter().enumerate() {
        let cmd = command(i as i64);
        let r = h.get_receipt("home", &cmd.operation_id.to_string())?;
        assert_eq!(r, *expected);
        assert_eq!(r, h.submit("home", &cmd, Lane::Interactive)?);
        recovered.push(r);
    }
    data["recovered"] = json!(recovered);
    assert_eq!(count(&h, "events")?, n);
    let c = command(n);
    assert!(
        h.get_receipt("home", &c.operation_id.to_string())?
            .is_null()
    );
    assert_eq!(
        h.submit("home", &c, Lane::Interactive)?["status"],
        "accepted"
    );
    h.drain("home")?;
    data["resumed"] = h.get_receipt("home", &c.operation_id.to_string())?;
    drop(h);
    data["after"] = verify(&mut fixtures(&d.0)?, n + 1)?;
    println!(
        "SIGKILL with pinned reader. Main file r{prior}, recovered {n} exact receipts from WAL. One new position after restart."
    );
    save("checkpoint-kill.json", &data)
}
