//! Sparse chart edits. Omission preserves a value. Only optional fields accept null.
use super::{BTreeMap, Draft, Value, json};

fn text(v: &Value, limit: usize, multiline: bool) -> Result<String, &'static str> {
    let s = v.as_str().ok_or("BadSchema")?;
    if s.is_empty() || s.len() > limit || s.trim() != s ||
        s.chars().any(|c| (c.is_control() && !(multiline && c == '\n')) ||
            matches!(c, '\u{200b}'..='\u{200f}'|'\u{2028}'..='\u{202e}'|'\u{2060}'..='\u{2069}'|'\u{feff}')) {
        return Err("BadSchema");
    }
    Ok(s.into())
}
fn number(v: &Value, min: u16, max: u16) -> Result<u16, &'static str> {
    v.as_u64()
        .and_then(|n| u16::try_from(n).ok())
        .filter(|n| (min..=max).contains(n))
        .ok_or("BadSchema")
}
fn key(v: &Value) -> Result<String, &'static str> {
    let s = text(v, 16, false)?;
    let mut chars = s.chars();
    if !matches!(chars.next(), Some('A'..='G')) {
        return Err("BadSchema");
    }
    let tail = chars.as_str();
    let mode = tail.strip_prefix(['#', 'b', '♯', '♭']).unwrap_or(tail);
    if !matches!(mode, "" | "m" | " major" | " minor") {
        return Err("BadSchema");
    }
    Ok(s)
}

pub(super) fn edit(
    d: &mut Draft,
    song: String,
    revision: i64,
    patch: BTreeMap<String, Value>,
) -> Result<(), &'static str> {
    let chart = d.charts.get_mut(&song).ok_or("MissingChart")?;
    if chart.revision != revision {
        return Err("VersionConflict");
    }
    let old_note = d.studio_notes.get(&song);
    let mut note = old_note.cloned();
    let mut next = chart.clone();
    for (field, value) in patch {
        let optional = |limit| {
            (!value.is_null())
                .then(|| text(&value, limit, false))
                .transpose()
        };
        match field.as_str() {
            "title" => next.title = text(&value, 120, false)?,
            "key" => next.key = key(&value)?,
            "bpm" => next.bpm = number(&value, 20, 400)?,
            "originalArtist" => next.artist = optional(120)?,
            "year" => {
                next.year = (!value.is_null())
                    .then(|| number(&value, 1000, 9999))
                    .transpose()?
            }
            "copyright" => next.copyright = optional(240)?,
            "provenance" => next.provenance = optional(240)?,
            "notes" => {
                note = (!value.is_null())
                    .then(|| text(&value, 1000, true))
                    .transpose()?
            }
            _ => return Err("BadSchema"),
        }
    }
    if note.as_ref() == old_note && json!(next) == json!(chart) {
        return Err("BadSchema");
    }
    next.revision = revision.checked_add(1).ok_or("InvalidSnapshot")?;
    *chart = next;
    match note {
        Some(value) => {
            d.studio_notes.insert(song, value);
        }
        None => {
            d.studio_notes.remove(&song);
        }
    }
    Ok(())
}
