//! Labels live in Chart.chords. The optional index supplies identity and a
//! zero-based extended-grapheme offset. Its absence preserves legacy pins.
use super::{Chart, sections};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Anchor {
    id: String,
    offset: u16,
}

#[derive(Deserialize)]
#[serde(tag = "op", deny_unknown_fields)]
pub(super) enum Change {
    Place {
        word: String,
        chord: String,
        offset: u16,
        orphan: Option<String>,
    },
    Remove {
        word: String,
    },
}

type Outcome<T> = Result<T, &'static str>;

pub(super) fn check(chart: &Chart) -> Outcome<()> {
    if !chart.chord_anchors.is_empty()
        && (chart
            .words
            .iter()
            .any(|w| !sections::clean(&w.text, 80) || w.text.trim() != w.text || w.text.is_empty())
            || chart.chords.values().any(|chord| {
                !sections::clean(chord, 16) || chord.trim() != chord || chord.is_empty()
            }))
    {
        return Err("BadSchema");
    }
    // Missing targets survive as orphans in a draft. Publication checks them.
    for (id, mark) in &chart.chord_anchors {
        if !chart.chords.contains_key(id) {
            return Err("InvalidSnapshot");
        }
        if let Some(word) = chart.words.iter().find(|w| &w.id == id) {
            if word
                .text
                .graphemes(true)
                .nth(mark.offset as usize)
                .is_none()
            {
                return Err("ChordOffset");
            }
        }
    }
    Ok(())
}

pub(super) fn duplicate(chart: &mut Chart, remap: &BTreeMap<String, String>) -> Outcome<()> {
    for (old, new) in remap {
        if let Some(anchor) = chart.chord_anchors.get(old) {
            let copy = Anchor {
                id: format!("{new}.chord"),
                offset: anchor.offset,
            };
            chart.chord_anchors.insert(new.clone(), copy);
        }
    }
    check(chart)
}

pub(super) fn edit(
    chart: &mut Chart,
    revision: i64,
    change: Change,
    operation: &str,
) -> Outcome<()> {
    if chart.revision != revision {
        return Err("VersionConflict");
    }
    match change {
        Change::Remove { word } => {
            chart.chords.remove(&word).ok_or("MissingAnchor")?;
            chart.chord_anchors.remove(&word);
        }
        Change::Place {
            word,
            chord,
            offset,
            orphan,
        } => {
            if chord.is_empty() || chord.trim() != chord || !sections::clean(&chord, 16) {
                return Err("BadSchema");
            }
            if !chart.words.iter().any(|w| w.id == word) {
                return Err("MissingAnchor");
            }
            let previous = if let Some(old) = orphan {
                if chart.words.iter().any(|w| w.id == old)
                    || chart.chords.get(&old) != Some(&chord)
                    || chart.chords.contains_key(&word)
                {
                    return Err("AnchorConflict");
                }
                chart.chords.remove(&old);
                chart.chord_anchors.remove(&old)
            } else {
                if chart.chords.get(&word) == Some(&chord)
                    && chart.chord_anchors.get(&word).map_or(0, |a| a.offset) == offset
                {
                    return Err("UnchangedChord");
                }
                chart.chord_anchors.remove(&word)
            };
            let id = previous.map_or_else(|| operation.to_owned(), |a| a.id);
            chart
                .chord_anchors
                .insert(word.clone(), Anchor { id, offset });
            chart.chords.insert(word, chord);
        }
    }
    check(chart)?;
    chart.revision = chart.revision.checked_add(1).ok_or("InvalidSnapshot")?;
    Ok(())
}
