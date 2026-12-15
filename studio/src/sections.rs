//! A visit identifies one position in the song. Several visits can refer to
//! one section. Each word belongs to one line, with punctuation stored in gaps.
use super::{Chart, Word};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

type Outcome<T> = Result<T, &'static str>;

#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Arrangement {
    order: Vec<Visit>,
    sections: Vec<Section>,
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Visit {
    id: String,
    section: String,
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Section {
    id: String,
    kind: String,
    name: String,
    parts: Vec<Part>,
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Part {
    id: String,
    tag: String,
    lines: Vec<Line>,
    cues: Vec<Cue>,
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Line {
    id: String,
    words: Vec<String>,
    gaps: Vec<String>,
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Cue {
    id: String,
    bar: u16,
    beat: u8,
    text: String,
    chord: String,
}

#[derive(Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub(super) enum Content {
    Lyrics {
        text: String,
    },
    Instrumental {
        bar: u16,
        beat: u8,
        text: String,
        chord: String,
    },
}

#[derive(Deserialize)]
#[serde(tag = "op", deny_unknown_fields)]
pub(super) enum Change {
    Start {
        kind: String,
        name: String,
    },
    AddSection {
        kind: String,
        name: String,
        content: Content,
    },
    Repeat {
        visit: String,
        mode: String,
    },
    Detach {
        visit: String,
    },
    Move {
        visit: String,
        before: Option<String>,
    },
    Remove {
        visit: String,
    },
    Rename {
        visit: String,
        kind: String,
        name: String,
    },
    AddPart {
        visit: String,
        content: Content,
    },
    MovePart {
        visit: String,
        part: String,
        before: Option<String>,
    },
    RemovePart {
        visit: String,
        part: String,
    },
    AddLine {
        visit: String,
        part: String,
        text: String,
    },
    MoveLine {
        visit: String,
        part: String,
        line: String,
        before: Option<String>,
    },
    RemoveLine {
        visit: String,
        part: String,
        line: String,
    },
    SetWord {
        visit: String,
        line: String,
        word: String,
        text: String,
        left: String,
        right: String,
    },
    InsertWord {
        visit: String,
        line: String,
        after: Option<String>,
        text: String,
    },
    RemoveWord {
        visit: String,
        line: String,
        word: String,
    },
    SaveCue {
        visit: String,
        part: String,
        cue: Option<String>,
        bar: u16,
        beat: u8,
        text: String,
        chord: String,
    },
    RemoveCue {
        visit: String,
        part: String,
        cue: String,
    },
}

pub(super) fn clean(s: &str, limit: usize) -> bool {
    s.len()<=limit && !s.chars().any(|c| c.is_control()||matches!(c,'\u{200b}'..='\u{200f}'|'\u{2028}'..='\u{202e}'|'\u{2060}'..='\u{2069}'|'\u{feff}'))
}
fn token(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '\u{0300}'..='\u{036f}')
}
fn good_word(text: &str) -> bool {
    clean(text, 80) && text.chars().any(char::is_alphanumeric) && text.chars().all(token)
}
fn good_gap(text: &str) -> bool {
    clean(text, 80) && !text.chars().any(token)
}
fn named(kind: &str, name: &str) -> bool {
    matches!(
        kind,
        "intro" | "verse" | "chorus" | "bridge" | "solo" | "outro" | "custom"
    ) && clean(name, 48)
        && name.trim() == name
        && (kind != "custom" || !name.is_empty())
}
fn valid_cue(c: &Cue) -> bool {
    (1..=999).contains(&c.bar)
        && (1..=32).contains(&c.beat)
        && clean(&c.text, 96)
        && clean(&c.chord, 16)
        && c.text.trim() == c.text
        && c.chord.trim() == c.chord
        && !(c.text.is_empty() && c.chord.is_empty())
}

// Deterministic replay. Never derive identity from an array position or title.
struct Ids<'a>(&'a str, u32);
impl Ids<'_> {
    fn next(&mut self) -> String {
        self.1 += 1;
        format!("{}.{}", self.0, self.1)
    }
    fn line(&mut self, chart: &mut Chart, text: String) -> Outcome<Line> {
        if !clean(&text, 2048) {
            return Err("BadSchema");
        }
        let mut words = Vec::new();
        let mut gaps = vec![String::new()];
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if token(c) {
                let mut text = c.to_string();
                while let Some(next) = chars.next_if(|c| token(*c)) {
                    text.push(next);
                }
                if !good_word(&text) {
                    return Err("BadSchema");
                }
                let id = self.next();
                words.push(id.clone());
                chart.words.push(Word { id, text });
                gaps.push(String::new());
            } else {
                gaps.last_mut().unwrap().push(c);
            }
        }
        Ok(Line {
            id: self.next(),
            words,
            gaps,
        })
    }
    fn part(&mut self, chart: &mut Chart, content: Content) -> Outcome<Part> {
        let id = self.next();
        Ok(match content {
            Content::Lyrics { text } => Part {
                id,
                tag: "lyrics".into(),
                lines: vec![self.line(chart, text)?],
                cues: vec![],
            },
            Content::Instrumental {
                bar,
                beat,
                text,
                chord,
            } => Part {
                id,
                tag: "instrumental".into(),
                lines: vec![],
                cues: vec![Cue {
                    id: self.next(),
                    bar,
                    beat,
                    text,
                    chord,
                }],
            },
        })
    }
    fn copy(
        &mut self,
        chart: &mut Chart,
        mut section: Section,
        remap: &mut BTreeMap<String, String>,
    ) -> Outcome<Section> {
        let new_id = self.next();
        remap.insert(std::mem::replace(&mut section.id, new_id.clone()), new_id);
        for part in &mut section.parts {
            let new_id = self.next();
            remap.insert(std::mem::replace(&mut part.id, new_id.clone()), new_id);
            for cue in &mut part.cues {
                cue.id = self.next();
            }
            for line in &mut part.lines {
                let new_id = self.next();
                remap.insert(std::mem::replace(&mut line.id, new_id.clone()), new_id);
                for word in &mut line.words {
                    let text = chart
                        .words
                        .iter()
                        .find(|w| w.id == *word)
                        .ok_or("MissingAnchor")?
                        .text
                        .clone();
                    let id = self.next();
                    if let Some(label) = chart.chords.get(word) {
                        chart.chords.insert(id.clone(), label.clone());
                    }
                    chart.words.push(Word {
                        id: id.clone(),
                        text,
                    });
                    remap.insert(std::mem::replace(word, id.clone()), id);
                }
            }
        }
        Ok(section)
    }
}

fn index<T>(items: &[T], target: &str, id: fn(&T) -> &str) -> Outcome<usize> {
    items
        .iter()
        .position(|v| id(v) == target)
        .ok_or("MissingAnchor")
}
fn move_item<T>(
    items: &mut Vec<T>,
    target: &str,
    before: Option<String>,
    id: fn(&T) -> &str,
) -> Outcome<()> {
    let i = index(items, target, id)?;
    let value = items.remove(i);
    let j = match before {
        Some(k) => index(items, &k, id)?,
        None => items.len(),
    };
    items.insert(j, value);
    Ok(())
}
fn remove<T>(items: &mut Vec<T>, target: &str, id: fn(&T) -> &str) -> Outcome<()> {
    let i = index(items, target, id)?;
    if items.len() < 2 {
        return Err("LastItem");
    }
    items.remove(i);
    Ok(())
}
impl Arrangement {
    pub(super) fn contains(&self, kind: &str, id: &str) -> bool {
        self.sections.iter().any(|s| match kind {
            "section" => s.id == id,
            "part" => s.parts.iter().any(|p| p.id == id),
            "line" => s.parts.iter().flat_map(|p| &p.lines).any(|l| l.id == id),
            _ => false,
        })
    }
    fn section(&mut self, visit: &str) -> Outcome<&mut Section> {
        let target = &self.order[index(&self.order, visit, |v| &v.id)?].section;
        self.sections
            .iter_mut()
            .find(|s| s.id == *target)
            .ok_or("MissingAnchor")
    }
    fn part(&mut self, visit: &str, part: &str, tag: &str) -> Outcome<&mut Part> {
        self.section(visit)?
            .parts
            .iter_mut()
            .find(|p| p.id == part && p.tag == tag)
            .ok_or("MissingAnchor")
    }
    fn line(&mut self, visit: &str, line: &str) -> Outcome<&mut Line> {
        self.section(visit)?
            .parts
            .iter_mut()
            .flat_map(|p| p.lines.iter_mut())
            .find(|l| l.id == line)
            .ok_or("MissingAnchor")
    }
    fn add(&mut self, ids: &mut Ids, kind: String, name: String, part: Part) {
        let id = ids.next();
        self.order.push(Visit {
            id: ids.next(),
            section: id.clone(),
        });
        self.sections.push(Section {
            id,
            kind,
            name,
            parts: vec![part],
        });
    }

    // Prune unreachable definitions only. Leave detached chords in the map
    // so the ordinary orphan inspector and publication guard both see them.
    fn finish(&mut self, chart: &mut Chart) -> Outcome<()> {
        if self.order.is_empty() || self.order.len() > 32 {
            return Err("BadSchema");
        }
        self.sections
            .retain(|s| self.order.iter().any(|v| v.section == s.id));
        let mut used = BTreeSet::new();
        for section in &self.sections {
            if !named(&section.kind, &section.name)
                || section.parts.is_empty()
                || section.parts.len() > 16
            {
                return Err("BadSchema");
            }
            for p in &section.parts {
                match p.tag.as_str() {
                    "lyrics" if p.cues.is_empty() && (1..=32).contains(&p.lines.len()) => {
                        for line in &p.lines {
                            if line.words.is_empty()
                                || line.gaps.len() != line.words.len() + 1
                                || !line.gaps.iter().all(|g| good_gap(g))
                                || !line.words.iter().all(|id| used.insert(id))
                            {
                                return Err("BadSchema");
                            }
                        }
                    }
                    "instrumental" if p.lines.is_empty() && (1..=32).contains(&p.cues.len()) => {
                        if !p.cues.iter().all(valid_cue)
                            || p.cues
                                .windows(2)
                                .any(|a| (a[0].bar, a[0].beat) >= (a[1].bar, a[1].beat))
                        {
                            return Err("BadSchema");
                        }
                    }
                    _ => return Err("BadSchema"),
                }
            }
        }
        chart.words.retain(|w| used.contains(&w.id));
        if chart
            .words
            .iter()
            .any(|w| !clean(&w.text, 80) || w.text.trim().is_empty())
            || chart.chords.values().any(|c| !clean(c, 16) || c.is_empty())
            || chart.words.len() != used.len()
            || used.len() > 256
            || serde_json::to_vec(self).map_err(|_| "BadSchema")?.len() > 65536
        {
            return Err("BadSchema");
        }
        Ok(())
    }
}

pub(super) fn edit(
    chart: &mut Chart,
    revision: i64,
    change: Change,
    operation: &str,
) -> Outcome<BTreeMap<String, String>> {
    let mut remap = BTreeMap::new();
    use Change::*;
    if chart.revision != revision {
        return Err("VersionConflict");
    }
    let mut ids = Ids(operation, 0);
    let old = serde_json::to_value(&*chart).map_err(|_| "BadSchema")?;
    let existing = chart.arrangement.take();
    let mut a = match existing {
        Some(a) if !matches!(change, Start { .. }) => a,
        None if matches!(change, Start { .. })
            || chart.words.is_empty() && matches!(change, AddSection { .. }) =>
        {
            Arrangement::default()
        }
        _ => return Err("BadSchema"),
    };
    match change {
        Start { kind, name } => {
            let words = chart.words.iter().map(|w| w.id.clone()).collect::<Vec<_>>();
            let mut gaps = vec![" ".to_owned(); words.len() + 1];
            gaps[0].clear();
            gaps[words.len()].clear();
            let line = Line {
                id: ids.next(),
                words,
                gaps,
            };
            let part = Part {
                id: ids.next(),
                tag: "lyrics".into(),
                lines: vec![line],
                cues: vec![],
            };
            a.add(&mut ids, kind, name, part);
        }
        AddSection {
            kind,
            name,
            content,
        } => {
            let part = ids.part(chart, content)?;
            a.add(&mut ids, kind, name, part);
        }
        Repeat { visit, mode } => {
            let i = index(&a.order, &visit, |v| &v.id)?;
            let section = match mode.as_str() {
                "shared" => a.order[i].section.clone(),
                "copy" => {
                    let copy = ids.copy(chart, a.section(&visit)?.clone(), &mut remap)?;
                    let id = copy.id.clone();
                    a.sections.push(copy);
                    id
                }
                _ => return Err("BadSchema"),
            };
            a.order.insert(
                i + 1,
                Visit {
                    id: ids.next(),
                    section,
                },
            );
        }
        Detach { visit } => {
            let i = index(&a.order, &visit, |v| &v.id)?;
            if a.order
                .iter()
                .filter(|v| v.section == a.order[i].section)
                .count()
                < 2
            {
                return Err("BadSchema");
            }
            let copy = ids.copy(chart, a.section(&visit)?.clone(), &mut remap)?;
            a.order[i].section = copy.id.clone();
            a.sections.push(copy);
        }
        Move { visit, before } => move_item(&mut a.order, &visit, before, |v| &v.id)?,
        Remove { visit } => remove(&mut a.order, &visit, |v| &v.id)?,
        Rename { visit, kind, name } => {
            let s = a.section(&visit)?;
            s.kind = kind;
            s.name = name;
        }
        AddPart { visit, content } => a.section(&visit)?.parts.push(ids.part(chart, content)?),
        MovePart {
            visit,
            part,
            before,
        } => move_item(&mut a.section(&visit)?.parts, &part, before, |p| &p.id)?,
        RemovePart { visit, part } => remove(&mut a.section(&visit)?.parts, &part, |p| &p.id)?,
        AddLine { visit, part, text } => a
            .part(&visit, &part, "lyrics")?
            .lines
            .push(ids.line(chart, text)?),
        MoveLine {
            visit,
            part,
            line,
            before,
        } => move_item(
            &mut a.part(&visit, &part, "lyrics")?.lines,
            &line,
            before,
            |l| &l.id,
        )?,
        RemoveLine { visit, part, line } => {
            remove(&mut a.part(&visit, &part, "lyrics")?.lines, &line, |l| {
                &l.id
            })?
        }
        SetWord {
            visit,
            line,
            word,
            text,
            left,
            right,
        } => {
            let l = a.line(&visit, &line)?;
            let i = index(&l.words, &word, |x| x)?;
            let w = chart
                .words
                .iter_mut()
                .find(|w| w.id == word)
                .ok_or("MissingAnchor")?;
            if w.text != text && !good_word(&text) {
                return Err("BadSchema");
            }
            w.text = text;
            l.gaps[i] = left;
            l.gaps[i + 1] = right;
        }
        InsertWord {
            visit,
            line,
            after,
            text,
        } => {
            if !good_word(&text) {
                return Err("BadSchema");
            }
            let l = a.line(&visit, &line)?;
            let i = match after {
                Some(id) => index(&l.words, &id, |x| x)? + 1,
                None => 0,
            };
            let id = ids.next();
            chart.words.push(Word {
                id: id.clone(),
                text,
            });
            if i == l.words.len() {
                l.gaps.insert(i, " ".into());
            } else {
                l.gaps.insert(i + 1, " ".into());
            }
            l.words.insert(i, id);
        }
        RemoveWord { visit, line, word } => {
            let l = a.line(&visit, &line)?;
            let i = index(&l.words, &word, |x| x)?;
            if l.words.len() == 1 {
                return Err("LastItem");
            }
            l.words.remove(i);
            let right = l.gaps.remove(i + 1);
            // Drop one automatic separator, never silently delete punctuation.
            if right != " " {
                if l.gaps[i] == " " {
                    l.gaps[i].clear();
                }
                l.gaps[i].push_str(&right);
            }
        }
        SaveCue {
            visit,
            part,
            cue,
            bar,
            beat,
            text,
            chord,
        } => {
            let cues = &mut a.part(&visit, &part, "instrumental")?.cues;
            let id = if let Some(old) = cue {
                let i = index(cues, &old, |c| &c.id)?;
                cues.remove(i);
                old
            } else {
                ids.next()
            };
            cues.push(Cue {
                id,
                bar,
                beat,
                text,
                chord,
            });
            cues.sort_by_key(|c| (c.bar, c.beat));
        }
        RemoveCue { visit, part, cue } => remove(
            &mut a.part(&visit, &part, "instrumental")?.cues,
            &cue,
            |c| &c.id,
        )?,
    }
    a.finish(chart)?;
    chart.arrangement = Some(a);
    if old == serde_json::to_value(&*chart).map_err(|_| "BadSchema")? {
        return Err("BadSchema");
    }
    chart.revision = revision.checked_add(1).ok_or("InvalidSnapshot")?;
    Ok(remap)
}
