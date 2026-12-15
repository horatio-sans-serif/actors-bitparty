//! Brunch input planning v1. Only private assignments reference people.
//! Soundcheck routes are derived from validated selections, never a draft show.
use crate::actor::Command;
use serde::Deserialize;
use serde_json::{Value, json};

const GUITAR: &str = "brunch.guitar";
const VOCAL: &str = "brunch.vocal";
const DEVICES: [&str; 2] = ["A", "B"];

struct Spec {
    id: &'static str,
    strip: u8,
    source: &'static str,
    roles: &'static [&'static str],
    labels: &'static [&'static str],
}
const LINES: [Spec; 2] = [
    Spec {
        id: GUITAR,
        strip: 1,
        source: "Instrument",
        roles: &["Guitarist"],
        labels: &["Guitar", "Acoustic", "Electric"],
    },
    Spec {
        id: VOCAL,
        strip: 2,
        source: "Microphone",
        roles: &["Singer", "Backup Singer"],
        labels: &["Vocal", "Lead vocal", "Backing vocal"],
    },
];
pub fn catalog() -> Value {
    let lines: Vec<_> = LINES
        .iter()
        .map(|l| {
            json!({"id":l.id,"strip":l.strip,"source":l.source,
            "roles":l.roles,"labels":l.labels})
        })
        .collect();
    json!({"lines":lines,"devices":DEVICES,"channels":4})
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bind {
    line: String,
    role: String,
    person: String,
    device: String,
    channel: u8,
    width: u8,
    label: String,
    monitor: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Clear {
    line: String,
}

fn spec(id: &str) -> Result<&'static Spec, &'static str> {
    LINES.iter().find(|l| l.id == id).ok_or("MissingLine")
}
impl Bind {
    fn checked_route(&self, s: &Value) -> Result<Value, &'static str> {
        let l = spec(&self.line)?;
        let person = &s["directory"]["people"][&self.person];
        if person["id"] != self.person {
            return Err("UnknownPerson");
        }
        if !l.roles.contains(&self.role.as_str())
            || !person["roles"]
                .as_array()
                .is_some_and(|rs| rs.iter().any(|r| r == &self.role))
        {
            return Err("RoleMismatch");
        }
        if !DEVICES.contains(&self.device.as_str()) {
            return Err("UnknownDevice");
        }
        if !(1..=2).contains(&self.width) || self.channel == 0 || self.channel > 5 - self.width {
            return Err("BadChannel");
        }
        if !l.labels.contains(&self.label.as_str())
            || !matches!(self.monitor.as_str(), "off" | "meter")
        {
            return Err("BadSchema");
        }
        let channels: Vec<u8> = (self.channel..self.channel + self.width).collect();
        for other in LINES.iter().filter(|other| other.id != l.id) {
            let peer = &s["directory"]["assignments"][other.id];
            if peer.is_null() {
                continue;
            }
            let shared = peer["person"] == self.person;
            let same = peer["line"]["device"] == self.device;
            if shared && !same {
                return Err("PlayerDevice");
            }
            if !shared && same {
                return Err("DeviceOccupied");
            }
            if same
                && peer["line"]["channels"]
                    .as_array()
                    .ok_or("BadChannel")?
                    .iter()
                    .any(|c| channels.iter().any(|n| c == n))
            {
                return Err("ChannelOccupied");
            }
        }
        Ok(
            json!({"id":l.id,"strip":l.strip,"label":self.label,"source":l.source,
            "device":self.device,"interface":format!("sim-{}-4",self.device),"channels":channels,
            "chain":"dry/1","route":"desk","monitor":self.monitor}),
        )
    }
}

pub fn keep_roles(state: &Value, id: &str, roles: &[String]) -> Result<(), &'static str> {
    for line in &LINES {
        let a = &state["directory"]["assignments"][line.id];
        if a["person"] == id && !roles.iter().any(|r| a["role"] == *r) {
            return Err("RoleInUse");
        }
    }
    Ok(())
}

pub fn edit(s: &Value, cmd: &Command) -> Result<Value, &'static str> {
    let mut next = s.clone();
    match cmd.action.as_str() {
        "BindLine" => {
            let p: Bind = serde_json::from_value(cmd.payload.clone()).map_err(|_| "BadSchema")?;
            let route = p.checked_route(s)?;
            let old = &s["directory"]["assignments"][&p.line];
            // Retain identity for edits. A binding created after an explicit clear gets a new ID.
            let id = old
                .get("id")
                .cloned()
                .unwrap_or_else(|| json!(cmd.operation_id));
            next["directory"]["assignments"][&p.line] =
                json!({"id":id,"role":p.role,"person":p.person,"line":route});
        }
        "ClearLine" => {
            let p: Clear = serde_json::from_value(cmd.payload.clone()).map_err(|_| "BadSchema")?;
            spec(&p.line)?;
            next["directory"]["assignments"]
                .as_object_mut()
                .and_then(|m| m.remove(&p.line))
                .ok_or("UnboundLine")?;
        }
        _ => return Err("BadSchema"),
    }
    Ok(next)
}

pub fn soundcheck(gig: &Value, published: &Value) -> Result<Value, &'static str> {
    let set = &published["body"];
    if set["inputs"]["profile"] != "brunch.synthetic/1" {
        return Err("NoInputProfile");
    }
    let state = &gig["state"];
    let mut lines = vec![];
    for l in &LINES {
        let a = &state["directory"]["assignments"][l.id];
        if a.is_null() {
            return Err("UnboundLine");
        }
        let route = &a["line"];
        let channels = route["channels"].as_array().ok_or("BadChannel")?;
        // Re-derive every field from a closed set of options. Never sign a whole
        // assignment or blindly pass stored fields through into a public route.
        let b: Bind =
            serde_json::from_value(json!({"person":a["person"],"role":a["role"],"line":l.id,
            "device":route["device"],"channel":channels.first(),"width":channels.len(),
            "label":route["label"],"monitor":route["monitor"]}))
            .map_err(|_| "BadSchema")?;
        let checked = b.checked_route(state)?;
        if &checked != route {
            return Err("BadSchema");
        }
        lines.push(checked);
    }
    Ok(
        json!({"schema":"bandplan.soundcheck/1","setManifest":published["manifest"],"setRevision":set["revision"],
             "gigRevision":gig["revision"],"epoch":set["epoch"],"rate":48000,"frames":96,"lines":lines}),
    )
}
