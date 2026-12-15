//! Brunch owns the drafts and the local rehearsal controller as one aggregate.
//! Draft words and slot overrides never alias the immutable published material.
use crate::actor::Command;
use crate::host::hash;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
#[path = "notes.rs"]
mod notes;
use notes::Notes;
#[path = "annotations.rs"]
mod annotations;
pub(crate) use annotations::edit_gig;
#[path = "chords.rs"]
mod chords;
#[path = "metadata.rs"]
mod metadata;
#[path = "sections.rs"]
mod sections;

#[derive(Clone, Serialize, Deserialize)]
struct Word {
    id: String,
    text: String,
}
#[derive(Clone, Serialize, Deserialize)]
struct Chart {
    #[serde(
        default,
        rename = "originalArtist",
        skip_serializing_if = "Option::is_none"
    )]
    artist: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    year: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    copyright: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provenance: Option<String>,
    title: String,
    bpm: u16,
    key: String,
    revision: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    arrangement: Option<sections::Arrangement>,
    words: Vec<Word>,
    chords: BTreeMap<String, String>,
    #[serde(
        default,
        rename = "chordAnchors",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    chord_anchors: BTreeMap<String, chords::Anchor>,
}
// Missing fields inherit independently. A zero gain or false mute is a stored value.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct LineMix {
    #[serde(skip_serializing_if = "Option::is_none")]
    gain_tenths_db: Option<i16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mute: Option<bool>,
}
type Scene = BTreeMap<String, LineMix>;

fn set_field(
    scene: &mut Scene,
    line: String,
    field: &str,
    value: Value,
) -> Result<(), &'static str> {
    if !matches!(line.as_str(), "brunch.guitar" | "brunch.vocal") {
        return Err("MissingLine");
    }
    let patch = scene.entry(line.clone()).or_default();
    match field {
        "gainTenthsDb" => {
            let gain: Option<i16> = serde_json::from_value(value).map_err(|_| "BadSchema")?;
            if gain.is_some_and(|g| !(-600..=0).contains(&g) || g % 5 != 0) {
                return Err("BadSchema");
            }
            patch.gain_tenths_db = gain;
        }
        "mute" => patch.mute = serde_json::from_value(value).map_err(|_| "BadSchema")?,
        _ => return Err("BadSchema"),
    }
    if patch.gain_tenths_db.is_none() && patch.mute.is_none() {
        scene.remove(&line);
    }
    Ok(())
}

#[derive(Clone, Serialize, Deserialize)]
struct Slot {
    #[serde(default, skip_serializing_if = "Notes::empty")]
    notes: Notes,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    mix: Scene,
    id: String,
    song: String,
    guitar: Option<u8>,
    tempo: Option<u16>,
}
#[derive(Clone, Serialize, Deserialize)]
struct Draft {
    // Missing in old journals. The loaded document remains in published.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    candidate: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lock: Option<StageLock>,
    #[serde(default, skip_serializing_if = "Notes::empty")]
    notes: Notes,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    mix: Scene,
    slots: Vec<Slot>,
    charts: BTreeMap<String, Chart>,
    // Only Chart can travel to stage. Keep author notes out of every row and pin.
    #[serde(
        default,
        rename = "studioNotes",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    studio_notes: BTreeMap<String, String>,
    #[serde(
        default,
        rename = "studioAnnotations",
        skip_serializing_if = "Vec::is_empty"
    )]
    annotations: Vec<annotations::Annotation>,
    published: Option<Value>,
    active: Option<Value>,
    show_seq: i64,
}
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum StageLock {
    Armed,
    Live,
}
fn chart(id: &str, name: &str, bpm: u16, words: &str) -> Chart {
    let words: Vec<Word> = words
        .split(' ')
        .enumerate()
        .map(|(i, s)| Word {
            id: format!("{id}.w{i}"),
            text: s.to_owned(),
        })
        .collect();
    Chart {
        arrangement: None,
        chord_anchors: BTreeMap::new(),
        artist: None,
        year: None,
        copyright: None,
        provenance: None,
        title: name.into(),
        bpm,
        key: "G".into(),
        revision: 1,
        chords: BTreeMap::from([(words[1].id.clone(), "G".into())]),
        words,
    }
}
fn slot(id: &str, song: &str) -> Slot {
    Slot {
        notes: Notes::default(),
        mix: Scene::new(),
        id: id.into(),
        song: song.into(),
        guitar: None,
        tempo: None,
    }
}
pub fn initial() -> Value {
    let draft = Draft {
        candidate: None,
        lock: None,
        notes: Notes::default(),
        mix: Scene::new(),
        slots: vec![slot("slot-cedar", "cedar"), slot("slot-glass", "glass")],
        studio_notes: BTreeMap::new(),
        annotations: Vec::new(),
        charts: BTreeMap::from([
            (
                "cedar".into(),
                chart("cedar", "Cedar Street", 104, "Open windows catch the rain"),
            ),
            (
                "glass".into(),
                chart("glass", "Sea Glass", 96, "Pale morning at the pier"),
            ),
        ]),
        published: None,
        active: None,
        show_seq: 0,
    };
    project(&draft)
}
fn projection(d: &Draft) -> Vec<Value> {
    d.slots
        .iter()
        .map(|s| {
            let chart = &d.charts[&s.song];
            let mut row = json!({"id":s.id,"song":s.song,"chart":chart,"pin":hash(&json!(chart)),
            "guitar":s.guitar.unwrap_or(15),"vocal":8,"bpm":s.tempo.unwrap_or(chart.bpm),
            "guitarSource":if s.guitar.is_none(){"Gig default"}else{"Occurrence"}});
            if !d.notes.empty() || !s.notes.empty() {
                row["notes"] = d.notes.resolved(&s.notes);
            }
            row
        })
        .collect()
}
fn project(d: &Draft) -> Value {
    let mut v = json!(d);
    v["rows"] = json!(projection(d));
    let mut orphans = Vec::new();
    for (song, chart) in &d.charts {
        for (id, label) in &chart.chords {
            if !chart.words.iter().any(|w| &w.id == id) {
                orphans.push(json!({"id":id,"chord":label,"song":song}));
            }
        }
    }
    v["orphans"] = json!(orphans);
    let missing: Vec<_> = d
        .annotations
        .iter()
        .filter(|a| !a.attached(d))
        .map(|a| &a.id)
        .collect();
    if !missing.is_empty() {
        v["annotationOrphans"] = json!(missing);
    }
    v
}

#[derive(Deserialize)]
#[serde(tag = "action", content = "payload", deny_unknown_fields)]
enum Edit {
    SaveNotes {
        layer: String,
        slot: Option<String>,
        role: String,
        notes: Value,
    },
    UndoDraft {
        operation: uuid::Uuid,
    },
    SaveScene {
        layer: String,
        slot: Option<String>,
        line: String,
        field: String,
        value: Value,
    },
    Add {
        song: String,
    },
    Duplicate {
        slot: String,
    },
    Move {
        slot: String,
        before: Option<String>,
    },
    Remove {
        slot: String,
    },
    SetReverb {
        slot: String,
        wet: u8,
    },
    ResetReverb {
        slot: String,
    },
    SetTempo {
        slot: String,
        bpm: u16,
    },
    EditSetAnnotation {
        change: annotations::Change,
    },
    EditAnnotation {
        song: String,
        revision: i64,
        change: annotations::Change,
    },
    EditSection {
        song: String,
        revision: i64,
        change: sections::Change,
    },
    EditMetadata {
        song: String,
        revision: i64,
        patch: BTreeMap<String, Value>,
    },
    InsertWord {
        song: String,
        before: String,
        text: String,
    },
    RemoveWord {
        song: String,
        word: String,
    },
    EditChord {
        song: String,
        revision: i64,
        change: chords::Change,
    },
    AttachChord {
        song: String,
        word: String,
        chord: String,
        orphan: Option<String>,
    },
    Publish {
        profile: Option<String>,
        #[serde(rename = "basedOn")]
        based_on: Option<String>,
    },
    Rebase {
        loaded: String,
        incoming: String,
        sequence: i64,
    },
    SetArmed {
        manifest: String,
        sequence: i64,
        armed: bool,
    },
    Cue {
        slot: String,
        manifest: String,
        preview: i64,
        sequence: i64,
    },
}
fn index(d: &Draft, id: &str) -> Result<usize, &'static str> {
    d.slots.iter().position(|s| s.id == id).ok_or("MissingSlot")
}
pub fn reversible(c: &Command) -> bool {
    c.scope_id == "brunch"
        && c.target_actor_id == "set"
        && matches!(
            c.action.as_str(),
            "SaveScene"
                | "SaveNotes"
                | "Add"
                | "Duplicate"
                | "Move"
                | "Remove"
                | "SetReverb"
                | "ResetReverb"
                | "SetTempo"
                | "EditSection"
                | "EditAnnotation"
                | "EditSetAnnotation"
                | "EditMetadata"
                | "InsertWord"
                | "RemoveWord"
                | "AttachChord"
                | "EditChord"
        )
}
// A user-provided action name alone cannot claim the reserved stage lane.
pub fn stage_cue(c: &Command) -> bool {
    c.scope_id == "brunch"
        && c.target_actor_id == "set"
        && c.action == "Cue"
        && matches!(
            serde_json::from_value::<Edit>(json!({"action":c.action,"payload":c.payload})),
            Ok(Edit::Cue { .. })
        )
}

pub fn reduce(
    state: &Value,
    c: &Command,
    previous: Option<&crate::actor::Previous>,
) -> Result<Value, &'static str> {
    let mut d: Draft = serde_json::from_value(state.clone()).map_err(|_| "InvalidSnapshot")?;
    let action: Edit = serde_json::from_value(json!({"action":c.action,"payload":c.payload}))
        .map_err(|_| "BadSchema")?;
    let new_id = c.operation_id.to_string();
    match action {
        Edit::UndoDraft { operation } => {
            let base = previous
                .filter(|p| p.operation == operation)
                .ok_or("NoHistory")?;
            let mut prior: Draft =
                serde_json::from_value(base.state.clone()).map_err(|_| "NoHistory")?;
            // Only authored fields can move back. Preserve the pinned show,
            // current activation and sequence, and never reuse a chart revision.
            for (id, chart) in &mut prior.charts {
                let live = d.charts.get(id).ok_or("NoHistory")?;
                if live.revision != chart.revision {
                    chart.revision = live.revision.checked_add(1).ok_or("InvalidSnapshot")?;
                }
            }
            d.slots = prior.slots;
            d.charts = prior.charts;
            d.studio_notes = prior.studio_notes;
            d.annotations = prior.annotations;
            d.mix = prior.mix;
            d.notes = prior.notes;
        }
        Edit::SaveNotes {
            layer,
            slot,
            role,
            notes,
        } => {
            let dest = match (layer.as_str(), slot) {
                ("show", None) => &mut d.notes,
                ("slot", Some(id)) => {
                    let i = index(&d, &id)?;
                    &mut d.slots[i].notes
                }
                _ => return Err("BadSchema"),
            };
            dest.save(&role, notes)?;
        }
        Edit::SaveScene {
            layer,
            slot,
            line,
            field,
            value,
        } => {
            if c.payload.get("value").is_none() {
                return Err("BadSchema");
            }
            let scene = match (layer.as_str(), slot) {
                ("show", None) => &mut d.mix,
                ("slot", Some(id)) => {
                    let i = index(&d, &id)?;
                    &mut d.slots[i].mix
                }
                _ => return Err("BadSchema"),
            };
            set_field(scene, line, &field, value)?;
        }
        Edit::Add { song } => {
            if !d.charts.contains_key(&song) {
                return Err("MissingChart");
            }
            d.slots.push(slot(&new_id, &song));
        }
        Edit::Duplicate { slot } => {
            let i = index(&d, &slot)?;
            let mut copy = d.slots[i].clone();
            annotations::duplicate_slot(&mut d.annotations, &slot, &new_id)?;
            copy.id = new_id;
            d.slots.insert(i + 1, copy);
        }
        Edit::Move { slot, before } => {
            let i = index(&d, &slot)?;
            let item = d.slots.remove(i);
            let position = match before {
                Some(id) => index(&d, &id)?,
                None => d.slots.len(),
            };
            d.slots.insert(position, item);
        }
        Edit::Remove { slot } => {
            let i = index(&d, &slot)?;
            d.slots.remove(i);
        }
        Edit::SetReverb { slot, wet } => {
            if wet > 100 {
                return Err("BadSchema");
            }
            let i = index(&d, &slot)?;
            d.slots[i].guitar = Some(wet);
        }
        Edit::ResetReverb { slot } => {
            let i = index(&d, &slot)?;
            d.slots[i].guitar = None;
        }
        Edit::SetTempo { slot, bpm } => {
            if !(20..=400).contains(&bpm) {
                return Err("BadSchema");
            }
            let i = index(&d, &slot)?;
            d.slots[i].tempo = Some(bpm);
        }
        Edit::EditSetAnnotation { change } => annotations::save(&mut d, None, change, &new_id)?,
        Edit::EditAnnotation {
            song,
            revision,
            change,
        } => annotations::edit(&mut d, song, revision, change, &new_id)?,
        Edit::EditSection {
            song,
            revision,
            change,
        } => {
            let ids = sections::edit(
                d.charts.get_mut(&song).ok_or("MissingChart")?,
                revision,
                change,
                &new_id,
            )?;
            chords::duplicate(d.charts.get_mut(&song).ok_or("MissingChart")?, &ids)?;
            annotations::copy(&mut d.annotations, &song, ids, &new_id)?;
        }
        Edit::EditMetadata {
            song,
            revision,
            patch,
        } => metadata::edit(&mut d, song, revision, patch)?,
        Edit::InsertWord { song, before, text } => {
            let chart = d.charts.get_mut(&song).ok_or("MissingChart")?;
            if chart.arrangement.is_some() {
                return Err("UseSections");
            }
            if text.trim().is_empty() || text.len() > 80 || chart.words.len() >= 256 {
                return Err("BadSchema");
            }
            let pos = chart
                .words
                .iter()
                .position(|w| w.id == before)
                .ok_or("MissingAnchor")?;
            chart.words.insert(pos, Word { id: new_id, text });
            chart.revision += 1;
        }
        Edit::RemoveWord { song, word } => {
            let chart = d.charts.get_mut(&song).ok_or("MissingChart")?;
            if chart.arrangement.is_some() {
                return Err("UseSections");
            }
            let pos = chart
                .words
                .iter()
                .position(|w| w.id == word)
                .ok_or("MissingAnchor")?;
            chart.words.remove(pos);
            chart.revision += 1;
        }
        Edit::EditChord {
            song,
            revision,
            change,
        } => chords::edit(
            d.charts.get_mut(&song).ok_or("MissingChart")?,
            revision,
            change,
            &new_id,
        )?,
        Edit::AttachChord {
            song,
            word,
            chord,
            orphan,
        } => {
            let chart = d.charts.get_mut(&song).ok_or("MissingChart")?;
            if !chart.words.iter().any(|w| w.id == word) {
                return Err("MissingAnchor");
            }
            if chart.chord_anchors.contains_key(&word)
                || orphan
                    .as_ref()
                    .is_some_and(|old| chart.chord_anchors.contains_key(old))
            {
                return Err("UseChordEditor");
            }
            if chord.is_empty()
                || chord.len() > 16
                || (chart.arrangement.is_some()
                    && (!sections::clean(&chord, 16) || chord.trim() != chord))
            {
                return Err("BadSchema");
            }
            if let Some(old) = orphan {
                if chart.words.iter().any(|w| w.id == old)
                    || chart.chords.get(&old) != Some(&chord)
                    || chart.chords.contains_key(&word)
                {
                    return Err("AnchorConflict");
                }
                chart.chords.remove(&old);
            }
            chart.chords.insert(word, chord);
            chart.revision += 1;
        }
        Edit::Publish { profile, based_on } => {
            if d.slots.is_empty() {
                return Err("EmptySet");
            }
            if state.get("annotationOrphans").is_some()
                || state["orphans"].as_array().is_none_or(|v| !v.is_empty())
            {
                return Err("MissingAnchor");
            }
            let mut body = json!({"schema":"bandplan.show/1","scope":c.scope_id,"set":"Brunch","revision":c.expected_revision+1,
                "epoch":c.authority_epoch,"rows":projection(&d)});
            // Commands without a profile replay the original chart-only publication byte for byte.
            if let Some(profile) = profile {
                if profile != "brunch.synthetic/1" {
                    return Err("UnknownProfile");
                }
                body["inputs"] = json!({
                    "profile":profile, "mixer":"desk", "rate":48000, "format":"pcm24", "frames":96,
                    "lines":[
                        {"id":"brunch.guitar","role":"Guitar","source":"A","channel":1,"strip":1},
                        {"id":"brunch.vocal","role":"Vocal","source":"B","channel":1,"strip":2}
                    ]
                });
            }
            let patches: BTreeMap<_, _> = d
                .slots
                .iter()
                .filter(|s| !s.mix.is_empty())
                .map(|s| (&s.id, &s.mix))
                .collect();
            if !d.mix.is_empty() || !patches.is_empty() {
                if body.get("inputs").is_none() {
                    return Err("UnknownProfile");
                }
                // Older players must refuse a show containing mixer instructions.
                body["schema"] = json!("bandplan.show/2");
                body["mix"] = json!({"defaults":d.mix, "slots":patches});
            }
            if !d.notes.empty() || d.slots.iter().any(|s| !s.notes.empty()) {
                if body.get("inputs").is_none() {
                    return Err("UnknownProfile");
                }
                // A player without note support must never silently omit instructions.
                body["schema"] = json!("bandplan.show/3");
            }
            if d.slots
                .iter()
                .any(|s| d.charts[&s.song].arrangement.is_some())
            {
                if body.get("inputs").is_none() {
                    return Err("UnknownProfile");
                }
                body["schema"] = json!("bandplan.show/4");
                if body.to_string().len() >= 1_048_576 {
                    return Err("QueueFull");
                }
            }
            if d.slots
                .iter()
                .any(|s| !d.charts[&s.song].chord_anchors.is_empty())
            {
                if body.get("inputs").is_none() {
                    return Err("UnknownProfile");
                }
                for chart in d.charts.values() {
                    chords::check(chart)?;
                }
                body["schema"] = json!("bandplan.show/5");
                if body.to_string().len() >= 1_048_576 {
                    return Err("QueueFull");
                }
            }
            let publication = json!({"manifest":hash(&body),"body":body});
            if let Some(loaded) = based_on {
                if publication["body"].get("inputs").is_none() {
                    return Err("UnknownProfile");
                }
                if d.published.as_ref().is_none_or(|p| {
                    p["manifest"] != loaded || p["body"]["epoch"] != c.authority_epoch
                }) {
                    return Err("VersionConflict");
                }
                d.candidate = Some(publication);
            } else {
                // Original v1 journals used Publish for both first load and later
                // replacements. The external admission check permits first load only.
                if d.candidate.is_some() || d.lock.is_some() {
                    return Err("VersionConflict");
                }
                d.published = Some(publication);
            }
        }
        Edit::SetArmed {
            manifest,
            sequence,
            armed,
        } => {
            let loaded = d.published.as_ref().ok_or("BundleMismatch")?;
            if loaded["manifest"] != manifest
                || sequence != d.show_seq
                || loaded["body"]["epoch"] != c.authority_epoch
                || armed == d.lock.is_some()
            {
                return Err("VersionConflict");
            }
            if armed {
                if loaded["body"].get("inputs").is_none() {
                    return Err("UnknownProfile");
                }
                d.lock = Some(StageLock::Armed);
            } else {
                d.lock = None;
                d.active = None;
            }
        }
        Edit::Rebase {
            loaded,
            incoming,
            sequence,
        } => {
            if d.lock.is_some() {
                return Err("ShowLocked");
            }
            let old = d.published.as_ref().ok_or("BundleMismatch")?;
            let next = d.candidate.as_ref().ok_or("VersionConflict")?;
            if d.show_seq != sequence
                || old["manifest"] != loaded
                || next["manifest"] != incoming
                || hash(&old["body"]) != loaded
                || hash(&next["body"]) != incoming
                || old["body"]["epoch"] != c.authority_epoch
                || next["body"]["epoch"] != c.authority_epoch
                || next["body"]["revision"].as_i64() <= old["body"]["revision"].as_i64()
                || next["body"]["inputs"].get("profile") != Some(&json!("brunch.synthetic/1"))
            {
                return Err("VersionConflict");
            }
            d.published = d.candidate.take();
            // Replacing content never activates the new song. Sequence stays monotonic.
            d.active = None;
        }
        Edit::Cue {
            slot,
            manifest,
            preview,
            sequence,
        } => {
            let published = d.published.as_ref().ok_or("BundleMismatch")?;
            if published["manifest"] != manifest
                || published["body"]["revision"] != preview
                || sequence != d.show_seq
            {
                return Err("VersionConflict");
            }
            let row = published["body"]["rows"]
                .as_array()
                .ok_or("InvalidSnapshot")?
                .iter()
                .find(|r| r["id"] == slot)
                .ok_or("MissingSlot")?;
            d.show_seq += 1;
            if d.lock.is_some() {
                d.lock = Some(StageLock::Live);
            }
            d.active = Some(
                json!({"slot":row,"revision":preview,"manifest":manifest,"sequence":d.show_seq}),
            );
            if let Some(mix) = published["body"].get("mix") {
                d.active.as_mut().unwrap()["mix"] = mix.clone();
            }
        }
    }
    if d.slots.len() > 128 {
        return Err("QueueFull");
    }
    Ok(project(&d))
}
