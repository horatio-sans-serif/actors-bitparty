//! Test-only observation of the stock single-writer path. No WAL hook.
use super::*;
use rusqlite::Connection;
use writer::thread_cpu;

type Settings = (String, i32, i32);
fn settings(db: &Connection) -> Result<Settings> {
    Ok((
        db.query_row("PRAGMA journal_mode", [], |r| r.get(0))?,
        db.query_row("PRAGMA synchronous", [], |r| r.get(0))?,
        db.query_row("PRAGMA wal_autocheckpoint", [], |r| r.get(0))?,
    ))
}

fn frames(db: &Connection) -> Result<(i32, i32)> {
    // Caller checks the runtime version first. Older SQLite versions can treat
    // unknown mode names as PASSIVE and silently checkpoint the database.
    let (busy, log, copied): (i32, i32, i32) = db
        .prepare_cached("PRAGMA main.wal_checkpoint(NOOP)")?
        .query_row([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    assert_eq!(busy, 0);
    assert!(0 <= copied && copied <= log);
    Ok((log, copied))
}

type Write = (String, u8, u64, u64, u64, u64, i32, i32, u64);
pub(crate) struct Recorder {
    origin: Instant,
    settings: Settings,
    initial: (i32, i32),
    writes: Vec<Write>,
}

impl Recorder {
    pub fn new(db: &Connection, origin: Instant) -> Result<Self> {
        if rusqlite::version_number() < 3_051_000 {
            return Err("NOOP frame sampling requires SQLite 3.51+".into());
        }
        let settings = settings(db)?;
        assert_eq!(settings, ("wal".into(), 2, 1000));
        Ok(Self {
            origin,
            settings,
            initial: frames(db)?,
            writes: Vec::with_capacity(50_000),
        })
    }

    pub fn record(
        &mut self,
        db: &Connection,
        op: &str,
        phase: u8,
        begin: (Instant, u64),
        end: Instant,
    ) -> Result<()> {
        let cpu = thread_cpu()?;
        let (pages, copied) = frames(db)?;
        let ns = |t: Instant| t.duration_since(self.origin).as_nanos() as u64;
        let sampled = ns(Instant::now());
        self.writes.push((
            op.to_string(),
            phase,
            ns(begin.0),
            ns(end),
            begin.1,
            cpu,
            pages,
            copied,
            sampled,
        ));
        Ok(())
    }

    pub fn save(self, db: &Connection, path: &Path) -> Result<()> {
        assert_eq!(self.writes.len(), 50_000);
        let after = settings(db)?;
        assert_eq!(self.settings, after);
        fs::write(
            path.with_file_name("mixed-writer.json"),
            serde_json::to_vec(&json!({
                "sqlite":rusqlite::version(), "settings":[self.settings,after],
                "initial":self.initial, "writes":self.writes,
            }))?,
        )?;
        Ok(())
    }
}

pub(crate) fn begin(enabled: bool) -> Result<(Instant, u64)> {
    let cpu = if enabled { thread_cpu()? } else { 0 };
    Ok((Instant::now(), cpu))
}

// Only this disposable calibration connection changes its commit hook. A
// regular commit hook runs before finalization and leaves WAL policy alone.
pub(super) fn controls() -> Result<()> {
    let temp = Scratch::new();
    let mut h = fixtures(&temp.0)?;
    let before = settings(&h.db)?;
    let origin = Instant::now();
    let mut rows = Vec::new();
    for label in ["sleep", "busy"] {
        h.db.commit_hook(Some(move || {
            if label == "sleep" {
                std::thread::sleep(Duration::from_millis(25));
            } else {
                let start = thread_cpu().unwrap();
                while thread_cpu().unwrap() - start < 25_000_000 {
                    std::hint::spin_loop();
                }
            }
            false
        }))?;
        let tx = h.db.transaction()?;
        assert_eq!(
            tx.execute("UPDATE control SET clock=clock+1 WHERE scope='home'", [])?,
            1
        );
        let (start, cpu) = begin(true)?;
        tx.commit()?;
        let end = Instant::now();
        let finish = thread_cpu()?;
        rows.push((
            label,
            start.duration_since(origin).as_nanos(),
            end.duration_since(origin).as_nanos(),
            cpu,
            finish,
        ));
    }
    assert_eq!(settings(&h.db)?, before);
    if let Some(path) = env::var_os("STUDIO_LOAD_TRACE") {
        fs::write(
            PathBuf::from(path).with_file_name("mixed-controls.json"),
            serde_json::to_vec(&rows)?,
        )?;
    }
    Ok(())
}
