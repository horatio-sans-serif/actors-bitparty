//! Sparse role records for the Brunch fixture. Only authored stage cues belong here.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Notes {
    #[serde(default, skip_serializing_if = "Guitar::empty")]
    guitar: Guitar,
    #[serde(default, skip_serializing_if = "Singer::empty")]
    singer: Singer,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Instrument {
    Category(String),
    Id(String),
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Guitar {
    #[serde(skip_serializing_if = "Option::is_none")]
    capo: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tuning: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    instrument: Option<Instrument>,
}
impl Guitar {
    fn empty(&self) -> bool {
        self.capo.is_none() && self.tuning.is_none() && self.instrument.is_none()
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Singer {
    #[serde(skip_serializing_if = "Option::is_none")]
    entrance: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    phrasing: Option<String>,
}
impl Singer {
    fn empty(&self) -> bool {
        self.entrance.is_none() && self.phrasing.is_none()
    }
}

fn good(s: &str, limit: usize) -> bool {
    !s.is_empty()
        && s.len() <= limit
        && s.trim() == s
        && !s
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

impl Notes {
    pub(super) fn empty(&self) -> bool {
        self.guitar.empty() && self.singer.empty()
    }

    // Replace a single authored role. Omitting a field restores inheritance.
    pub(super) fn save(&mut self, role: &str, record: Value) -> Result<(), &'static str> {
        match role {
            "guitar" => {
                let g: Guitar = serde_json::from_value(record.clone()).map_err(|_| "BadSchema")?;
                if json!(g) != record
                    || g.capo.is_some_and(|n| n > 24)
                    || g.tuning.as_deref().is_some_and(|s| !good(s, 40))
                    || !match &g.instrument {
                        None => true,
                        Some(Instrument::Category(c)) => {
                            matches!(c.as_str(), "Guitar" | "Bass" | "Drums" | "Keys")
                        }
                        Some(Instrument::Id(id)) => matches!(
                            id.as_str(),
                            "brunch.steel" | "brunch.nylon" | "brunch.electric"
                        ),
                    }
                {
                    return Err("BadSchema");
                }
                self.guitar = g;
            }
            "singer" => {
                let s: Singer = serde_json::from_value(record.clone()).map_err(|_| "BadSchema")?;
                if json!(s) != record
                    || [s.entrance.as_deref(), s.phrasing.as_deref()]
                        .into_iter()
                        .flatten()
                        .any(|t| !good(t, 96))
                {
                    return Err("BadSchema");
                }
                self.singer = s;
            }
            _ => return Err("BadSchema"),
        }
        Ok(())
    }

    pub(super) fn resolved(&self, patch: &Self) -> Value {
        let mut result = json!(self);
        for (role, fields) in json!(patch).as_object().unwrap() {
            let dest = result
                .as_object_mut()
                .unwrap()
                .entry(role)
                .or_insert_with(|| json!({}));
            dest.as_object_mut()
                .unwrap()
                .extend(fields.as_object().unwrap().clone());
        }
        result
    }
}
