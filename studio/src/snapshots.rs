//! Only committed turns are snapshot candidates. Queues, receipts, control
//! and intents stay authoritative in SQLite and are never replayed as writes.
use super::*;
use serde::{Deserialize, Serialize};
use std::time::Duration;

const TURNS: i64 = 1_000;
const AGE_MS: i64 = 900_000;

#[derive(Serialize, Deserialize)]
pub(super) struct Projection {
    pub(super) state: Value,
    pub(super) rev: i64,
    cursor: i64,
    previous: Option<Previous>,
}

#[derive(Serialize, Deserialize)]
struct Snapshot {
    schema: i64,
    scope: String,
    target: String,
    kind: String,
    epoch: i64,
    graph: i64,
    #[serde(flatten)]
    saved: Projection,
}

// Keep rows that lack a match so a missing receipt, trace or intent fails
// validation even at the end of a replay. Never skip a damaged commit.
const HISTORY: &str = "
    SELECT e.cursor,e.rev,e.op,e.digest,CAST(w.input AS BLOB),w.bytes,w.digest,t.action,i.message,f.digest
    FROM events e
    LEFT JOIN work w ON (w.scope,w.target,w.op,w.result_rev,w.state_hash)
        =(e.scope,e.target,e.op,e.rev,e.digest) AND w.phase=4 AND w.outcome IS NULL
    LEFT JOIN trace t ON (t.scope,t.target,t.op,t.rev,t.cursor)
        =(e.scope,e.target,e.op,e.rev,e.cursor) AND t.step='committed' AND t.result IS NULL
    LEFT JOIN intents i ON (i.scope,i.target,i.op,i.rev)=(e.scope,e.target,e.op,e.rev)
    LEFT JOIN feed_outbox f ON (f.scope,f.target,f.op,f.cursor)=(e.scope,e.target,e.op,e.cursor)
    WHERE e.scope=?1 AND e.target=?2 AND e.cursor>?3 AND e.cursor<=?4 ORDER BY e.cursor";

struct Event {
    cursor: i64,
    rev: i64,
    digest: String,
    command: Command,
}

fn checked(row: &rusqlite::Row<'_>, scope: &str, target: &str) -> Result<Event> {
    let cursor: i64 = row.get(0)?;
    let rev: i64 = row.get(1)?;
    let command = admitted(
        row.get_ref(4)?.as_bytes()?,
        row.get(5)?,
        &row.get::<_, String>(6)?,
        scope,
        target,
        &row.get::<_, String>(2)?,
    )
    .ok_or("replay input mismatch")?;
    let intent: Value = serde_json::from_str(&row.get::<_, String>(8)?)?;
    let mut expected = json!({"type":"ActorChanged","event":cursor,"action":command.action});
    if let Some(pin) = row.get::<_, Option<String>>(9)? {
        expected["delivery"] = json!(pin);
    }
    if rev < 1
        || command.expected_revision != rev - 1
        || command.action != row.get::<_, String>(7)?
        || intent != expected
    {
        return Err("journal commit mismatch".into());
    }
    Ok(Event {
        cursor,
        rev,
        digest: row.get(3)?,
        command,
    })
}

pub(super) fn committed(
    db: &Connection,
    scope: &str,
    target: &str,
    cursor: i64,
) -> Result<Command> {
    if cursor <= 0 {
        return Err("invalid event cursor".into());
    }
    let mut stmt = db.prepare(HISTORY)?;
    let mut rows = stmt.query(params![scope, target, cursor - 1, cursor])?;
    Ok(checked(rows.next()?.ok_or("missing delivery event")?, scope, target)?.command)
}

impl Projection {
    pub(super) fn initial(raw: &str) -> Result<Self> {
        Ok(Self {
            state: serde_json::from_str(raw)?,
            rev: 0,
            cursor: 0,
            previous: None,
        })
    }

    pub(super) fn advance(
        &mut self,
        db: &Connection,
        routes: &mut Routes,
        scope: &str,
        target: &str,
        until: i64,
        mut capture: Option<(&Value, &mut Value)>,
    ) -> Result<()> {
        let mut stmt = db.prepare(HISTORY)?;
        let mut rows = stmt.query(params![scope, target, self.cursor, until])?;
        while let Some(row) = rows.next()? {
            let event = checked(row, scope, target)?;
            let c = event.command;
            if self.rev != c.expected_revision {
                return Err("noncontiguous replay".into());
            }
            if event.cursor == until
                && let Some((action, out)) = capture.take()
            {
                if action != &c.action {
                    return Err("replay action mismatch".into());
                }
                *out = self.state.clone();
            }
            let saved = crate::band::reversible(&c).then(|| Previous {
                operation: c.operation_id,
                state: self.state.clone(),
            });
            let turn = Turn {
                previous: self.previous.take(),
                phase: 3,
                state: self.state.take(),
                revision: self.rev,
                epoch: c.authority_epoch,
                graph: c.graph_revision,
                command: c,
            };
            let Decision::Commit(new) = routes.dispatch(turn)? else {
                return Err("replay rejected".into());
            };
            if hash(&new) != event.digest {
                return Err("replay diverged".into());
            }
            self.state = new;
            self.rev = event.rev;
            self.cursor = event.cursor;
            self.previous = saved;
        }
        Ok(())
    }
}

impl Snapshot {
    // Verify both states independently against journal evidence. A regenerated
    // file checksum is insufficient to substitute a different Undo predecessor.
    fn verify(&self, db: &Connection) -> Result<()> {
        let s = &self.saved;
        if self.schema != 1 || s.rev <= 0 || s.cursor <= 0 {
            return Err("unsupported snapshot".into());
        }
        let actor: bool = db.query_row(
            "SELECT kind=? AND graph=? AND epoch=? AND rev>=? FROM actors WHERE scope=? AND id=?",
            params![
                self.kind,
                self.graph,
                self.epoch,
                s.rev,
                self.scope,
                self.target
            ],
            |r| r.get(0),
        )?;
        let mut stmt = db.prepare(HISTORY)?;
        let mut rows = stmt.query(params![self.scope, self.target, s.cursor - 1, s.cursor])?;
        let anchor = checked(
            rows.next()?.ok_or("missing snapshot event")?,
            &self.scope,
            &self.target,
        )?;
        let c = anchor.command;
        if !actor
            || anchor.rev != s.rev
            || hash(&s.state) != anchor.digest
            || self.epoch != c.authority_epoch
            || self.graph != c.graph_revision
            || crate::band::reversible(&c) != s.previous.is_some()
        {
            return Err("snapshot event mismatch".into());
        }
        if let Some(p) = &s.previous {
            let expected: String = if s.rev == 1 {
                let raw: String = db.query_row(
                    "SELECT initial FROM actors WHERE scope=? AND id=?",
                    params![self.scope, self.target],
                    |r| r.get(0),
                )?;
                hash(&serde_json::from_str(&raw)?)
            } else {
                db.query_row(
                    "SELECT digest FROM events WHERE scope=? AND target=? AND rev=? AND cursor<?",
                    params![self.scope, self.target, s.rev - 1, s.cursor],
                    |r| r.get(0),
                )?
            };
            if p.operation != c.operation_id || hash(&p.state) != expected {
                return Err("snapshot predecessor mismatch".into());
            }
        }
        Ok(())
    }
}

fn save(tx: &Transaction<'_>, scope: &str, target: &str) -> Result<()> {
    let (kind, epoch, graph, rev, raw, cursor): (String, i64, i64, i64, String, i64) = tx
        .query_row(
            "SELECT a.kind,a.epoch,a.graph,a.rev,a.state,e.cursor FROM actors a
         JOIN events e ON (e.scope,e.target,e.rev)=(a.scope,a.id,a.rev) WHERE a.scope=? AND a.id=?",
            params![scope, target],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )?;
    let previous = draft_base(tx, scope, target, rev, &raw)?.map(|p| p.0);
    let snapshot = Snapshot {
        schema: 1,
        scope: scope.into(),
        target: target.into(),
        kind,
        epoch,
        graph,
        saved: Projection {
            state: serde_json::from_str(&raw)?,
            rev,
            cursor,
            previous,
        },
    };
    snapshot.verify(tx)?;
    let doc = serde_json::to_value(snapshot)?;
    tx.execute(
        "INSERT INTO actor_snapshots(scope,target,rev,cursor,body,checksum) VALUES(?,?,?,?,?,?)
                 ON CONFLICT(scope,target) DO UPDATE SET rev=excluded.rev,cursor=excluded.cursor,
                 body=excluded.body,checksum=excluded.checksum",
        params![scope, target, rev, cursor, doc.to_string(), hash(&doc)],
    )?;
    tx.execute(
        "DELETE FROM snapshot_dirty WHERE scope=? AND target=?",
        params![scope, target],
    )?;
    Ok(())
}

pub(super) fn mark(
    tx: &Transaction<'_>,
    scope: &str,
    target: &str,
    rev: i64,
    now: i64,
) -> Result<()> {
    tx.execute("INSERT INTO snapshot_dirty(scope,target,since_ms) VALUES(?,?,?) ON CONFLICT(scope,target) DO NOTHING",
        params![scope,target,now])?;
    let (base, since): (i64, i64) = tx.query_row(
        "SELECT coalesce(s.rev,0),d.since_ms FROM snapshot_dirty d
        LEFT JOIN actor_snapshots s USING(scope,target) WHERE d.scope=? AND d.target=?",
        params![scope, target],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if rev - base >= TURNS || since <= now - AGE_MS {
        save(tx, scope, target)?;
    }
    Ok(())
}

fn load(db: &Connection, scope: &str, target: &str, initial: &str) -> Result<Projection> {
    let mut stmt = db.prepare(
        "SELECT rev,cursor,body,checksum FROM actor_snapshots WHERE scope=? AND target=?",
    )?;
    let mut rows = stmt.query(params![scope, target])?;
    let Some(row) = rows.next()? else {
        return Projection::initial(initial);
    };
    let doc: Value = serde_json::from_str(&row.get::<_, String>(2)?)?;
    if hash(&doc) != row.get::<_, String>(3)? {
        return Err("snapshot checksum mismatch".into());
    }
    let snap: Snapshot = serde_json::from_value(doc)?;
    if snap.scope != scope
        || snap.target != target
        || snap.saved.rev != row.get::<_, i64>(0)?
        || snap.saved.cursor != row.get::<_, i64>(1)?
    {
        return Err("snapshot identity mismatch".into());
    }
    snap.verify(db)?;
    Ok(snap.saved)
}

impl Host {
    /// Check all evidence before repairing either derived value. Report the
    /// base revision and how many later turns the reducer actually processed.
    pub(crate) fn recover_projection(&mut self, scope: &str, target: &str) -> Result<(i64, i64)> {
        let (initial, rev, live): (String, i64, Vec<u8>) = self.db.query_row(
            "SELECT initial,rev,CAST(state AS BLOB) FROM actors WHERE scope=? AND id=?",
            params![scope, target],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let mut restored = load(&self.db, scope, target, &initial)?;
        let base = restored.rev;
        restored.advance(&self.db, &mut self.routes, scope, target, i64::MAX, None)?;
        if restored.rev != rev {
            return Err("journal head mismatch".into());
        }
        let state = restored.state.to_string();
        let prior = restored.previous.map(|p| {
            (
                p.operation.to_string(),
                rev,
                p.state.to_string().into_bytes(),
            )
        });
        let actual: Option<(String, i64, Vec<u8>)> = self
            .db
            .query_row(
                "SELECT op,rev,CAST(prior AS BLOB) FROM draft_base WHERE scope=? AND target=?",
                params![scope, target],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let tx = self.db.transaction()?;
        if live != state.as_bytes() {
            tx.execute(
                "UPDATE actors SET state=? WHERE scope=? AND id=?",
                params![state, scope, target],
            )?;
        }
        if prior != actual {
            tx.execute(
                "DELETE FROM draft_base WHERE scope=? AND target=?",
                params![scope, target],
            )?;
            if let Some((op, revision, raw)) = prior {
                tx.execute(
                    "INSERT INTO draft_base(scope,target,op,rev,prior) VALUES(?,?,?,?,?)",
                    params![scope, target, op, revision, String::from_utf8(raw)?],
                )?;
            }
        }
        // Older stores have no time marker. Start their first timer at
        // upgrade and retain any earlier recorded deadline on later opens.
        if rev > base {
            mark(&tx, scope, target, rev, self.clock.now()?)?;
        }
        tx.commit()?;
        Ok((base, rev - base))
    }

    pub(crate) fn snapshot_wait(&mut self) -> Result<Duration> {
        loop {
            let now = self.clock.now()?;
            let oldest: Option<i64> =
                self.db
                    .query_row("SELECT min(since_ms) FROM snapshot_dirty", [], |r| r.get(0))?;
            let Some(oldest) = oldest else {
                return Ok(Duration::from_millis(AGE_MS as u64));
            };
            let wait = oldest.saturating_add(AGE_MS).saturating_sub(now);
            if wait > 0 {
                return Ok(Duration::from_millis(wait.min(AGE_MS) as u64));
            }
            let tx = self.db.transaction()?;
            let due = tx
                .prepare("SELECT scope,target FROM snapshot_dirty WHERE since_ms<=?")?
                .query_map([now - AGE_MS], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for (scope, target) in due {
                save(&tx, &scope, &target)?;
            }
            tx.commit()?;
        }
    }
}
