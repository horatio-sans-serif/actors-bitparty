//! Editor annotations belong to the draft. They are not part of a stage Chart.
//! Set revision serializes writes, chart revision checks the editor's target.
use super::{Draft, sections};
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
    // Song records keep their original wire shape. Set and occurrence
    // records are owned by the set actor and have no chart revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    song: Option<String>,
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
    pub(super) fn attached(&self, draft: &Draft) -> bool {
        let id = self.target.id.as_str();
        let Some(song) = &self.song else {
            return match self.target.kind.as_str() {
                "set" => id == "set",
                "slot" => draft.slots.iter().any(|s| s.id == id),
                _ => false,
            };
        };
        let Some(chart) = draft.charts.get(song) else {
            return false;
        };
        match self.target.kind.as_str() {
            "song" => id == song,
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
    save(d, Some(song), change, operation)
}

pub(super) fn save(
    d: &mut Draft,
    song: Option<String>,
    change: Change,
    operation: &str,
) -> Result<()> {
    let index = |id: &str| {
        d.annotations
            .iter()
            .position(|a| a.id == id && a.song == song)
            .ok_or("MissingAnnotation")
    };
    match change {
        Change::Remove { id } => {
            let i = index(&id)?;
            d.annotations.remove(i);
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
            if !updated.attached(d) {
                return Err("MissingAnchor");
            }
            if let Some(i) = existing {
                if d.annotations[i] == updated {
                    return Err("BadSchema");
                }
                d.annotations[i] = updated;
            } else {
                d.annotations.push(updated);
            }
        }
    }
    finish(&mut d.annotations)
}

// A cue identifies one performance. Only text notes follow a duplication.
// Derive the independent IDs from the operation so replay is deterministic.
pub(super) fn duplicate_slot(list: &mut Vec<Annotation>, slot: &str, new_id: &str) -> Result<()> {
    let copies = list
        .iter()
        .filter(|a| {
            a.song.is_none() && a.kind == "note" && a.target.kind == "slot" && a.target.id == slot
        })
        .enumerate()
        .map(|(i, a)| {
            let mut copy = a.clone();
            copy.id = format!("{new_id}.s{i}");
            copy.target.id = new_id.to_owned();
            copy
        })
        .collect::<Vec<_>>();
    list.extend(copies);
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
        .filter(|a| a.song.as_deref() == Some(song))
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
