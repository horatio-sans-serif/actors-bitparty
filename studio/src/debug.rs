//! Restricted predicates and recorded assertions for the isolated editor.
use crate::{
    actor::Command,
    host::{Host, Result, hash},
};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::time::Instant;

fn field(target: &str, action: &str) -> Option<(&'static str, i64, i64)> {
    match (target, action) {
        ("logic", "RunHandler") => Some(("input", i32::MIN as i64, i32::MAX as i64)),
        ("set", "SetReverb") => Some(("wet", 0, 100)),
        ("set", "SetTempo") => Some(("bpm", 20, 400)),
        ("room", "SetTarget") => Some(("degrees", 5, 32)),
        ("room", "ReadSensor") => Some(("degrees", -40, 60)),
        _ => None,
    }
}

// Store an action or a bounded action=value pair. Existing action-only rows still work.
// Only these named scalar fields can be inspected. Never evaluate a user expression.
pub fn compile(target: &str, request: &Value) -> Option<String> {
    let action = request["action"].as_str()?;
    let scalar = field(target, action);
    if scalar.is_none()
        && !matches!(
            (target, action),
            ("gig", "ScheduleGig" | "RecordGigTimes")
                | (
                    "set",
                    "Duplicate" | "Move" | "Publish" | "Cue" | "SaveScene"
                )
        )
    {
        return None;
    }
    match request.get("equals") {
        None => Some(action.to_owned()),
        Some(input) => {
            let n = input.as_i64()?;
            let (_, min, max) = scalar?;
            (min..=max).contains(&n).then(|| format!("{action}={n}"))
        }
    }
}

pub fn matches(rule: &str, c: &Command) -> bool {
    let (action, expected) = match rule.split_once('=') {
        None => return rule == c.action,
        Some(pair) => pair,
    };
    if c.action != action {
        return false;
    }
    let Some((key, min, max)) = field(&c.target_actor_id, action) else {
        return false;
    };
    let Ok(n) = expected.parse::<i64>() else {
        return false;
    };
    (min..=max).contains(&n) && c.payload[key].as_i64() == Some(n)
}

impl Host {
    pub fn latest_check(&self, scope: &str, target: &str) -> Result<Value> {
        let row = self.db.query_row(
            "SELECT record FROM assertions WHERE scope=? AND target=? ORDER BY seq DESC LIMIT 1",
            [scope,target], |r| r.get::<_,String>(0)
        ).optional()?;
        Ok(match row {
            Some(raw) => serde_json::from_str(&raw)?,
            None => Value::Null,
        })
    }

    // The worker owns the only writer, including the test interpreter. Test output has its
    // own journal and cannot be retried as a live operation with the same UUID.
    pub fn check(
        &mut self,
        scope: &str,
        target: &str,
        cmd: &Command,
        expected: i64,
    ) -> Result<Value> {
        let start = Instant::now();
        if cmd.scope_id != scope
            || cmd.target_actor_id != target
            || !matches!(
                (target, cmd.action.as_str()),
                ("set", "SetReverb") | ("room", "SetTarget") | ("logic", "TestHandler")
            )
        {
            return self.deny(scope, "PermissionDenied");
        }
        let op = cmd.operation_id.to_string();
        let digest = hash(&json!({"command":cmd,"expected":expected}));
        let prior = self
            .db
            .query_row(
                "SELECT digest,record FROM assertions WHERE scope=? AND op=?",
                [scope, &op],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?;
        if let Some((stored, record)) = prior {
            if stored != digest {
                return self.deny(scope, "OperationConflict");
            }
            return Ok(serde_json::from_str(&record)?);
        }
        if !self.get_receipt(scope, &op)?.is_null() {
            return self.deny(scope, "OperationConflict");
        }
        let p = self.predict(scope, target, cmd)?;
        if p["status"] != "tested" {
            return Ok(p);
        }
        let (subject, actual) = match target {
            "logic" => ("Draft handler".to_owned(), p["state"]["result"].as_i64()),
            "set" => {
                let rows = p["state"]["rows"].as_array().ok_or("missing tested rows")?;
                let (index, row) = rows
                    .iter()
                    .enumerate()
                    .find(|(_, r)| r["id"] == cmd.payload["slot"])
                    .ok_or("missing tested slot")?;
                (
                    format!(
                        "{} · {}",
                        index + 1,
                        row["chart"]["title"].as_str().ok_or("missing title")?
                    ),
                    row["guitar"].as_i64(),
                )
            }
            "room" => (
                "Target temperature".to_owned(),
                p["state"]["target"].as_i64(),
            ),
            _ => return self.deny(scope, "NoRoute"),
        };
        let value = actual.ok_or("non-numeric assertion")?;
        let (tick, seed, at): (i64, i64, String) = self.db.query_row(
            "SELECT clock,seed,strftime('%Y-%m-%dT%H:%M:%fZ','now') FROM control WHERE scope=?",
            [scope],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let mut record = json!({
            "schema":"goatwand.assertion/1","operation":op,"scope":scope,"target":target,
            "environment":"local-sandbox","runtime":env!("CARGO_PKG_VERSION"),
            "revision":p["basedOn"],"graph":cmd.graph_revision,"epoch":cmd.authority_epoch,
            "command":cmd,"subject":subject,"actual":value,"expected":expected,
            "result":if value==expected {"pass"} else {"fail"},
            "effects":p["effects"],"steps":p["steps"],"input":p["input"],"output":p["digest"],
            "tick":tick,"seed":seed,"verified":at,"elapsed_us":start.elapsed().as_micros() as u64
        });
        if target == "logic" {
            record["execution"] = p["state"]["execution"].clone();
        }
        self.db.execute(
            "INSERT INTO assertions(scope,op,target,digest,record) VALUES(?,?,?,?,?)",
            params![scope, op, target, digest, record.to_string()],
        )?;
        Ok(record)
    }
}
