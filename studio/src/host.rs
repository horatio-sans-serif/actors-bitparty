//! Single-writer journal. No in-memory enqueue, actor result or HTTP reply is a receipt.
use crate::actor::{Command, Decision, DispatchCheck, Previous, Reduce, Routes, Turn, valid_shape};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde_json::{Value, json};
#[path = "feed.rs"]
pub(crate) mod feed;
#[path = "quota.rs"]
mod quota;
#[path = "snapshots.rs"]
mod snapshots;
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    path::Path,
};
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub const PHASES: [&str; 5] = [
    "outbox",
    "edge.inbox",
    "edge.outbox",
    "target.inbox",
    "committed",
];
pub fn hash(v: &Value) -> String {
    format!("{:x}", Sha256::digest(v.to_string()))
}

// Recheck the admission digest and independent routing columns before both
// dispatch and replay. Never use a damaged payload to identify the recipient.
fn admitted(
    raw: &[u8],
    bytes: i64,
    digest: &str,
    scope: &str,
    target: &str,
    op: &str,
) -> Option<Command> {
    if bytes != raw.len() as i64 || raw.len() > 262144 {
        return None;
    }
    let c: Command = serde_json::from_slice(raw).ok()?;
    (c.scope_id == scope
        && c.target_actor_id == target
        && c.operation_id.to_string() == op
        && hash(&serde_json::to_value(&c).ok()?) == digest)
        .then_some(c)
}

const INTERACTIVE_MS: i64 = 600_000;

// Time is sampled by the journal, never supplied by a command. Scheduler ticks
// still determine delivery order. Only unit tests can replace the UTC clock.
#[derive(Default)]
pub struct AdmissionClock {
    #[cfg(test)]
    pub test_now_ms: Option<i64>,
}
impl AdmissionClock {
    pub(crate) fn now(&self) -> Result<i64> {
        #[cfg(test)]
        if let Some(now) = self.test_now_ms {
            return Ok(now);
        }
        use std::time::{SystemTime, UNIX_EPOCH};
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
        if now == 0 {
            return Err("invalid admission clock".into());
        }
        Ok(now.try_into()?)
    }
}

fn time_fault(admitted: i64, now: i64) -> Option<&'static str> {
    if admitted == 0 {
        // Work admitted under the previous schema and untimed lanes keep their contract.
        None
    } else if admitted < 0 || now < admitted {
        Some("ClockInvalid")
    } else if now - admitted >= INTERACTIVE_MS {
        Some("Expired")
    } else {
        None
    }
}

pub struct Host {
    binding: Option<feed::Binding>,
    pub(crate) feed_unavailable: bool,
    feed_faults: std::collections::HashSet<(String, String)>,
    pub grants: Option<crate::sealed::Grants>,
    pub directory: crate::directory::Access,
    pub clock: AdmissionClock,
    #[cfg(test)]
    pub timings: Option<Vec<crate::tests::StepTiming>>,
    #[cfg(test)]
    pub mixed: Option<crate::tests::mixed_writer::Recorder>,
    pub db: Connection,
    routes: Routes,
    _lock: File,
}

fn reversible(c: &Command) -> bool {
    crate::band::reversible(c)
        || (c.scope_id == "brunch" && c.target_actor_id == "gig" && c.action == "EditGigAnnotation")
}

fn undo_requested(c: &Command) -> bool {
    matches!(
        (c.target_actor_id.as_str(), c.action.as_str()),
        ("set", "UndoDraft") | ("gig", "UndoGigAnnotation")
    )
}

// This projection can be discarded. Never trust its contents without the
// same actor's committed transition and both authoritative state hashes.
fn draft_base(
    db: &Connection,
    scope: &str,
    target: &str,
    rev: i64,
    live: &str,
) -> Result<Option<(Previous, String)>> {
    if scope != "brunch" || !matches!(target, "set" | "gig") || rev < 1 {
        return Ok(None);
    }
    let mut stmt=db.prepare(
        "SELECT CAST(b.prior AS BLOB),b.op,CAST(w.input AS BLOB),w.bytes,w.digest,p.digest,a.initial,e.digest,t.action
         FROM draft_base b
         JOIN actors a ON (a.scope,a.id,a.rev)=(b.scope,b.target,b.rev)
         JOIN work w ON (w.scope,w.op,w.target,w.result_rev)=(b.scope,b.op,b.target,b.rev)
              AND w.phase=4 AND w.outcome IS NULL
         JOIN events e ON (e.scope,e.target,e.rev,e.op,e.digest)=(b.scope,b.target,b.rev,b.op,w.state_hash)
         JOIN trace t ON (t.cursor,t.scope,t.op,t.target,t.rev)=(e.cursor,e.scope,e.op,e.target,e.rev)
              AND t.step='committed' AND t.result IS NULL
         LEFT JOIN events p ON (p.scope,p.target,p.rev)=(b.scope,b.target,b.rev-1)
         WHERE b.scope=? AND b.target=? AND b.rev=?")?;
    let mut rows = stmt.query(params![scope, target, rev])?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    let Some(command) = admitted(
        row.get_ref(2)?.as_bytes()?,
        row.get(3)?,
        &row.get::<_, String>(4)?,
        scope,
        target,
        &row.get::<_, String>(1)?,
    ) else {
        return Ok(None);
    };
    let prior = row.get_ref(0)?.as_bytes()?;
    let ok = if rev == 1 {
        prior == row.get_ref(6)?.as_bytes()?
    } else {
        row.get::<_, Option<String>>(5)? == Some(format!("{:x}", Sha256::digest(prior)))
    };
    if !ok
        || !reversible(&command)
        || command.action != row.get::<_, String>(8)?
        || format!("{:x}", Sha256::digest(live.as_bytes())) != row.get::<_, String>(7)?
    {
        return Ok(None);
    }
    Ok(Some((
        Previous {
            operation: command.operation_id,
            state: serde_json::from_slice(prior)?,
        },
        command.action,
    )))
}
#[derive(Clone, Copy, PartialEq)]
pub enum Lane {
    Emergency = 0,
    Stage = 1,
    Interactive = 2,
    Background = 3,
}
const SLOTS: [usize; 15] = [0, 1, 0, 2, 0, 1, 0, 3, 0, 1, 0, 2, 0, 1, 0];

fn trace(
    tx: &Transaction,
    c: &Command,
    step: &str,
    rev: i64,
    clock: i64,
    result: Option<&str>,
) -> Result<i64> {
    tx.execute(
        "INSERT INTO trace(scope,op,target,action,step,rev,clock,result) VALUES(?,?,?,?,?,?,?,?)",
        params![
            c.scope_id,
            c.operation_id.to_string(),
            c.target_actor_id,
            c.action,
            step,
            rev,
            clock,
            result
        ],
    )?;
    Ok(tx.last_insert_rowid())
}
fn rejected(db: &Connection, scope: &str, op: &str, code: &str) -> Result<Value> {
    db.execute(
        "INSERT INTO audit(scope,code,op,policy) VALUES(?,?,?,1)",
        params![scope, code, op],
    )?;
    Ok(json!({"status":"rejected","error":code,"operation_id":op}))
}
fn receipt(db: &Connection, scope: &str, op: &str) -> Result<Option<Value>> {
    Ok(db.query_row("SELECT phase,outcome,result_rev,state_hash,target,digest FROM work WHERE scope=? AND op=?",
        params![scope,op],|r| {
            let phase=r.get::<_,i64>(0)? as usize;
            let error=r.get::<_,Option<String>>(1)?;
            let status=match (phase,error.as_deref()){
                (0..=3,_)=>"accepted",(_,Some("Expired"))=>"expired",
                (_,Some(_))=>"rejected",(_,None)=>"committed"
            };
            Ok(json!({"operation_id":op, "scope":scope, "target":r.get::<_,String>(4)?,
                "input":r.get::<_,String>(5)?, "status":status,"phase":if error.is_some(){status}else{PHASES[phase]},
                "error":error,"revision":r.get::<_,Option<i64>>(2)?,"digest":r.get::<_,Option<String>>(3)?}))
        }).optional()?)
}
impl Host {
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(dir.join("studio.lock"))?;
        lock.try_lock()?;
        let db = Connection::open(dir.join("studio.sqlite"))?;
        db.execute_batch(include_str!("schema.sql"))?;
        if !db.column_exists(None, "work", "admitted_ms")? {
            db.execute_batch("ALTER TABLE work ADD COLUMN admitted_ms INTEGER NOT NULL DEFAULT 0")?;
        }
        Ok(Self {
            binding: feed::binding(&db)?,
            feed_unavailable: false,
            feed_faults: Default::default(),
            grants: None,
            directory: Default::default(),
            clock: AdmissionClock::default(),
            db,
            #[cfg(test)]
            timings: None,
            #[cfg(test)]
            mixed: None,
            routes: Routes::new(),
            _lock: lock,
        })
    }
    pub fn install(
        &mut self,
        scope: &str,
        id: &str,
        kind: &str,
        initial: Value,
        reduce: Reduce,
    ) -> Result<()> {
        self.install_guarded(scope, id, kind, initial, reduce, valid_shape)
    }
    pub fn install_guarded(
        &mut self,
        scope: &str,
        id: &str,
        kind: &str,
        initial: Value,
        reduce: Reduce,
        check: DispatchCheck,
    ) -> Result<()> {
        let tx = self.db.transaction()?;
        tx.execute("INSERT OR IGNORE INTO control(scope) VALUES(?)", [scope])?;
        tx.execute(
            "INSERT OR IGNORE INTO actors(scope,id,kind,initial,state) VALUES(?,?,?,?,?)",
            params![scope, id, kind, initial.to_string(), initial.to_string()],
        )?;
        let actual: String = tx.query_row(
            "SELECT kind FROM actors WHERE scope=? AND id=?",
            [scope, id],
            |r| r.get(0),
        )?;
        if actual != kind {
            return Err("actor schema mismatch".into());
        }
        tx.commit()?;
        self.routes.install(scope, id, reduce, check);
        self.recover_projection(scope, id)?;
        Ok(())
    }
    pub fn get_receipt(&self, scope: &str, op: &str) -> Result<Value> {
        Ok(receipt(&self.db, scope, op)?.unwrap_or(Value::Null))
    }
    pub fn deny(&self, scope: &str, code: &str) -> Result<Value> {
        rejected(&self.db, scope, "", code)
    }
    pub fn deny_command(&self, c: &Command, code: &str) -> Result<Value> {
        rejected(&self.db, &c.scope_id, &c.operation_id.to_string(), code)
    }
    pub fn submit(&mut self, scope: &str, c: &Command, lane: Lane) -> Result<Value> {
        let op = c.operation_id.to_string();
        let raw = serde_json::to_string(c)?;
        if c.scope_id != scope
            || !self.directory.permits(c)
            || (c.target_actor_id == "mail"
                && !crate::sealed::permits(self.grants.as_ref(), &self.db, c, self.clock.now()?)?)
        {
            return rejected(&self.db, scope, &op, "PermissionDenied");
        }
        if valid_shape(c) != Ok(true) || raw.len() > 262144 {
            return rejected(&self.db, scope, &op, "BadSchema");
        }
        if c.exchange_id != format!("{scope}.exchange") {
            return rejected(&self.db, scope, &op, "NoRoute");
        }
        let digest = hash(&serde_json::to_value(c)?);
        let target = &c.target_actor_id;
        let tx = self.db.transaction()?;
        if tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM assertions WHERE scope=? AND op=?)",
            [scope, &op],
            |r| r.get::<_, bool>(0),
        )? {
            tx.rollback()?;
            return rejected(&self.db, scope, &op, "OperationConflict");
        }
        let prev = tx
            .query_row(
                "SELECT digest FROM work WHERE scope=? AND op=?",
                [scope, &op],
                |r| r.get::<_, String>(0),
            )
            .optional()?;
        if let Some(prior) = prev {
            tx.rollback()?;
            if prior != digest {
                return rejected(&self.db, scope, &op, "OperationConflict");
            }
            return self.get_receipt(scope, &op);
        }
        // Reconcile pre-upgrade receipts first. New draft tests can only
        // predict or record an assertion, never enqueue a live operation.
        if target == "logic" && c.action == "TestHandler" {
            tx.rollback()?;
            return rejected(&self.db, scope, &op, "PermissionDenied");
        }
        let actor = tx
            .query_row(
                "SELECT epoch,graph,rev FROM actors WHERE scope=? AND id=?",
                [scope, target],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?,
                    ))
                },
            )
            .optional()?;
        let rev = match actor {
            None => Err("NoRoute"),
            Some((e, _, _)) if e != c.authority_epoch => Err("StaleEpoch"),
            Some((_, g, _)) if g != c.graph_revision => Err("RouteChanged"),
            _ if quota::Usage::read(&tx, self.binding.as_ref(), scope, target)?
                .full(lane, raw.len() as i64) =>
            {
                Err("QueueFull")
            }
            Some((_, _, r)) => Ok(r),
        };
        let rev = match rev {
            Ok(value) => value,
            Err(code) => {
                tx.rollback()?;
                return rejected(&self.db, scope, &op, code);
            }
        };
        // Never journal invalid private fields. Check against the same revision
        // again at dispatch in case another edit wins while this one is queued.
        if !crate::directory::Access::Ordinary.permits(c) {
            let state: String = tx.query_row(
                "SELECT state FROM actors WHERE scope=? AND id=?",
                [scope, target],
                |r| r.get(0),
            )?;
            let checked = if rev != c.expected_revision {
                Err("VersionConflict")
            } else {
                let previous = if undo_requested(c) {
                    draft_base(&tx, scope, target, rev, &state)?.map(|v| v.0)
                } else {
                    None
                };
                crate::gig::reduce(&serde_json::from_str(&state)?, c, previous.as_ref()).map(|_| ())
            };
            if let Err(code) = checked {
                tx.rollback()?;
                return rejected(&self.db, scope, &op, code);
            }
        }
        let clock: i64 = tx.query_row("SELECT clock FROM control WHERE scope=?", [scope], |r| {
            r.get(0)
        })?;
        let admitted_ms = match lane {
            Lane::Interactive | Lane::Stage => self.clock.now()?,
            _ => 0,
        };
        tx.execute("INSERT INTO work(scope,op,target,digest,input,bytes,lane,phase,accepted_at,admitted_ms) VALUES(?,?,?,?,?,?,?,0,?,?)",
            params![scope,op,target,digest,raw,raw.len() as i64,lane as u8,clock,admitted_ms])?;
        trace(&tx, c, PHASES[0], rev, clock, None)?;
        #[cfg(test)]
        let begin = crate::tests::mixed_writer::begin(self.mixed.is_some())?;
        tx.commit()?;
        #[cfg(test)]
        if let Some(run) = &mut self.mixed {
            run.record(&self.db, &op, 0, begin, std::time::Instant::now())?;
        }
        self.get_receipt(scope, &op)
    }
    pub fn control(&mut self, scope: &str, paused: bool, breakpoint: Option<&str>) -> Result<()> {
        self.db.execute(
            "UPDATE control SET paused=?,breakpoint=? WHERE scope=?",
            params![paused, breakpoint, scope],
        )?;
        Ok(())
    }
    pub fn step(&mut self, scope: &str, manual: bool) -> Result<bool> {
        #[cfg(test)]
        let started = std::time::Instant::now();
        let tx = self.db.transaction()?;
        let (paused, condition, clock): (bool, Option<String>, i64) = tx.query_row(
            "SELECT paused,breakpoint,clock FROM control WHERE scope=?",
            [scope],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        if paused && !manual {
            return Ok(false);
        }
        let now = self.clock.now()?;
        let mut next = None;
        {
            let mut heads = tx.prepare(
                "SELECT seq,lane,accepted_at FROM work AS w WHERE scope=? AND phase<4 AND lane=?
                AND (NOT EXISTS (SELECT 1 FROM waits WHERE scope=w.scope AND op=w.op)
                     OR (w.admitted_ms<>0 AND (w.admitted_ms<=? OR w.admitted_ms>?)))
                ORDER BY seq LIMIT 1",
            )?;
            let mut candidates = [None; 4];
            for (lane, row) in candidates.iter_mut().enumerate() {
                *row = heads
                    .query_row(
                        params![scope, lane as i64, now - INTERACTIVE_MS, now],
                        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(2)?)),
                    )
                    .optional()?;
            }
            let start = clock as usize % SLOTS.len();
            for index in 0..SLOTS.len() {
                let lane = SLOTS[(start + index) % SLOTS.len()];
                if index == 0
                    && lane == Lane::Interactive as usize
                    && let Some((seq, accepted)) = candidates[Lane::Background as usize]
                    && clock - accepted >= 15
                    && start == 3
                {
                    next = Some(seq);
                    break;
                }
                if let Some((seq, _)) = candidates[lane] {
                    next = Some(seq);
                    break;
                }
            }
        }
        let Some(seq) = next else {
            return Ok(false);
        };
        let (command, op, phase, state, rev, epoch, graph, admitted_ms) = tx.query_row(
            "SELECT CAST(w.input AS BLOB), w.bytes, w.digest, w.target, w.op, w.phase,
                    a.state, a.rev, a.epoch, a.graph, w.admitted_ms
             FROM work w JOIN actors a ON a.id=w.target AND a.scope=w.scope
             WHERE w.seq=? AND w.scope=?",
            params![seq, scope],
            |r| {
                let op: String = r.get(4)?;
                let command = admitted(
                    &r.get::<_, Vec<u8>>(0)?,
                    r.get(1)?,
                    &r.get::<_, String>(2)?,
                    scope,
                    &r.get::<_, String>(3)?,
                    &op,
                );
                Ok((
                    command,
                    op,
                    r.get::<_, u8>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, i64>(8)?,
                    r.get::<_, i64>(9)?,
                    r.get::<_, i64>(10)?,
                ))
            },
        )?;
        let expired = time_fault(admitted_ms, now);
        if expired.is_none()
            && !manual
            && phase == 3
            && let Some(c) = &command
            && condition
                .as_deref()
                .is_some_and(|rule| crate::debug::matches(rule, c))
        {
            tx.execute("UPDATE control SET paused=1 WHERE scope=?", [scope])?;
            tx.commit()?;
            return Ok(false);
        }
        let decision = if command.is_some()
            && let Some(code) = expired
        {
            Decision::Reject(code)
        } else if let Some(c) = &command
            && (!self.directory.permits(c)
                || (c.target_actor_id == "mail"
                    && !crate::sealed::permits(self.grants.as_ref(), &tx, c, now)?))
        {
            // Current authority applies to pending work. Historical replay is pure.
            Decision::Reject("PermissionDenied")
        } else if let Some(c) = &command {
            self.routes.dispatch(Turn {
                previous: if phase == 3 && undo_requested(c) {
                    draft_base(&tx, scope, &c.target_actor_id, rev, &state)?.map(|v| v.0)
                } else {
                    None
                },
                command: c.clone(),
                phase,
                state: serde_json::from_str(&state)?,
                revision: rev,
                epoch,
                graph,
            })?
        } else {
            Decision::Reject("PoisonedInput")
        };
        // Reducers are pure. Recheck before authorizing a hop or committing any effects.
        let decision = match decision {
            Decision::Reject(_) => decision,
            Decision::Commit(_)
                if let Some(c) = &command
                    && c.target_actor_id == "mail"
                    && !crate::sealed::permits(
                        self.grants.as_ref(),
                        &tx,
                        c,
                        self.clock.now()?,
                    )? =>
            {
                Decision::Reject("PermissionDenied")
            }
            _ => match time_fault(admitted_ms, self.clock.now()?) {
                Some(code) => Decision::Reject(code),
                None => decision,
            },
        };
        let clock = clock + 1;
        tx.execute(
            "UPDATE control SET clock=? WHERE scope=?",
            params![clock, scope],
        )?;
        if !matches!(decision, Decision::Hop(_)) {
            tx.execute(
                "DELETE FROM waits WHERE scope=?1 AND (dependency=?2 OR op=?2)",
                [scope, &op],
            )?;
        }
        match decision {
            Decision::Hop(to) => {
                let c = command.ok_or("invalid hop")?;
                tx.execute("UPDATE work SET phase=? WHERE seq=?", params![to, seq])?;
                trace(&tx, &c, PHASES[to as usize], rev, clock, None)?;
            }
            Decision::Reject(code) => {
                tx.execute(
                    "UPDATE work SET phase=4,outcome=?,result_rev=? WHERE seq=?",
                    params![code, rev, seq],
                )?;
                if let Some(c) = command {
                    let step = if code == "Expired" {
                        "expired"
                    } else {
                        "rejected"
                    };
                    trace(&tx, &c, step, rev, clock, Some(code))?;
                } else {
                    tx.execute("INSERT INTO trace(scope,op,target,action,step,rev,clock,result)
                        SELECT scope,op,target,'Damaged command','rejected',?,?,? FROM work WHERE seq=?",
                        params![rev,clock,code,seq])?;
                }
                rejected(&tx, scope, &op, code)?;
            }
            Decision::Commit(new) => {
                let c = command.ok_or("invalid commit")?;
                let next = rev.checked_add(1).ok_or("revision exhausted")?;
                let digest = hash(&new);
                if reversible(&c) {
                    tx.execute("INSERT OR REPLACE INTO draft_base(scope,target,op,rev,prior) VALUES(?,?,?,?,?)",
                        params![scope,c.target_actor_id,op,next,state])?;
                } else if scope == "brunch" && matches!(c.target_actor_id.as_str(), "set" | "gig") {
                    tx.execute(
                        "DELETE FROM draft_base WHERE scope=? AND target=?",
                        params![scope, c.target_actor_id],
                    )?;
                }
                if tx.execute(
                    "UPDATE actors SET state=?,rev=? WHERE scope=? AND id=? AND rev=? AND epoch=?",
                    params![new.to_string(), next, scope, c.target_actor_id, rev, epoch],
                )? != 1
                {
                    return Err("fenced writer".into());
                }
                tx.execute(
                    "UPDATE work SET phase=4,result_rev=?,state_hash=? WHERE seq=?",
                    params![next, digest, seq],
                )?;
                let cursor = trace(&tx, &c, "committed", next, clock, None)?;
                tx.execute(
                    "INSERT INTO events VALUES(?,?,?,?,?,?)",
                    params![cursor, scope, op, c.target_actor_id, next, digest],
                )?;
                tx.execute(
                    "INSERT INTO intents VALUES(?,?,?,?,?)",
                    params![
                        scope,
                        op,
                        c.target_actor_id,
                        next,
                        json!({"type":"ActorChanged","event":cursor,"action":c.action}).to_string()
                    ],
                )?;
                if let Some(binding) = &self.binding
                    && seq > binding.after_seq
                {
                    feed::enqueue(&tx, binding, &c, cursor, &state, &new)?;
                }
                snapshots::mark(&tx, scope, &c.target_actor_id, next, now)?;
            }
        }
        #[cfg(test)]
        if phase == 3 {
            crate::tests::barrier("before-commit")?;
        }
        #[cfg(test)]
        let begin = crate::tests::mixed_writer::begin(self.mixed.is_some())?;
        tx.commit()?;
        #[cfg(test)]
        let finished = std::time::Instant::now();
        #[cfg(test)]
        if let Some(run) = &mut self.mixed {
            run.record(&self.db, &op, phase + 1, begin, finished)?;
        }
        #[cfg(test)]
        if let Some(samples) = self.timings.as_mut() {
            samples.push(crate::tests::StepTiming {
                op,
                phase,
                started,
                committing: begin.0,
                finished,
            });
        }
        Ok(true)
    }
    pub fn drain(&mut self, scope: &str) -> Result<()> {
        while self.step(scope, false)? {}
        Ok(())
    }
    // Read one committed projection without loading trace history on a stage heartbeat.
    pub fn projection(&self, scope: &str, target: &str) -> Result<Value> {
        let state: String = self.db.query_row(
            "SELECT state FROM actors WHERE scope=? AND id=?",
            [scope, target],
            |r| r.get(0),
        )?;
        Ok(serde_json::from_str(&state)?)
    }
    pub fn view(&self, scope: &str, target: &str, after: i64) -> Result<Value> {
        let mut v=self.db.query_row("SELECT state,rev,epoch,graph,kind,paused,breakpoint,clock,seed FROM actors JOIN control USING(scope) WHERE scope=? AND id=?",
            [scope,target], |r|Ok(json!({"scope":scope,"id":target,"state":r.get::<_,String>(0)?,"revision":r.get::<_,i64>(1)?,
            "epoch":r.get::<_,i64>(2)?,"graph":r.get::<_,i64>(3)?,"kind":r.get::<_,String>(4)?,"paused":r.get::<_,bool>(5)?,
            "breakpoint":r.get::<_,Option<String>>(6)?,"clock":r.get::<_,i64>(7)?,"seed":r.get::<_,i64>(8)?})))?;
        if let Some((base, action)) = draft_base(
            &self.db,
            scope,
            target,
            v["revision"].as_i64().unwrap(),
            v["state"].as_str().unwrap(),
        )? {
            v["undo"] = json!({"operation":base.operation,"action":action});
        }
        v["state"] = serde_json::from_str(v["state"].as_str().unwrap())?;
        let mut rows = self.trace_rows(scope, target, after, i64::MAX)?;
        v["cursor"] = rows
            .first()
            .map(|r| r["cursor"].clone())
            .unwrap_or(json!(after));
        if rows.len() == 100 && after > 0 {
            v["resnapshot"] = json!(true);
        }
        rows.reverse();
        if self.binding.is_some() {
            if self.feed_unavailable {
                v["deliveryFault"] = json!(true)
            }
            feed::decorate(&self.db, scope, target, &mut rows, &mut v)?;
            if self
                .feed_faults
                .contains(&(scope.to_owned(), target.to_owned()))
            {
                v["deliveryFault"] = json!(true);
            }
        }
        v["trace"] = Value::Array(rows);
        // The trace window rolls over. Keep terminal, non-retryable faults
        // discoverable from their receipt without exposing command payloads.
        let mut failed = self.db.prepare(
            "SELECT op, outcome, result_rev, count(*) OVER() FROM work
             WHERE scope=? AND target=? AND phase=4
               AND outcome IN ('PoisonedInput','HandlerFault','PolicyFault','Expired','ClockInvalid')
             ORDER BY seq DESC LIMIT 5",
        )?;
        let mut total = 0_i64;
        let latest = failed
            .query_map([scope, target], |r| {
                total = r.get(3)?;
                Ok(json!({
                    "operation_id": r.get::<_, String>(0)?,
                    "error": r.get::<_, String>(1)?,
                    "revision": r.get::<_, i64>(2)?
                }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if total > 0 {
            v["quarantine"] = json!({"count":total,"latest":latest});
        }
        let usage = quota::Usage::read(&self.db, self.binding.as_ref(), scope, target)?;
        v["pending"] = json!(usage.pending);
        if self.binding.is_some() {
            v["queue"] = usage.view();
        }
        Ok(v)
    }
    // Issue a history link only where the commit, receipt and event agree.
    // The pin detects a different local journal. It grants no authority.
    fn trace_rows(&self, scope: &str, target: &str, after: i64, until: i64) -> Result<Vec<Value>> {
        let mut q=self.db.prepare(
            "SELECT t.cursor,t.op,t.action,t.step,t.rev,t.clock,t.result,
                    w.digest,e.digest,p.digest,CASE WHEN e.rev=1 THEN a.initial END
             FROM trace t
             JOIN actors a ON (a.scope,a.id)=(t.scope,t.target)
             LEFT JOIN events e ON e.cursor=t.cursor AND t.step='committed' AND t.result IS NULL
                 AND (e.scope,e.target,e.rev,e.op)=(t.scope,t.target,t.rev,t.op)
             LEFT JOIN work w ON (w.scope,w.target,w.op)=(e.scope,e.target,e.op)
                 AND w.phase=4 AND w.outcome IS NULL AND w.result_rev=e.rev AND w.state_hash=e.digest
             LEFT JOIN events p ON (p.scope,p.target,p.rev)=(e.scope,e.target,e.rev-1)
             WHERE t.scope=? AND t.target=? AND t.cursor>? AND t.cursor<=?
             ORDER BY t.cursor DESC LIMIT 100")?;
        let mut out = Vec::new();
        let mut rows = q.query(params![scope, target, after, until])?;
        while let Some(r) = rows.next()? {
            let mut row = json!({
                "cursor":r.get::<_,i64>(0)?,"operation_id":r.get::<_,String>(1)?,"action":r.get::<_,String>(2)?,
                "step":r.get::<_,String>(3)?,"revision":r.get::<_,i64>(4)?,"clock":r.get::<_,i64>(5)?,"error":r.get::<_,Option<String>>(6)?
            });
            if let Some(input) = r.get::<_, Option<String>>(7)? {
                let prev = r.get::<_, Option<String>>(9)?.or(r
                    .get::<_, Option<String>>(10)?
                    .map(|s| format!("{:x}", Sha256::digest(s.as_bytes()))));
                if let Some(previous) = prev {
                    row["input_hash"] = json!(input);
                    row["before_hash"] = json!(previous);
                    row["after_hash"] = json!(r.get::<_, String>(8)?);
                    row["pin"] = json!(hash(&json!([scope, target, row])));
                }
            }
            out.push(row);
        }
        Ok(out)
    }
    pub fn compare(&mut self, scope: &str, target: &str, cursor: i64, pin: &str) -> Result<Value> {
        let unavailable = json!({"error":"HistoryMismatch"});
        if cursor <= 0 || pin.len() != 64 {
            return Ok(unavailable);
        }
        let Some(event) = self.trace_rows(scope, target, cursor - 1, cursor)?.pop() else {
            return Ok(unavailable);
        };
        if event["pin"] != pin {
            return Ok(unavailable);
        }
        let mut before = Value::Null;
        let mut restored =
            self.reconstruct(scope, target, cursor, Some((&event["action"], &mut before)))?;
        if restored["revision"] != event["revision"]
            || restored["digest"] != event["after_hash"]
            || hash(&before) != event["before_hash"]
        {
            return Ok(unavailable);
        }
        Ok(
            json!({"scope":scope,"target":target,"event":event,"before":before,
                  "after":restored["state"].take(),"effects":restored["effects"]}),
        )
    }
    pub fn replay(&mut self, scope: &str, target: &str, until: i64) -> Result<Value> {
        self.reconstruct(scope, target, until, None)
    }
    fn reconstruct(
        &mut self,
        scope: &str,
        target: &str,
        until: i64,
        capture: Option<(&Value, &mut Value)>,
    ) -> Result<Value> {
        let raw: String = self.db.query_row(
            "SELECT initial FROM actors WHERE scope=? AND id=?",
            [scope, target],
            |r| r.get(0),
        )?;
        // Explicit history inspection always checks the complete requested prefix.
        let mut restored = snapshots::Projection::initial(&raw)?;
        restored.advance(&self.db, &mut self.routes, scope, target, until, capture)?;
        Ok(
            json!({"state":restored.state,"revision":restored.rev,"digest":hash(&restored.state),"effects":0}),
        )
    }
}

impl Host {
    // Exercise the same route and reducer in memory. Never write a receipt, intent or event.
    pub fn predict(&mut self, scope: &str, target: &str, c: &Command) -> Result<Value> {
        if !self.directory.permits(c)
            || c.schema_version != 1
            || c.scope_id != scope
            || c.target_actor_id != target
            || c.exchange_id != format!("{scope}.exchange")
        {
            return Ok(json!({"error":"PermissionDenied"}));
        }
        let before = self.view(scope, target, 0)?;
        let mut steps = vec![PHASES[0]];
        for phase in 0..4 {
            let turn = Turn {
                previous: if phase == 3 && undo_requested(c) {
                    draft_base(
                        &self.db,
                        scope,
                        target,
                        c.expected_revision,
                        &before["state"].to_string(),
                    )?
                    .map(|v| v.0)
                } else {
                    None
                },
                phase,
                command: c.clone(),
                state: before["state"].clone(),
                revision: before["revision"].as_i64().unwrap(),
                epoch: before["epoch"].as_i64().unwrap(),
                graph: before["graph"].as_i64().unwrap(),
            };
            match self.routes.dispatch(turn)? {
                Decision::Hop(n) => steps.push(PHASES[n as usize]),
                Decision::Commit(state) => {
                    steps.push("would commit");
                    return Ok(
                        json!({"status":"tested","basedOn":before["revision"],"input":hash(&json!(c)),
                      "digest":hash(&state),"state":state,"steps":steps,"effects":0}),
                    );
                }
                Decision::Reject(error) => {
                    let mut response = json!({"status":"rejected","error":error,"steps":steps});
                    if target == "logic"
                        && let Some(fault) = crate::logic::fault(&before["state"], c, error)
                    {
                        response["fault"] = fault;
                    }
                    return Ok(response);
                }
            }
        }
        Err("invalid test route".into())
    }
}

impl Host {
    /// Explicit waits are on other accepted operations in this scope. One successor per wait.
    pub fn diagnostics(&self, scope: &str) -> Result<Value> {
        use std::collections::{BTreeMap, BTreeSet};
        let mut q=self.db.prepare("SELECT w.op,w.dependency,w.deadline<=c.clock FROM waits w JOIN control c USING(scope) JOIN work job ON job.scope=w.scope AND job.op=w.op WHERE w.scope=? AND job.phase<4")?;
        let edges = q
            .query_map([scope], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    (r.get::<_, String>(1)?, r.get::<_, bool>(2)?),
                ))
            })?
            .collect::<rusqlite::Result<BTreeMap<_, _>>>()?;
        let mut cycles = BTreeSet::new();
        let mut stalled = BTreeSet::new();
        let mut done = BTreeSet::new();
        for start in edges.keys() {
            let mut path = vec![];
            let mut positions = BTreeMap::new();
            let mut id = start;
            while let Some((dep, expired)) = edges.get(id) {
                if done.contains(id) {
                    break;
                }
                if *expired {
                    stalled.insert(id);
                }
                if let Some(pos) = positions.insert(id, path.len()) {
                    cycles.extend(path[pos..].iter().copied());
                    break;
                }
                path.push(id);
                id = dep;
            }
            done.extend(path);
        }
        Ok(json!({"WaitCycle":cycles,"WorkflowStalled":stalled}))
    }
}
