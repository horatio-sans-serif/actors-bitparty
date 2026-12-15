//! An independent test. The mixed-load test and Studio keep SQLite's normal callback.
use super::*;
use rusqlite::{hooks::Wal, wal::CheckpointMode};
use serde::Serialize;
use std::sync::{Arc, Mutex};

const N: i64 = 2048;
type Stamp = [u64; 2]; // Wall ns since start and CPU ns charged to this thread.

pub(super) fn thread_cpu() -> rusqlite::Result<u64> {
    let mut cpu = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the timespec is writable, correctly aligned and valid for this call.
    if unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut cpu) } != 0 {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(cpu.tv_sec as u64 * 1_000_000_000 + cpu.tv_nsec as u64)
}

pub(super) fn stamp(start: Instant) -> rusqlite::Result<Stamp> {
    let cpu = thread_cpu()?;
    Ok([start.elapsed().as_nanos() as u64, cpu])
}

#[derive(Serialize)]
struct Checkpoint {
    begin: Stamp,
    end: Stamp,
    log: i32,
    copied: i32,
}

#[derive(Serialize)]
struct Observation {
    pages: i32,
    hook: Stamp,
    checkpoint: Option<Checkpoint>,
}

pub fn run() -> Result<()> {
    let scratch = Scratch::new();
    let mut h = fixtures(&scratch.0)?;
    let mode: String =
        h.db.query_row("PRAGMA journal_mode", [], |row| row.get(0))?;
    let sync: i32 = h.db.query_row("PRAGMA synchronous", [], |row| row.get(0))?;
    let threshold: i32 =
        h.db.query_row("PRAGMA wal_autocheckpoint", [], |row| row.get(0))?;
    assert_eq!(mode, "wal");
    assert_eq!(sync, 2);
    assert!(threshold > 0);
    let observed = Arc::new(Mutex::new(None));
    let sink = observed.clone();
    let mut samples = Vec::with_capacity(N as usize * 5);
    let start = Instant::now();
    // Registering a WAL hook replaces SQLite's automatic hook. Issue the same
    // passive checkpoint at the original threshold only on this private connection.
    h.db.wal_hook(Some(move |wal: &mut Wal, pages| {
        let hook = stamp(start)?;
        let checkpoint = if pages >= threshold {
            let begin = stamp(start)?;
            let (log, copied) = wal.checkpoint_v2(CheckpointMode::PASSIVE)?;
            Some(Checkpoint {
                begin,
                end: stamp(start)?,
                log,
                copied,
            })
        } else {
            None
        };
        if sink
            .lock()
            .unwrap()
            .replace(Observation {
                pages,
                hook,
                checkpoint,
            })
            .is_some()
        {
            return Err(rusqlite::Error::InvalidQuery);
        }
        Ok(())
    }))?;
    for rev in 0..N {
        let mut c = cmd("SetTarget", json!({"degrees": 15 + rev % 14}), rev);
        c.scope_id = "home".into();
        c.target_actor_id = "room".into();
        c.exchange_id = "home.exchange".into();
        for phase in 0..5 {
            let begin = stamp(start)?;
            if phase == 0 {
                let receipt = h.submit("home", &c, Lane::Interactive)?;
                assert_eq!(receipt["status"], "accepted");
            } else {
                assert!(h.step("home", false)?);
            }
            let end = stamp(start)?;
            let data = observed
                .lock()
                .unwrap()
                .take()
                .ok_or("missing WAL callback")?;
            if let Some(cp) = &data.checkpoint {
                assert_eq!((cp.log, cp.copied), (data.pages, data.pages));
            }
            samples.push((rev, phase, begin, data, end));
        }
        let receipt = h.get_receipt("home", &c.operation_id.to_string())?;
        assert_eq!(receipt["status"], "committed");
        assert_eq!(receipt["revision"], rev + 1);
    }
    let sync_after: i32 = h.db.query_row("PRAGMA synchronous", [], |row| row.get(0))?;
    assert_eq!(sync_after, sync);
    assert_eq!(count(&h, "events")?, N);
    assert_eq!(count(&h, "intents")?, N);
    assert_eq!(count(&h, "trace")?, 5 * N);
    let paired: i64 = h.db.query_row(
        "SELECT count(*) FROM events e JOIN intents i USING(scope, target, op, rev)
         JOIN work w USING(scope, target, op)
         WHERE e.scope='home' AND e.target='room' AND w.phase=4 AND w.result_rev=e.rev
         AND w.state_hash=e.digest AND w.outcome IS NULL",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(paired, N);
    let digest = hash(&h.projection("home", "room")?);
    drop(h);
    let mut h = fixtures(&scratch.0)?;
    let replay = h.replay("home", "room", i64::MAX)?;
    assert_eq!(replay["revision"], N);
    assert_eq!(replay["effects"], 0);
    assert_eq!(replay["digest"], digest);
    assert_eq!(hash(&h.projection("home", "room")?), digest);
    if let Some(file) = env::var_os("STUDIO_LOAD_TRACE") {
        let report = json!({"commands":N,"mode":mode,"sync":[sync,sync_after],"threshold":threshold,
            "sqlite":rusqlite::version(),"paired":paired,"digest":digest,"replay":replay,
            "samples":samples});
        fs::write(
            PathBuf::from(file).with_file_name("writer.json"),
            serde_json::to_vec(&report)?,
        )?;
    }
    Ok(())
}
