//! A scoped local ActorChanged feed. Only this adapter owns the recipient
//! database. No handler, client payload or replay can select a destination.
use super::*;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, time::Duration};
use uuid::Uuid;
#[path = "retry.rs"]
mod retry;

#[derive(PartialEq)]
pub(super) struct Binding {
    recipient: String,
    pub(super) after_seq: i64,
}

pub(crate) fn paired(host: &Host) -> bool {
    host.binding.is_some()
}

pub(crate) fn due_in(feed: Option<&LocalFeed>, h: &Host) -> Result<Duration> {
    let Some(due) = feed.and_then(|f| f.wake) else {
        return Ok(Duration::MAX);
    };
    Ok(Duration::from_millis(
        due.saturating_sub(h.clock.now()?).max(0) as u64,
    ))
}

pub(super) fn binding(db: &Connection) -> Result<Option<Binding>> {
    Ok(db
        .query_row(
            "SELECT recipient,after_seq FROM feed_binding WHERE id=1",
            [],
            |row| {
                Ok(Binding {
                    recipient: row.get(0)?,
                    after_seq: row.get(1)?,
                })
            },
        )
        .optional()?)
}

// Field names only. The local recipient never receives a draft or command payload.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Notice {
    schema: String,
    recipient: String,
    scope: String,
    actor: String,
    operation: Uuid,
    ordinal: i64,
    revision: i64,
    epoch: i64,
    graph: i64,
    event: i64,
    changed: Vec<String>,
}

pub(super) fn enqueue(
    tx: &Transaction<'_>,
    b: &Binding,
    c: &Command,
    event: i64,
    prior: &str,
    next: &Value,
) -> Result<()> {
    let old: Value = serde_json::from_str(prior)?;
    let changed = match (old.as_object(), next.as_object()) {
        (Some(a), Some(z)) => a
            .keys()
            .chain(z.keys())
            .filter(|k| a.get(*k) != z.get(*k))
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
        _ if old != *next => vec!["$".into()],
        _ => vec![],
    };
    let scope = &c.scope_id;
    let target = &c.target_actor_id;
    let op = c.operation_id.to_string();
    let ordinal: i64 = tx.query_row(
        "SELECT coalesce(max(ordinal),0)+1 FROM feed_outbox WHERE scope=? AND target=?",
        params![scope, target],
        |r| r.get(0),
    )?;
    let mut doc = serde_json::to_value(Notice {
        schema: "ActorChanged/1".into(),
        recipient: b.recipient.clone(),
        scope: scope.clone(),
        actor: target.clone(),
        operation: c.operation_id,
        ordinal,
        revision: c.expected_revision + 1,
        epoch: c.authority_epoch,
        graph: c.graph_revision,
        event,
        changed,
    })?;
    let budget = serde_json::to_vec(c)?.len() + quota::NOTICE_ALLOWANCE as usize;
    let mut body = doc.to_string();
    if body.len() > budget.min(262144) {
        // "$" already means that the entire projected value changed.
        // Never send a partial key list or the new value itself.
        doc["changed"] = json!(["$"]);
        body = doc.to_string();
        if body.len() > budget.min(262144) {
            return Err("invalid notification identity size".into());
        }
    }
    let pin = hash(&doc);
    tx.execute(
        "INSERT INTO feed_outbox(scope,target,op,ordinal,cursor,body,digest) VALUES(?,?,?,?,?,?,?)",
        params![scope, target, op, ordinal, event, body, pin],
    )?;
    let intent = json!({"type":"ActorChanged","action":c.action,"event":event,"delivery":pin});
    if tx.execute(
        "UPDATE intents SET message=? WHERE scope=? AND op=? AND target=?",
        params![intent.to_string(), scope, op, target],
    )? != 1
    {
        return Err("missing committed intent".into());
    }
    Ok(())
}

struct Pending {
    notice: Notice,
    pin: String,
    body: String,
    uncertain: bool,
}

impl Pending {
    fn load(h: &Host, scope: &str, target: &str) -> Result<Option<Self>> {
        let Some(binding) = &h.binding else {
            return Ok(None);
        };
        let mut stmt = h.db.prepare(
            "SELECT f.op,f.ordinal,f.cursor,f.body,f.digest,f.state,a.epoch,a.graph,a.rev
             FROM feed_outbox f JOIN actors a ON a.scope=f.scope AND a.id=f.target
             JOIN control c ON c.scope=f.scope
             WHERE f.scope=? AND f.target=? AND f.state!='confirmed' AND c.paused=0
             ORDER BY f.ordinal LIMIT 1",
        )?;
        let mut rows = stmt.query(params![scope, target])?;
        let Some(r) = rows.next()? else {
            return Ok(None);
        };
        let body: String = r.get(3)?;
        let pin: String = r.get(4)?;
        let n: Notice = serde_json::from_str(&body)?;
        let cmd = snapshots::committed(&h.db, scope, target, n.event)?;
        if n.schema != "ActorChanged/1"
            || n.recipient != binding.recipient
            || n.scope != scope
            || n.actor != target
            || n.operation.to_string() != r.get::<_, String>(0)?
            || n.operation != cmd.operation_id
            || n.ordinal != r.get::<_, i64>(1)?
            || n.event != r.get::<_, i64>(2)?
            || n.revision != cmd.expected_revision + 1
            || n.revision > r.get::<_, i64>(8)?
            || n.epoch != cmd.authority_epoch
            || n.epoch != r.get::<_, i64>(6)?
            || n.graph != cmd.graph_revision
            || n.graph != r.get::<_, i64>(7)?
            || hash(&serde_json::to_value(&n)?) != pin
        {
            return Err("outbound notification mismatch".into());
        }
        Ok(Some(Self {
            notice: n,
            pin,
            body,
            uncertain: r.get::<_, String>(5)? == "unknown",
        }))
    }
}

// The receiver's counter is deliberately non-idempotent. Advancing it and
// saving a receipt share the receiver transaction, never the sender's.
const SCHEMA:&str="
    PRAGMA journal_mode=WAL;
    PRAGMA synchronous=FULL;
    CREATE TABLE identity(id INTEGER PRIMARY KEY CHECK(id=1),recipient TEXT NOT NULL);
    CREATE TABLE counters(scope TEXT NOT NULL,actor TEXT NOT NULL,total INTEGER NOT NULL,PRIMARY KEY(scope,actor));
    CREATE TABLE received(
        scope TEXT NOT NULL, actor TEXT NOT NULL, op TEXT NOT NULL, ordinal INTEGER NOT NULL,
        body TEXT NOT NULL, digest TEXT NOT NULL, receipt TEXT NOT NULL UNIQUE, stamp TEXT NOT NULL,
        PRIMARY KEY(scope,op), UNIQUE(scope,actor,ordinal));";

pub(crate) struct LocalFeed {
    db: Connection,
    recipient: String,
    wake: Option<i64>,
    #[cfg(test)]
    pub(crate) timings: Option<Vec<crate::tests::paired::Span>>,
}

impl LocalFeed {
    pub(crate) fn open(h: &mut Host, dir: &Path) -> Result<Self> {
        let path = dir.join("local-changes.sqlite");
        if path.is_symlink() {
            return Err("unexpected local feed link".into());
        }
        let recipient = match &h.binding {
            Some(b) => b.recipient.clone(),
            None => {
                if path.try_exists()?
                    || h.db
                        .query_row("SELECT EXISTS(SELECT 1 FROM feed_outbox)", [], |r| {
                            r.get::<_, bool>(0)
                        })?
                {
                    return Err("existing local delivery records without a binding".into());
                }
                let recipient = Uuid::new_v4().to_string();
                let tx = h.db.transaction()?;
                tx.execute(
                    "INSERT INTO feed_binding VALUES(1,?,(SELECT coalesce(max(seq),0) FROM work))",
                    [&recipient],
                )?;
                let db = Connection::open(&path)?;
                db.execute_batch(SCHEMA)?;
                db.execute("INSERT INTO identity VALUES(1,?)", [&recipient])?;
                tx.commit()?;
                h.binding = binding(&h.db)?;
                recipient
            }
        };
        // A missing destination after a backup restore must never become an
        // empty ledger. Only an explicitly paired store can resolve an unknown.
        let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        db.busy_timeout(Duration::ZERO)?;
        db.execute_batch("PRAGMA synchronous=FULL;")?;
        let actual: String =
            db.query_row("SELECT recipient FROM identity WHERE id=1", [], |r| {
                r.get(0)
            })?;
        if actual != recipient {
            return Err("wrong local change recipient".into());
        }
        Ok(Self {
            db,
            recipient,
            wake: None,
            #[cfg(test)]
            timings: None,
        })
    }

    // Return None only for a provably empty next position. A missing or
    // conflicting earlier receipt is a fault, never permission to resend.
    fn lookup(db: &Connection, item: &Pending) -> Result<Option<String>> {
        let n = &item.notice;
        let id: String = db.query_row("SELECT recipient FROM identity WHERE id=1", [], |r| {
            r.get(0)
        })?;
        if id != n.recipient {
            return Err("recipient identity changed".into());
        }
        let total: i64 = db.query_row(
            "SELECT coalesce((SELECT total FROM counters WHERE scope=? AND actor=?),0)",
            params![n.scope, n.actor],
            |r| r.get(0),
        )?;
        let op = n.operation.to_string();
        let mut q = db.prepare(
            "SELECT actor,ordinal,digest,body,receipt,stamp FROM received WHERE scope=? AND op=?",
        )?;
        let mut rows = q.query(params![n.scope, op])?;
        if let Some(r) = rows.next()? {
            let receipt: String = r.get(4)?;
            if r.get::<_, String>(0)? != n.actor
                || r.get::<_, i64>(1)? != n.ordinal
                || r.get::<_, String>(2)? != item.pin
                || r.get::<_, String>(3)? != item.body
                || total < n.ordinal
                || Uuid::parse_str(&receipt)?.is_nil()
                || hash(&json!([id, item.pin, receipt])) != r.get::<_, String>(5)?
            {
                return Err("receipt conflict".into());
            }
            return Ok(Some(receipt));
        }
        let end: i64 = db.query_row(
            "SELECT coalesce(max(ordinal),0) FROM received WHERE scope=? AND actor=?",
            params![n.scope, n.actor],
            |r| r.get(0),
        )?;
        if total != n.ordinal - 1 || end != total {
            return Err("recipient sequence gap".into());
        }
        Ok(None)
    }

    fn accept(tx: Transaction<'_>, item: &Pending) -> Result<String> {
        if let Some(receipt) = Self::lookup(&tx, item)? {
            return Ok(receipt);
        }
        let n = &item.notice;
        let receipt = Uuid::new_v4().to_string();
        let stamp = hash(&json!([n.recipient, item.pin, receipt]));
        tx.execute("INSERT INTO counters VALUES(?,?,1) ON CONFLICT(scope,actor) DO UPDATE SET total=total+1",
            params![n.scope,n.actor])?;
        tx.execute(
            "INSERT INTO received VALUES(?,?,?,?,?,?,?,?)",
            params![
                n.scope,
                n.actor,
                n.operation.to_string(),
                n.ordinal,
                item.body,
                item.pin,
                receipt,
                stamp
            ],
        )?;
        #[cfg(test)]
        crate::tests::barrier("feed-receiving")?;
        tx.commit()?;
        #[cfg(test)]
        crate::tests::barrier("feed-received")?;
        Ok(receipt)
    }

    // A redrive is a local operator action naming the original operation.
    // Recovery by itself is only allowed to look up a missing acknowledgement.
    pub(crate) fn advance(
        &mut self,
        h: &mut Host,
        scope: &str,
        target: &str,
        redrive: Option<Uuid>,
    ) -> Result<bool> {
        #[cfg(test)]
        let entered = std::time::Instant::now();
        #[cfg(test)]
        let mut work = None;
        if h.binding.as_ref().map(|b| &b.recipient) != Some(&self.recipient)
            || binding(&h.db)? != h.binding
        {
            return Err("unbound change recipient".into());
        }
        let Some(item) = Pending::load(h, scope, target)? else {
            return Ok(false);
        };
        let n = &item.notice;
        let plan = retry::Plan::load(h, n)?;
        if let Some(op) = redrive
            && (op != n.operation || (!item.uncertain && !plan.exhausted()))
        {
            return Err("redrive does not match the held delivery".into());
        }
        let op = n.operation.to_string();
        let receipt = match Self::lookup(&self.db, &item)? {
            Some(found) => found,
            None if item.uncertain && redrive.is_none() => return Ok(false),
            None => {
                if !item.uncertain && !plan.eligible(h, n, redrive.is_some(), &mut self.wake)? {
                    return Ok(false);
                }
                // Reserve the recipient writer before the durable claim. Only a
                // failed reservation proves we never entered the effect call.
                let reservation = match self
                    .db
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                {
                    Ok(tx) => tx,
                    Err(error)
                        if redrive.is_none()
                            && error.sqlite_error_code()
                                == Some(rusqlite::ErrorCode::DatabaseBusy) =>
                    {
                        plan.defer(h, n, &mut self.wake)?;
                        return Ok(false);
                    }
                    Err(error) => return Err(error.into()),
                };
                if !item.uncertain && !plan.eligible(h, n, redrive.is_some(), &mut self.wake)? {
                    return Ok(false);
                }
                // Durable uncertainty starts BEFORE the side-effecting call.
                #[cfg(test)]
                let writing = std::time::Instant::now();
                let tx = h.db.transaction()?;
                if tx.execute("UPDATE feed_outbox SET state='unknown',attempts=attempts+1 WHERE scope=? AND op=? AND digest=? AND state=?",
                    params![scope,op,item.pin,if item.uncertain {"unknown"} else {"queued"}])?!=1 {
                    return Err("delivery claim failed".into())
                }
                if redrive.is_some() {
                    tx.execute("INSERT INTO audit(scope,code,op,policy) VALUES(?,'LocalChangeRedrive',?,1)",params![scope,op])?;
                }
                tx.commit()?;
                #[cfg(test)]
                crate::tests::barrier("feed-claimed")?;
                #[cfg(test)]
                let claimed = std::time::Instant::now();
                let receipt = Self::accept(reservation, &item)?;
                #[cfg(test)]
                {
                    work = Some((writing, claimed, std::time::Instant::now()));
                }
                receipt
            }
        };
        let stamp = hash(&json!([self.recipient, item.pin, receipt]));
        if h.db.execute("UPDATE feed_outbox SET state='confirmed',receipt=?,stamp=? WHERE scope=? AND target=? AND op=? AND digest=? AND state!='confirmed'",
                        params![receipt,stamp,scope,target,op,item.pin])?!=1 {
            return Err("delivery acknowledgement failed".into())
        }
        #[cfg(test)]
        if let Some((writing, claimed, received)) = work
            && let Some(spans) = &mut self.timings
        {
            spans.push(crate::tests::paired::Span {
                op: n.operation,
                entered,
                writing,
                claimed,
                received,
                confirmed: std::time::Instant::now(),
            });
        }
        #[cfg(test)]
        crate::tests::barrier("feed-confirmed")?;
        Ok(true)
    }
}

// A bounded pass per scheduling turn. A waiting route cannot stop a different
// actor. Receipts are attached only to the live view, never to the event pin.
impl LocalFeed {
    pub(crate) fn pass(&mut self, h: &mut Host) -> Result<bool> {
        self.wake = None;
        let routes=h.db.prepare("SELECT DISTINCT f.scope,f.target FROM feed_outbox f JOIN control c ON f.scope=c.scope
                WHERE f.state!='confirmed' AND c.paused=0 ORDER BY f.scope,f.target")?
            .query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut advanced = false;
        for (scope, target) in routes {
            match self.advance(h, &scope, &target, None) {
                Ok(progress) => {
                    advanced |= progress;
                    h.feed_faults.remove(&(scope, target));
                }
                Err(_) => {
                    h.feed_faults.insert((scope, target));
                }
            }
        }
        Ok(advanced)
    }
}

pub(super) fn decorate(
    db: &Connection,
    scope: &str,
    target: &str,
    rows: &mut [Value],
    view: &mut Value,
) -> Result<()> {
    let mut query = db.prepare_cached(
        "SELECT f.ordinal,f.state,f.receipt,f.body,f.digest,f.stamp,b.recipient,i.message
        FROM feed_outbox f LEFT JOIN feed_binding b ON b.id=1
        LEFT JOIN intents i ON (i.scope,i.target,i.op)=(f.scope,f.target,f.op)
        WHERE f.scope=? AND f.target=? AND f.op=? AND f.cursor=?",
    )?;
    for event in rows {
        if event["step"] != "committed" {
            continue;
        }
        let mut found = query.query(params![
            scope,
            target,
            event["operation_id"].as_str(),
            event["cursor"].as_i64()
        ])?;
        if let Some(r) = found.next()? {
            let body: String = r.get(3)?;
            let receipt: Option<String> = r.get(2)?;
            let pin: String = r.get(4)?;
            let intent = r
                .get::<_, Option<String>>(7)?
                .and_then(|raw| serde_json::from_str::<Value>(&raw).ok());
            if let Ok(n) = serde_json::from_str::<Notice>(&body)
                && n.schema == "ActorChanged/1"
                && r.get::<_, Option<String>>(6)?.as_ref() == Some(&n.recipient)
                && intent.as_ref().is_some_and(|v| v["delivery"] == pin)
                && receipt
                    .as_ref()
                    .map(|id| hash(&json!([n.recipient, pin, id])))
                    == r.get::<_, Option<String>>(5)?
                && n.scope == scope
                && n.actor == target
                && n.operation.to_string() == event["operation_id"]
                && n.ordinal == r.get::<_, i64>(0)?
                && event["revision"] == n.revision
                && event["cursor"] == n.event
                && hash(&serde_json::to_value(&n)?) == pin
            {
                event["delivery"] = json!({"ordinal":n.ordinal,"state":r.get::<_,String>(1)?,
                    "receipt":receipt,"changed":n.changed});
            } else {
                view["deliveryFault"] = json!(true);
            }
        }
    }
    let held:Option<String>=db.query_row("SELECT op FROM feed_outbox WHERE scope=? AND target=? AND state='unknown' ORDER BY ordinal LIMIT 1",
         params![scope,target], |r|r.get(0)).optional()?;
    if let Some(op) = held {
        view["uncertainDelivery"] = json!(op)
    }
    retry::decorate(db, scope, target, view)?;
    Ok(())
}
