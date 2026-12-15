use crate::actor::Command;
use serde::Deserialize;
use serde_json::{Value, json};

pub fn initial() -> Value {
    json!({"room":19,"target":21,"heat":true})
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Temperature {
    degrees: i64,
}
pub fn reduce(
    state: &Value,
    cmd: &Command,
    _: Option<&crate::actor::Previous>,
) -> Result<Value, &'static str> {
    let mut next = state.clone();
    let v: Temperature = serde_json::from_value(cmd.payload.clone()).map_err(|_| "BadSchema")?;
    let field = match cmd.action.as_str() {
        "SetTarget" if (5..=32).contains(&v.degrees) => "target",
        "ReadSensor" if (-40..=60).contains(&v.degrees) => "room",
        _ => return Err("BadSchema"),
    };
    next[field] = json!(v.degrees);
    next["heat"] = json!(next["room"].as_i64() < next["target"].as_i64());
    Ok(next)
}
