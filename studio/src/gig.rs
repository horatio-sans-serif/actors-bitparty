//! The schedule owns instants, never a mutable reference to the stage or its clock.
//! A local wall time must be resolved to a specific instant before submission.
//! Replay uses only the recorded request and the venue catalog in the initial state.
use crate::actor::{Command, Previous};
use serde::Deserialize;
use serde_json::{Value, json};

pub fn initial() -> Value {
    json!({
        "id":"brunch","title":"Brunch","schedule":null,
        "actual":{"startMs":null,"endMs":null},
        "venues":[
            {"id":"harbor","name":"Harbor Hall","type":"Other","zone":"America/New_York","contact":null},
            {"id":"cedar","name":"Cedar Room","type":"Bar","zone":"America/Los_Angeles","contact":null},
            {"id":"garden","name":"Garden Court","type":"Backyard Party","zone":"Europe/London","contact":null},
            {"id":"patan","name":"Patan Loft","type":"Other","zone":"Asia/Kathmandu","contact":null}
        ]
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Schedule {
    venue: String,
    zone: String,
    start_ms: i64,
    finish: Finish,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Finish {
    DurationMinutes(i64),
    EndMs(i64),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Actual {
    // Both keys must be present. Null explicitly clears a recorded instant.
    start_ms: Value,
    end_ms: Value,
}

const MINUTE: i64 = 60_000;
fn instant(ms: i64) -> Result<i64, &'static str> {
    // Whole UTC minutes within the four-digit Gregorian year representation.
    if !(-62_135_596_800_000..=253_402_300_740_000).contains(&ms) || ms % MINUTE != 0 {
        return Err("BadInstant");
    }
    Ok(ms)
}
fn optional(value: &Value) -> Result<Option<i64>, &'static str> {
    if value.is_null() {
        Ok(None)
    } else {
        instant(value.as_i64().ok_or("BadInstant")?).map(Some)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Undo {
    operation: uuid::Uuid,
}

pub fn reduce(
    state: &Value,
    cmd: &Command,
    previous: Option<&Previous>,
) -> Result<Value, &'static str> {
    let mut next = state.clone();
    match cmd.action.as_str() {
        "UndoGigAnnotation" => {
            let undo: Undo =
                serde_json::from_value(cmd.payload.clone()).map_err(|_| "BadSchema")?;
            let prior = previous
                .filter(|p| p.operation == undo.operation)
                .ok_or("NoHistory")?;
            // Even undoing the first note leaves a private history. Retain the
            // directory and copy only the earlier annotation list.
            next["directory"]["annotations"] = prior.state["directory"]
                .get("annotations")
                .cloned()
                .unwrap_or_else(|| json!([]));
        }
        "ScheduleGig" => {
            let p: Schedule =
                serde_json::from_value(cmd.payload.clone()).map_err(|_| "BadSchema")?;
            let venue = state["venues"]
                .as_array()
                .and_then(|items| items.iter().find(|v| v["id"] == p.venue))
                .ok_or("UnknownVenue")?;
            if venue["zone"] != p.zone {
                return Err("VenueZone");
            }
            let start = instant(p.start_ms)?;
            let end = match p.finish {
                Finish::DurationMinutes(minutes) => {
                    let ms = minutes
                        .checked_mul(MINUTE)
                        .filter(|v| *v > 0)
                        .ok_or("BadDuration")?;
                    instant(start.checked_add(ms).ok_or("BadDuration")?)?
                }
                Finish::EndMs(ms) => instant(ms)?,
            };
            if end <= start {
                return Err("EndBeforeStart");
            }
            next["schedule"] = json!({"venue":p.venue,"zone":p.zone,"startMs":start,
                "durationMinutes":(end-start)/MINUTE,"endMs":end});
        }
        "RecordGigTimes" => {
            if state["schedule"].is_null() {
                return Err("NoSchedule");
            }
            let p: Actual = serde_json::from_value(cmd.payload.clone()).map_err(|_| "BadSchema")?;
            if let (Some(start), Some(end)) = (optional(&p.start_ms)?, optional(&p.end_ms)?)
                && end <= start
            {
                return Err("EndBeforeStart");
            }
            next["actual"] = cmd.payload.clone();
        }
        _ => return crate::directory::edit(state, cmd),
    }
    Ok(next)
}
