//! Busy before entering the receiver transaction is the only retryable case.
//! The actor clock, operation identity and retry history survive restart.
use super::*;

pub(super) struct Plan {
    start: i64,
    sequence: i64,
    observed: i64,
    due: Option<i64>,
    reason: String,
}

fn delay(n: &Notice, sequence: i64) -> Result<i64> {
    let width = 200_i64 << (sequence - 1);
    // Fixed for one operation and retry number, dispersed between operations.
    let hex = hash(&json!([n.scope, n.actor, n.operation, sequence]));
    Ok(width + i64::from_str_radix(&hex[..8], 16)? % width)
}

fn schedule(wake: &mut Option<i64>, due: i64) {
    *wake = Some(wake.map_or(due, |earliest| earliest.min(due)));
}

impl Plan {
    pub(super) fn load(h: &Host, n: &Notice) -> Result<Self> {
        let op = n.operation.to_string();
        let start: i64 = h.db.query_row(
            "SELECT admitted_ms FROM work WHERE scope=? AND op=?",
            params![n.scope, op],
            |r| r.get(0),
        )?;
        let mut plan = Self {
            start,
            sequence: 0,
            observed: start,
            due: None,
            reason: String::new(),
        };
        let mut stmt = h.db.prepare_cached(
            "SELECT seq,observed,due,reason FROM feed_delay WHERE scope=? AND op=? ORDER BY seq",
        )?;
        let mut rows = stmt.query(params![n.scope, op])?;
        while let Some(r) = rows.next()? {
            let (seq, at, due, reason): (i64, i64, Option<i64>, String) =
                (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
            if seq != plan.sequence + 1
                || (plan.sequence > 0 && plan.reason != "Busy")
                || (reason == "Busy"
                    && (seq > 5
                        || at < plan.due.unwrap_or(start)
                        || time_fault(start, at).is_some()
                        || due != Some(plan.next(n, at)?)))
                || (reason == "Exhausted" && seq != 6)
            {
                return Err("invalid delivery retry history".into());
            }
            plan.sequence = seq;
            plan.observed = at;
            plan.due = due;
            plan.reason = reason;
        }
        Ok(plan)
    }

    pub(super) fn exhausted(&self) -> bool {
        self.reason == "Exhausted"
    }

    fn next(&self, n: &Notice, now: i64) -> Result<i64> {
        let next = now.saturating_add(delay(n, self.sequence + 1)?);
        Ok(if self.start > 0 {
            next.min(self.start.saturating_add(INTERACTIVE_MS))
        } else {
            next
        })
    }

    fn save(&self, h: &Host, n: &Notice, now: i64, due: Option<i64>, reason: &str) -> Result<()> {
        h.db.execute(
            "INSERT INTO feed_delay(scope,op,seq,observed,due,reason) VALUES(?,?,?,?,?,?)",
            params![
                n.scope,
                n.operation.to_string(),
                self.sequence + 1,
                now,
                due,
                reason
            ],
        )?;
        Ok(())
    }

    fn fault(&self, now: i64) -> Option<&'static str> {
        if now < self.observed {
            Some("ClockInvalid")
        } else {
            time_fault(self.start, now)
        }
    }

    pub(super) fn eligible(
        &self,
        h: &Host,
        n: &Notice,
        manual: bool,
        wake: &mut Option<i64>,
    ) -> Result<bool> {
        let now = h.clock.now()?;
        if self.sequence > 0 && self.due.is_none() {
            return Ok(self.exhausted() && manual && self.fault(now).is_none());
        }
        if let Some(fault) = self.fault(now) {
            self.save(h, n, now, None, fault)?;
            return Ok(false);
        }
        if let Some(due) = self.due
            && due > now
        {
            schedule(wake, due);
            return Ok(false);
        }
        Ok(true)
    }

    pub(super) fn defer(&self, h: &Host, n: &Notice, wake: &mut Option<i64>) -> Result<()> {
        let now = h.clock.now()?;
        if let Some(fault) = self.fault(now) {
            return self.save(h, n, now, None, fault);
        }
        if self.sequence >= 5 {
            return self.save(h, n, now, None, "Exhausted");
        }
        let due = self.next(n, now)?;
        self.save(h, n, now, Some(due), "Busy")?;
        schedule(wake, due);
        Ok(())
    }
}

pub(super) fn decorate(db: &Connection, scope: &str, target: &str, view: &mut Value) -> Result<()> {
    let item = db
        .query_row(
            "SELECT f.op,d.seq,d.reason,d.observed,d.due
         FROM feed_outbox f JOIN feed_delay d ON (f.scope,f.op)=(d.scope,d.op)
         WHERE f.scope=? AND f.target=? AND f.state='queued' ORDER BY f.ordinal,d.seq DESC LIMIT 1",
            params![scope, target],
            |r| {
                Ok(json!({"operation":r.get::<_,String>(0)?,
           "retry":r.get::<_,i64>(1)?.min(5),"reason":r.get::<_,String>(2)?,
           "observedMs":r.get::<_,i64>(3)?,"dueMs":r.get::<_,Option<i64>>(4)?}))
            },
        )
        .optional()?;
    if let Some(v) = item {
        view["deliveryDelay"] = v;
    }
    Ok(())
}
