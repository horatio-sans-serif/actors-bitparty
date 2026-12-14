//! The local editor's private line protocol. Only this worker owns the session.
use super::*;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Command {
    Edit { id: Uuid, bpm: u16 },
    Advance { id: Uuid, preview: u64 },
}

pub(super) fn command(session: &mut Session, bytes: &[u8]) -> Result<bool> {
    let input: Command = serde_json::from_slice(bytes).map_err(invalid)?;
    let (id, action) = match input {
        Command::Edit { id, bpm } if (20..=400).contains(&bpm) => {
            (id, Action::Edit { bpm, leader: true })
        }
        Command::Edit { .. } => return Err(invalid("tempo must be 20–400 BPM")),
        Command::Advance { id, preview } => (id, Action::Advance { preview }),
    };
    session.submit(id, action)?;
    while !session.db.read()?.receipts.contains_key(&id) {
        session.command_tick()?;
    }
    Ok(session.db.read()?.receipts[&id].1)
}

fn invalid(e: impl ToString) -> Error {
    Error::new(io::ErrorKind::InvalidInput, e.to_string())
}

pub(super) fn recover(session: &mut Session) -> Result<()> {
    while !session.db.read()?.commands.is_empty() {
        session.command_tick()?;
    }
    while let Some(id) = session.deliver_head()? {
        session.acknowledge(id)?;
    }
    Ok(())
}

fn request(session: &mut Session, line: &str) -> Result<Value> {
    match line {
        "state" => Ok(serde_json::to_value(session.db.read()?)?),
        "deliver" => Ok(json!(session.deliver_head()?)),
        _ if line.starts_with("ack ") => {
            session.acknowledge(Uuid::parse_str(&line[4..]).map_err(invalid)?)?;
            Ok(Value::Null)
        }
        _ => Ok(json!(command(session, line.as_bytes())?)),
    }
}

pub(super) fn worker(dir: &Path) -> Result<()> {
    let mut session = Session::open(dir)?;
    recover(&mut session)?;
    for line in io::stdin().lock().lines() {
        let reply = match request(&mut session, &line?) {
            Ok(value) => json!({"ok": value}),
            Err(e) => {
                json!({"error": e.to_string(), "invalid": e.kind() == io::ErrorKind::InvalidInput})
            }
        };
        writeln!(io::stdout().lock(), "{reply}")?;
    }
    Ok(())
}
