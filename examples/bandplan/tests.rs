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
    let db = Database::open(&dir.0, Plan::new)?;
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
    assert_eq!(Database::open(&dir.0, Plan::new)?.read()?, before);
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
