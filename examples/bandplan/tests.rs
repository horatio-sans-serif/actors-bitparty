use super::*;

#[test]
fn reopen_replays_one_effect_for_two_attempts() -> Result<()> {
    let dir = Scratch::new()?;
    let report = demonstrate(&dir.0)?;
    assert_eq!(report.attempts, 2);
    assert_eq!(report.effects, 1);
    Ok(())
}

#[test]
fn failed_transaction_discards_state_queue_and_receipt() -> Result<()> {
    let dir = Scratch::new()?;
    let db = SnapshotStore::open(&dir.0.join("plan.json"), Plan::new)?;
    let before = db.read()?;
    let result = db.update(|state| {
        state.submit(
            Uuid::new_v4(),
            Action::Edit {
                bpm: 92,
                leader: true,
            },
        )?;
        state.consume()?;
        Err::<(), _>(std::io::Error::other("before commit"))
    });
    assert!(result.is_err());
    drop(db);
    assert_eq!(
        SnapshotStore::open(&dir.0.join("plan.json"), Plan::new)?.read()?,
        before
    );
    Ok(())
}

#[test]
fn queued_commands_recover_in_order_and_validate_preview() -> Result<()> {
    let dir = Scratch::new()?;
    let app = Session::open(&dir.0)?;
    let id = Uuid::new_v4();
    app.submit(
        id,
        Action::Edit {
            bpm: 92,
            leader: true,
        },
    )?;
    app.submit(
        id,
        Action::Edit {
            bpm: 92,
            leader: true,
        },
    )?;
    assert!(
        app.submit(
            id,
            Action::Edit {
                bpm: 91,
                leader: true
            }
        )
        .is_err()
    );
    app.submit(Uuid::new_v4(), Action::Advance { preview: 0 })?;
    drop(app);
    let mut app = Session::open(&dir.0)?;
    app.command_tick()?;
    app.command_tick()?;
    let state = app.db.read()?;
    assert!(state.commands.is_empty());
    assert_eq!(state.receipts.len(), 2);
    assert_eq!(state.playing, 0);
    assert_eq!(state.pending.len(), 1);
    app.submit(
        Uuid::new_v4(),
        Action::Edit {
            bpm: 88,
            leader: false,
        },
    )?;
    app.command_tick()?;
    assert_eq!(app.db.read()?.songs[1].bpm, 92);
    app.submit(Uuid::new_v4(), Action::Advance { preview: 1 })?;
    app.command_tick()?;
    assert_eq!(app.db.read()?.playing, 1);
    Ok(())
}

#[test]
fn outbox_recovers_fifo_and_requires_committed_receiver_effect() -> Result<()> {
    let dir = Scratch::new()?;
    let mut app = Session::open(&dir.0)?;
    assert!(Session::open(&dir.0).is_err());
    for bpm in [94, 92] {
        app.submit(Uuid::new_v4(), Action::Edit { bpm, leader: true })?;
        app.command_tick()?;
    }
    let events = app.db.read()?.pending;
    assert_eq!(events.len(), 2);
    assert!(app.acknowledge(events[0].id).is_err());
    drop(app);
    let mut app = Session::open(&dir.0)?;
    assert_eq!(app.deliver_head()?, Some(events[0].id));
    assert!(app.acknowledge(events[1].id).is_err());
    app.acknowledge(events[0].id)?;
    assert_eq!(app.deliver_head()?, Some(events[1].id));
    app.acknowledge(events[1].id)?;
    assert_eq!(app.deliver_head()?, None);
    let state = app.db.read()?;
    assert_eq!(state.received_tempo[&state.songs[1].id], 92);
    Ok(())
}

#[cfg(unix)]
mod crash {
    use super::*;
    use std::os::unix::process::ExitStatusExt;
    use std::{
        env,
        process::{Command, Stdio},
        thread,
        time::{Duration, Instant},
    };

    // Only the child has both variables. The parent owns the unique scratch directory.
    pub(crate) fn checkpoint(dir: &Path, boundary: &str) -> Result<()> {
        if env::var_os("BITPARTY_CRASH_DIR").as_deref() == Some(dir.as_os_str())
            && env::var("BITPARTY_CRASH_BOUNDARY").as_deref() == Ok(boundary)
        {
            fs::write(dir.join(boundary), b"ready")?;
            // Parent holds stdin open until it kills us. EOF also ends an orphaned child.
            let mut byte = [0u8];
            std::io::Read::read_exact(&mut std::io::stdin(), &mut byte)?;
            return Err(Error::other("unexpected release from crash boundary"));
        }
        Ok(())
    }

    fn kill_at(dir: &Path, boundary: &str) -> Result<()> {
        let mut child = Command::new(env::current_exe()?)
            .args(["--exact", "tests::crash::abrupt_recovery"])
            .env("BITPARTY_CRASH_DIR", dir)
            .env("BITPARTY_CRASH_BOUNDARY", boundary)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()?;
        let deadline = Instant::now() + Duration::from_secs(15);
        while !dir.join(boundary).is_file() {
            if let Some(status) = child.try_wait()? {
                return Err(Error::other(format!(
                    "child exited at {boundary}: {status}"
                )));
            }
            if Instant::now() >= deadline {
                child.kill()?;
                child.wait()?;
                return Err(Error::other(format!("child missed {boundary}")));
            }
            thread::sleep(Duration::from_millis(5));
        }
        child.kill()?;
        assert_eq!(child.wait()?.signal(), Some(9));
        Ok(())
    }

    // Install only in the staged-crash child, after opening its existing snapshot.
    struct StagedBarrier(PathBuf);
    impl log::Log for StagedBarrier {
        fn enabled(&self, meta: &log::Metadata<'_>) -> bool {
            meta.target() == "bitparty::persistence::staged"
        }
        fn log(&self, record: &log::Record<'_>) {
            if self.enabled(record.metadata()) {
                checkpoint(&self.0, "staged").expect("staged checkpoint");
            }
        }
        fn flush(&self) {}
    }

    #[test]
    fn abrupt_recovery() -> Result<()> {
        if let Some(dir) = env::var_os("BITPARTY_CRASH_DIR") {
            let dir = Path::new(&dir);
            let mut app = Session::open(dir)?;
            let boundary = env::var("BITPARTY_CRASH_BOUNDARY").unwrap();
            if boundary == "staged" {
                log::set_boxed_logger(Box::new(StagedBarrier(dir.into()))).unwrap();
                log::set_max_level(log::LevelFilter::Trace);
            }
            match boundary.as_str() {
                "staged" | "command_committed" => app.command_tick()?,
                "receiver_committed" => {
                    assert!(app.deliver_head()?.is_some());
                }
                _ => panic!("unknown crash boundary"),
            }
            if boundary != "staged" {
                checkpoint(dir, &boundary)?;
            }
            panic!("child passed crash boundary");
        }

        let dir = Scratch::new()?;
        let app = Session::open(&dir.0)?;
        let command = Uuid::new_v4();
        app.submit(
            command,
            Action::Edit {
                bpm: 92,
                leader: true,
            },
        )?;
        let queued = app.db.read()?;
        drop(app);

        kill_at(&dir.0, "staged")?;
        let staged: Plan = serde_json::from_reader(fs::File::open(dir.0.join("plan.staging"))?)?;
        assert_eq!(staged.songs[1].bpm, 92);
        assert_eq!(staged.pending.len(), 1);
        assert_eq!(Session::open(&dir.0)?.db.read()?, queued);

        kill_at(&dir.0, "command_committed")?;
        let committed = Session::open(&dir.0)?.db.read()?;
        assert_eq!(committed.songs[1].bpm, 92);
        assert!(committed.commands.is_empty());
        assert!(committed.receipts[&command].1);
        assert_eq!(committed.pending.len(), 1);
        let event = committed.pending[0].clone();
        assert_eq!(event.command, command);
        assert!(committed.trace.is_empty());
        assert!(committed.received_tempo.is_empty());

        kill_at(&dir.0, "receiver_committed")?;
        let mut app = Session::open(&dir.0)?;
        let recovered = app.db.read()?;
        assert_eq!(recovered.pending, committed.pending);
        assert_eq!(recovered.trace.len(), 1);
        assert!(recovered.trace[0].applied);
        assert_eq!(recovered.received_tempo[&event.target], 92);
        assert_eq!(app.deliver_head()?, Some(event.id));
        app.acknowledge(event.id)?;
        drop(app);
        let final_state = Session::open(&dir.0)?.db.read()?;
        assert!(final_state.pending.is_empty());
        assert_eq!(final_state.received_tempo, recovered.received_tempo);
        assert_eq!(final_state.trace.len(), 2);
        assert!(final_state.trace[0].applied);
        assert!(!final_state.trace[1].applied);
        assert!(final_state.trace.iter().all(|a| a.event == event));
        Ok(())
    }
}

#[test]
fn editor_command_limits_and_recovery() -> Result<()> {
    let dir = Scratch::new()?;
    let mut session = Session::open(&dir.0)?;
    let id = Uuid::new_v4();
    let request =
        |bpm| serde_json::to_vec(&serde_json::json!({"kind":"edit","id":id,"bpm":bpm})).unwrap();
    assert!(editor::command(&mut session, &request(0)).is_err());
    editor::command(&mut session, &request(92))?;
    editor::command(&mut session, &request(92))?;
    assert_eq!(session.db.read()?.pending.len(), 1);
    session.deliver_head()?;
    drop(session);
    let mut session = Session::open(&dir.0)?;
    editor::recover(&mut session)?;
    let state = session.db.read()?;
    assert_eq!(state.trace.len(), 2);
    assert_eq!(state.trace.iter().filter(|a| a.applied).count(), 1);
    assert_eq!(state.playing, 0);
    Ok(())
}
