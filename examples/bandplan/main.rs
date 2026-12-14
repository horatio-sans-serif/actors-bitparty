//! A durable two-song session driven by the ordinary Bitparty registry tick.
mod editor;
mod plan;
#[cfg(test)]
mod tests;

use bitparty::persistence::SnapshotStore;
use bitparty::prelude::*;
use plan::{Action, Event, Plan};
use std::{
    any::TypeId,
    collections::HashMap,
    fs,
    io::{Error, Result},
    path::{Path, PathBuf},
    sync::Arc,
};
use uuid::Uuid;

#[derive(Debug)]
enum Work {
    Command,
    Delivery(Event),
}

struct Endpoint {
    id: ActorId,
    stable: Uuid,
    db: Arc<SnapshotStore<Plan>>,
}

impl Actor for Endpoint {
    fn id(&self) -> ActorId {
        self.id
    }
    fn set_id(&mut self, id: ActorId) {
        self.id = id;
    }
    fn handles(&self) -> &[TypeId] {
        &[]
    } // Directed messages only.
    fn handle(&mut self, message: Message, _: &mut ActorContext) -> HandleResult {
        let Some(work) = message.downcast_ref::<Work>() else {
            return HandleResult::NotHandled;
        };
        let result = self.db.update(|s| match work {
            Work::Command if self.stable == s.id => s.consume(),
            Work::Delivery(event) if self.stable == event.target => s.receive(event),
            _ => Err(Error::other("wrong durable actor")),
        });
        match result {
            Ok(()) => HandleResult::Handled,
            Err(e) => HandleResult::error(e.to_string()),
        }
    }
}

struct Session {
    db: Arc<SnapshotStore<Plan>>,
    registry: ActorRegistry,
    routes: HashMap<Uuid, ActorId>,
}

impl Session {
    fn open(dir: &Path) -> Result<Self> {
        let db = Arc::new(SnapshotStore::open(&dir.join("plan.json"), Plan::new)?);
        let state = db.read()?;
        let mut registry = ActorRegistry::new();
        let mut routes = HashMap::new();
        for stable in [state.id, state.songs[0].id, state.songs[1].id] {
            let id = registry.spawn(Box::new(Endpoint {
                id: ActorId::default(),
                stable,
                db: db.clone(),
            }));
            routes.insert(stable, id);
        }
        Ok(Self {
            db,
            registry,
            routes,
        })
    }

    fn submit(&self, id: Uuid, action: Action) -> Result<()> {
        self.db.update(|s| s.submit(id, action))
    }

    fn tick(&mut self, stable: Uuid, work: Work) -> Result<()> {
        let target = *self
            .routes
            .get(&stable)
            .ok_or_else(|| Error::other("unknown durable actor"))?;
        let before = self.registry.metrics().snapshot();
        if self
            .registry
            .send(Message::new(target, work, target))
            .is_err()
        {
            return Err(Error::other("mailbox unavailable"));
        }
        self.registry.tick();
        if self.registry.metrics().snapshot().handle_errors != before.handle_errors {
            return Err(Error::other("actor transaction failed"));
        }
        Ok(())
    }

    fn command_tick(&mut self) -> Result<()> {
        self.tick(self.db.read()?.id, Work::Command)
    }

    // Acknowledgement is a separate commit. Losing it causes safe redelivery.
    fn deliver_head(&mut self) -> Result<Option<Uuid>> {
        let Some(event) = self.db.read()?.pending.front().cloned() else {
            return Ok(None);
        };
        let id = event.id;
        self.tick(event.target, Work::Delivery(event))?;
        Ok(Some(id))
    }

    fn acknowledge(&self, id: Uuid) -> Result<()> {
        self.db.update(|s| {
            if s.pending.front().map(|e| e.id) != Some(id)
                || !s.trace.iter().any(|a| a.event.id == id && a.applied)
            {
                return Err(Error::other("delivery is not ready to acknowledge"));
            }
            s.pending.pop_front();
            Ok(())
        })
    }
}

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Result<Self> {
        let dir = std::env::temp_dir().join(format!("bitparty-bandplan-{}", Uuid::new_v4()));
        fs::create_dir(&dir)?;
        Ok(Self(dir))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Report {
    attempts: usize,
    effects: usize,
}

fn demonstrate(dir: &Path) -> Result<Report> {
    let mut app = Session::open(dir)?;
    let before = app.db.read()?;
    let command = Uuid::new_v4();
    app.submit(
        command,
        Action::Edit {
            bpm: 92,
            leader: true,
        },
    )?;
    app.command_tick()?;
    drop(app); // Commit reached disk, no delivery attempted.
    let mut app = Session::open(dir)?;
    let edited = app.db.read()?;
    assert_eq!(before.songs[1].bpm, 96);
    assert_eq!(edited.songs[1].bpm, 92);
    assert_eq!(edited.songs[0], before.songs[0]);
    assert_eq!(edited.songs[1].id, before.songs[1].id);
    assert_eq!(edited.songs[1].pinned_chart, before.songs[1].pinned_chart);
    assert_eq!(edited.playing, before.playing);
    let delivery = app
        .deliver_head()?
        .ok_or_else(|| Error::other("missing outbox event"))?;
    drop(app); // Receiver committed, sender did not record the acknowledgement.
    let mut app = Session::open(dir)?;
    assert_eq!(app.deliver_head()?, Some(delivery));
    app.acknowledge(delivery)?;
    drop(app);
    let state = Session::open(dir)?.db.read()?;
    assert!(state.pending.is_empty());
    assert_eq!(state.received_tempo.get(&state.songs[1].id), Some(&92));
    let attempts: Vec<_> = state
        .trace
        .iter()
        .filter(|a| a.event.command == command && a.event.id == delivery)
        .collect();
    let effects = attempts.iter().filter(|a| a.applied).count();
    assert_eq!((attempts.len(), effects), (2, 1));
    println!("Next song 96 -> 92 BPM; command {command}, delivery {delivery}");
    Ok(Report {
        attempts: attempts.len(),
        effects,
    })
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let [mode, dir] = args.as_slice() {
        if mode == "editor-worker" {
            return editor::worker(Path::new(dir));
        }
    }
    if !args.is_empty() {
        return Err(Error::other("unexpected arguments"));
    }
    let dir = Scratch::new()?;
    let report = demonstrate(&dir.0)?;
    println!(
        "{} delivery attempts, {} committed receiver effect",
        report.attempts, report.effects
    );
    Ok(())
}
