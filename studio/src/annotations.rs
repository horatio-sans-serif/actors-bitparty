//! Editor annotations belong to the draft. They are not part of a stage Chart.
//! Set revision serializes writes, chart revision checks the editor's target.
use super::{Chart, Draft, sections};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Target {
    kind: String,
    id: String,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Annotation {
    pub(super) id: String,
    pub(super) song: String,
    target: Target,
    kind: String,
    text: String,
    scope: String,
    order: u16,
}

#[derive(Deserialize)]
#[serde(tag = "op", deny_unknown_fields)]
pub(super) enum Change {
    Save {
        id: Option<String>,
        target: Target,
        kind: String,
        text: String,
        scope: String,
        order: u16,
    },
    Remove {
        id: String,
    },
}

impl Annotation {
    pub(super) fn attached(&self, chart: &Chart) -> bool {
        let id = self.target.id.as_str();
        match self.target.kind.as_str() {
            "song" => id == self.song,
            // A field exists even when its value is empty.
            "field" => matches!(
                id,
                "title"
                    | "key"
                    | "bpm"
                    | "originalArtist"
                    | "year"
                    | "copyright"
                    | "provenance"
                    | "notes"
            ),
            "word" => chart.words.iter().any(|w| w.id == id),
            k => chart
                .arrangement
                .as_ref()
                .is_some_and(|a| a.contains(k, id)),
        }
    }
}

pub(super) fn edit(
    d: &mut Draft,
    song: String,
    revision: i64,
    change: Change,
    operation: &str,
) -> Result<()> {
    let chart = d.charts.get(&song).ok_or("MissingChart")?;
    if chart.revision != revision {
        return Err("VersionConflict");
    }
    let list = &mut d.annotations;
    let index = |id: &str| {
        list.iter()
            .position(|a| a.id == id && a.song == song)
            .ok_or("MissingAnnotation")
    };
    match change {
        Change::Remove { id } => {
            list.remove(index(&id)?);
        }
        Change::Save {
            id,
            target,
            kind,
            text,
            scope,
            order,
        } => {
            if scope != "studio"
                || !matches!(kind.as_str(), "note" | "cue")
                || text.trim() != text
                || text.is_empty()
                || !sections::clean(&text, 360)
                || !(1..=999).contains(&order)
            {
                return Err("BadSchema");
            }
            let existing = id.as_deref().map(index).transpose()?;
            let updated = Annotation {
                id: id.unwrap_or_else(|| operation.to_owned()),
                song,
                target,
                kind,
                text,
                scope,
                order,
            };
            if !updated.attached(chart) {
                return Err("MissingAnchor");
            }
            if let Some(i) = existing {
                if list[i] == updated {
                    return Err("BadSchema");
                }
                list[i] = updated;
            } else {
                list.push(updated);
            }
        }
    }
    finish(list)
}

fn finish(list: &mut [Annotation]) -> Result<()> {
    if list.len() > 128 {
        return Err("QueueFull");
    }
    list.sort_by(|a, b| (a.order, &a.id).cmp(&(b.order, &b.id)));
    Ok(())
}

// The section copier emits old -> new IDs. Shared visits never call this.
pub(super) fn copy(
    list: &mut Vec<Annotation>,
    song: &str,
    ids: BTreeMap<String, String>,
    operation: &str,
) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let copies = list
        .iter()
        .filter(|a| a.song == song)
        .filter_map(|a| {
            if !matches!(a.target.kind.as_str(), "section" | "part" | "line" | "word") {
                return None;
            }
            let id = ids.get(&a.target.id)?;
            let mut new = a.clone();
            new.target.id = id.clone();
            Some(new)
        })
        .enumerate()
        .map(|(i, mut a)| {
            a.id = format!("{operation}.a{i}");
            a
        })
        .collect::<Vec<_>>();
    list.extend(copies);
    finish(list)
}
