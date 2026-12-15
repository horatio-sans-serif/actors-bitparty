//! Bitparty actors decide each hop. Only the host persists the resulting decision.
use bitparty::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{any::TypeId, collections::HashMap, sync::mpsc};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub operation_id: Uuid,
    pub scope_id: String,
    pub target_actor_id: String,
    pub exchange_id: String,
    pub graph_revision: i64,
    pub expected_revision: i64,
    pub authority_epoch: i64,
    pub schema_version: u16,
    pub action: String,
    pub payload: Value,
}
// Only the journal can supply the pre-edit state. The wire command carries
// the operation ID being reversed and never a replacement snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Previous {
    pub operation: Uuid,
    pub state: Value,
}
pub type Reduce = fn(&Value, &Command, Option<&Previous>) -> Result<Value, &'static str>;

// A trusted dispatch hook can only narrow an already-authorized route. It has
// no mutable command, scheduler, database or outbound message capability.
pub type DispatchCheck = fn(&Command) -> Result<bool, ()>;
pub fn valid_shape(c: &Command) -> Result<bool, ()> {
    Ok(c.schema_version == 1 && c.payload.is_object() && (1..=80).contains(&c.action.len()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Turn {
    pub previous: Option<Previous>,
    pub command: Command,
    pub phase: u8,
    pub state: Value,
    pub revision: i64,
    pub epoch: i64,
    pub graph: i64,
}

#[derive(Debug, PartialEq)]
pub enum Decision {
    Hop(u8),
    Commit(Value),
    Reject(&'static str),
}

#[derive(Clone)]
struct Endpoint {
    id: ActorId,
    scope: String,
    target: String,
    phase: u8,
    reduce: Reduce,
    check: DispatchCheck,
    output: mpsc::Sender<Decision>,
}

impl Endpoint {
    fn decide(&self, t: &Turn) -> Decision {
        let c = &t.command;
        if t.phase != self.phase
            || c.scope_id != self.scope
            || c.target_actor_id != self.target
            || c.exchange_id != format!("{}.exchange", self.scope)
        {
            return Decision::Reject("NoRoute");
        }
        if c.authority_epoch != t.epoch {
            return Decision::Reject("StaleEpoch");
        }
        if c.graph_revision != t.graph {
            return Decision::Reject("RouteChanged");
        }
        if self.phase < 3 {
            return Decision::Hop(self.phase + 1);
        }
        if c.expected_revision != t.revision {
            return Decision::Reject("VersionConflict");
        }
        match std::panic::catch_unwind(|| (self.check)(c)) {
            Ok(Ok(true)) => {}
            Ok(Ok(false)) => return Decision::Reject("PermissionDenied"),
            Ok(Err(())) | Err(_) => return Decision::Reject("PolicyFault"),
        }
        // Reducers are pure and receive immutable state. An unwinding handler
        // cannot abandon the accepted turn or poison the next registry tick.
        match std::panic::catch_unwind(|| (self.reduce)(&t.state, c, t.previous.as_ref())) {
            Ok(Ok(v)) => Decision::Commit(v),
            Ok(Err(code)) => Decision::Reject(code),
            Err(_) => Decision::Reject("HandlerFault"),
        }
    }
}
impl Actor for Endpoint {
    fn id(&self) -> ActorId {
        self.id
    }
    fn set_id(&mut self, id: ActorId) {
        self.id = id
    }
    fn handles(&self) -> &[TypeId] {
        &[]
    }
    fn handle(&mut self, message: Message, _: &mut ActorContext) -> HandleResult {
        let Some(turn) = message.downcast_ref::<Turn>() else {
            return HandleResult::NotHandled;
        };
        if self.output.send(self.decide(turn)).is_err() {
            return HandleResult::error("missing host");
        }
        HandleResult::Handled
    }
}

pub struct Routes {
    registry: ActorRegistry,
    endpoints: HashMap<(String, String), [ActorId; 4]>,
    output: mpsc::Receiver<Decision>,
    sender: mpsc::Sender<Decision>,
}
impl Routes {
    pub fn new() -> Self {
        let (sender, output) = mpsc::channel();
        Self {
            registry: ActorRegistry::new(),
            endpoints: HashMap::new(),
            sender,
            output,
        }
    }
    pub fn install(&mut self, scope: &str, target: &str, reduce: Reduce, check: DispatchCheck) {
        let chain = std::array::from_fn(|phase| {
            self.registry.spawn(Box::new(Endpoint {
                id: ActorId::default(),
                scope: scope.into(),
                target: target.into(),
                phase: phase as u8,
                reduce,
                check,
                output: self.sender.clone(),
            }))
        });
        self.endpoints.insert((scope.into(), target.into()), chain);
    }
    pub fn dispatch(&mut self, t: Turn) -> std::io::Result<Decision> {
        let key = (
            t.command.scope_id.clone(),
            t.command.target_actor_id.clone(),
        );
        let route = self
            .endpoints
            .get(&key)
            .ok_or_else(|| std::io::Error::other("NoRoute"))?;
        let p = t.phase as usize;
        let target = *route
            .get(p)
            .ok_or_else(|| std::io::Error::other("invalid phase"))?;
        if self
            .registry
            .send(Message::new(target, t, route[p.saturating_sub(1)]))
            .is_err()
        {
            return Err(std::io::Error::other(
                "mailbox unavailable; durable work retained",
            ));
        }
        self.registry.tick();
        self.output.try_recv().map_err(std::io::Error::other)
    }
}
