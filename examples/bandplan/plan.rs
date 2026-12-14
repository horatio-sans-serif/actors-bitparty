use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, VecDeque},
    io::{Error, Result},
};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Action {
    Edit { bpm: u16, leader: bool },
    Advance { preview: u64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Song {
    pub id: Uuid,
    pub bpm: u16,
    pub pinned_chart: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub id: Uuid,
    pub command: Uuid,
    pub target: Uuid,
    pub bpm: u16,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Attempt {
    pub event: Event,
    pub applied: bool,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub id: Uuid,
    pub songs: [Song; 2],
    pub playing: usize,
    pub revision: u64,
    pub commands: VecDeque<(Uuid, Action)>,
    pub receipts: BTreeMap<Uuid, (Action, bool)>,
    pub pending: VecDeque<Event>,
    pub trace: Vec<Attempt>,
    pub received_tempo: BTreeMap<Uuid, u16>,
}

impl Plan {
    pub fn new() -> Self {
        Self {
            id: Uuid::new_v4(),
            songs: [(104, "current-chart-v1"), (96, "next-chart-v1")].map(|(bpm, chart)| Song {
                id: Uuid::new_v4(),
                bpm,
                pinned_chart: chart.into(),
            }),
            playing: 0,
            revision: 0,
            commands: Default::default(),
            receipts: Default::default(),
            pending: Default::default(),
            trace: Vec::new(),
            received_tempo: Default::default(),
        }
    }

    pub fn submit(&mut self, id: Uuid, action: Action) -> Result<()> {
        let existing = self.receipts.get(&id).map(|(a, _)| a).or_else(|| {
            self.commands
                .iter()
                .find(|(key, _)| *key == id)
                .map(|(_, a)| a)
        });
        match existing {
            Some(prior) if *prior != action => {
                Err(Error::other("command ID reused with different payload"))
            }
            Some(_) => Ok(()),
            None => {
                self.commands.push_back((id, action));
                Ok(())
            }
        }
    }

    pub fn consume(&mut self) -> Result<()> {
        let Some((id, action)) = self.commands.pop_front() else {
            return Ok(());
        };
        let accepted = match action {
            Action::Edit { bpm, leader: true } if self.playing == 0 && bpm > 0 => {
                self.songs[1].bpm = bpm;
                self.pending.push_back(Event {
                    id: Uuid::new_v4(),
                    command: id,
                    target: self.songs[1].id,
                    bpm,
                });
                true
            }
            Action::Advance { preview } if self.playing == 0 && preview == self.revision => {
                self.playing = 1;
                true
            }
            _ => false,
        };
        if accepted {
            self.revision = self
                .revision
                .checked_add(1)
                .ok_or_else(|| Error::other("revision exhausted"))?;
        }
        self.receipts.insert(id, (action, accepted));
        Ok(())
    }

    pub fn receive(&mut self, event: &Event) -> Result<()> {
        if self.pending.front() != Some(event) {
            return Err(Error::other("unexpected delivery"));
        }
        let applied = !self
            .trace
            .iter()
            .any(|attempt| attempt.event.id == event.id && attempt.applied);
        if applied {
            self.received_tempo.insert(event.target, event.bpm);
        }
        self.trace.push(Attempt {
            event: event.clone(),
            applied,
        });
        Ok(())
    }
}
