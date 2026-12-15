//! Synthetic contacts for the local gig. These v1 fixture values are part of
//! replay. Add a new version instead of changing the meaning of an existing ID.
use crate::actor::Command;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Access {
    #[default]
    Ordinary,
    Owner,
    Retain,
}

impl Access {
    // This policy is supplied by the launcher. Never inspect a person's tags.
    pub fn permits(self, c: &Command) -> bool {
        if c.target_actor_id != "gig" || c.scope_id != "brunch" {
            return true;
        }
        match c.action.as_str() {
            "SavePerson" | "SaveVenue" | "BindLine" | "ClearLine" | "EditGigAnnotation"
            | "UndoGigAnnotation" => self != Self::Ordinary,
            "RememberVenue" => self == Self::Retain,
            _ => true,
        }
    }
}

const TYPES: &[&str] = &["Friend’s House", "Bar", "Arena", "Backyard Party", "Other"];
const ROLES: &[&str] = &[
    "Guitarist",
    "Bassist",
    "Drummer",
    "Singer",
    "Backup Singer",
    "Manager",
    "Sales",
    "Legal",
    "Roadie",
    "Tech",
    "Stagehand",
    "Marketing",
    "Graphic Design",
];
fn identities() -> Value {
    json!([
        {"id":"p-c73b1d","name":"Kit Example","email":"kit@harbor.invalid","phone":"+1 212 555 0104","notes":"Use the side entrance."},
        {"id":"p-36daf2","name":"Kit Example","email":"kit@cedar.invalid","phone":null,"notes":null},
        {"id":"p-045fb9","name":"Lou Example","email":null,"phone":null,"notes":null}
    ])
}
fn details(id: &str) -> Option<Value> {
    let (address, hours, notes) = match id {
        "harbor" => (
            "10 Example Pier",
            "09:00–22:00",
            "Load in at the east door.",
        ),
        "cedar" => ("5 Sample Walk", "11:00–23:00", "Ramp at the back."),
        "garden" => ("7 Fixture Grove", "10:00–20:00", "Meet at the gate."),
        "patan" => ("3 Demo Lane", "08:00–19:00", "Use the lift."),
        _ => return None,
    };
    Some(
        json!({"address":address,"hours":hours,"website":format!("https://{id}.invalid"),"notes":notes}),
    )
}
pub fn catalog(access: Access, state: &Value) -> Value {
    let mut profiles = json!({});
    for v in state["venues"].as_array().into_iter().flatten() {
        if let Some(id) = v["id"].as_str()
            && let Some(profile) = details(id)
        {
            profiles[id] = profile;
        }
    }
    json!({"people":identities(),"roles":ROLES,"types":TYPES,"profiles":profiles,"retention":access==Access::Retain})
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Person {
    id: String,
    roles: Vec<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Venue {
    venue: String,
    #[serde(rename = "type")]
    kind: String,
    contact: Value,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Remember {
    venue: String,
    confirm: bool,
}
fn scheduled(state: &Value, id: &str) -> Result<usize, &'static str> {
    let pos = state["venues"]
        .as_array()
        .and_then(|vs| vs.iter().position(|v| v["id"] == id))
        .ok_or("UnknownVenue")?;
    if state["schedule"]["venue"] != id {
        return Err("WrongVenue");
    }
    Ok(pos)
}
fn person(state: &Value, id: &Value) -> Result<Value, &'static str> {
    if id.is_null() {
        return Ok(Value::Null);
    }
    let key = id.as_str().ok_or("BadSchema")?;
    let found = &state["directory"]["people"][key];
    if found.is_null() || found["id"] != key {
        return Err("UnknownPerson");
    }
    Ok(found.clone())
}

pub fn edit(state: &Value, c: &Command) -> Result<Value, &'static str> {
    if matches!(c.action.as_str(), "BindLine" | "ClearLine") {
        return crate::assignment::edit(state, c);
    }
    let mut next = state.clone();
    if next["directory"].is_null() {
        next["directory"] = json!({"people":{},"history":[]});
    }
    match c.action.as_str() {
        "EditGigAnnotation" => crate::band::edit_gig(&mut next, c)?,
        "SavePerson" => {
            let p: Person = serde_json::from_value(c.payload.clone()).map_err(|_| "BadSchema")?;
            let mut record = identities()
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["id"] == p.id)
                .cloned()
                .ok_or("UnknownPerson")?;
            let mut seen = HashSet::new();
            let mut roles = Vec::new();
            if !(1..=24).contains(&p.roles.len()) {
                return Err("BadRole");
            }
            for tag in p.roles {
                if tag.chars().any(char::is_control) {
                    return Err("BadRole");
                }
                let label = tag.split_whitespace().collect::<Vec<_>>().join(" ");
                if label.chars().count() > 40
                    || !label.chars().any(char::is_alphabetic)
                    || !label
                        .chars()
                        .all(|c| c.is_alphabetic() || " -&/".contains(c))
                    || !seen.insert(label.to_lowercase())
                {
                    return Err("BadRole");
                }
                roles.push(
                    ROLES
                        .iter()
                        .copied()
                        .find(|r| r.eq_ignore_ascii_case(&label))
                        .unwrap_or(&label)
                        .to_owned(),
                );
            }
            crate::assignment::keep_roles(state, &p.id, &roles)?;
            record["roles"] = json!(roles);
            next["directory"]["people"][&p.id] = record;
        }
        "SaveVenue" => {
            let p: Venue = serde_json::from_value(c.payload.clone()).map_err(|_| "BadSchema")?;
            let pos = scheduled(state, &p.venue)?;
            if !TYPES.contains(&p.kind.as_str()) {
                return Err("BadVenueType");
            }
            person(state, &p.contact)?;
            let venue = &mut next["venues"][pos];
            venue.as_object_mut().unwrap().extend(
                details(&p.venue)
                    .ok_or("UnknownVenue")?
                    .as_object()
                    .unwrap()
                    .clone(),
            );
            venue["type"] = json!(p.kind);
            venue["contact"] = p.contact;
        }
        "RememberVenue" => {
            let p: Remember = serde_json::from_value(c.payload.clone()).map_err(|_| "BadSchema")?;
            if !p.confirm {
                return Err("ConfirmationRequired");
            }
            let venue = &state["venues"][scheduled(state, &p.venue)?];
            if venue["address"].is_null() {
                return Err("VenueIncomplete");
            }
            let contact = person(state, &venue["contact"])?;
            let copy = json!({"id":c.operation_id,"revision":c.expected_revision,"venue":venue,"contact":contact,"schedule":state["schedule"]});
            next["directory"]["history"]
                .as_array_mut()
                .ok_or("BadHistory")?
                .push(copy);
        }
        _ => return Err("BadSchema"),
    }
    Ok(next)
}
