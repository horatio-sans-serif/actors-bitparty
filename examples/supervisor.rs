//! A worker fails; its supervisor restarts it, which clears the worker's state.
//!
//! Run: cargo run --example supervisor

use std::any::TypeId;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bitparty::actor::{ActorError, SupervisionStrategy};
use bitparty::prelude::*;

#[derive(Debug)]
struct Work;
#[derive(Debug)]
struct Boom;

struct Worker {
    id: ActorId,
    handles: [TypeId; 2],
    done: u32,
    restarts: Arc<AtomicUsize>,
}

impl Actor for Worker {
    fn id(&self) -> ActorId {
        self.id
    }
    fn set_id(&mut self, id: ActorId) {
        self.id = id;
    }
    fn handles(&self) -> &[TypeId] {
        &self.handles
    }
    fn handle(&mut self, msg: Message, _ctx: &mut ActorContext) -> HandleResult {
        if msg.is::<Work>() {
            self.done += 1;
            println!("worker: done {} job(s)", self.done);
            HandleResult::Handled
        } else if msg.is::<Boom>() {
            println!("worker: failing");
            HandleResult::error("boom")
        } else {
            HandleResult::NotHandled
        }
    }
    fn reset(&mut self) {
        println!("worker: reset (had done {} job(s))", self.done);
        self.done = 0;
        self.restarts.fetch_add(1, Ordering::Relaxed);
    }
}

struct Supervisor {
    id: ActorId,
}

impl Actor for Supervisor {
    fn id(&self) -> ActorId {
        self.id
    }
    fn set_id(&mut self, id: ActorId) {
        self.id = id;
    }
    fn handles(&self) -> &[TypeId] {
        &[]
    }
    fn handle(&mut self, _msg: Message, _ctx: &mut ActorContext) -> HandleResult {
        HandleResult::NotHandled
    }
    fn on_child_error(
        &mut self,
        child: ActorId,
        error: &ActorError,
        _ctx: &mut ActorContext,
    ) -> SupervisionStrategy {
        println!("supervisor: child {child:?} failed ({error}); restarting");
        SupervisionStrategy::Restart
    }
}

fn main() {
    let restarts = Arc::new(AtomicUsize::new(0));
    let mut registry = ActorRegistry::new();
    let sup = registry.spawn(Box::new(Supervisor { id: ActorId::default() }));
    let worker = registry.spawn_with_parent(
        Box::new(Worker {
            id: ActorId::default(),
            handles: [TypeId::of::<Work>(), TypeId::of::<Boom>()],
            done: 0,
            restarts: restarts.clone(),
        }),
        sup,
    );

    let _ = registry.send(Message::new(worker, Work, sup));
    let _ = registry.send(Message::new(worker, Work, sup));
    registry.tick();
    let _ = registry.send(Message::new(worker, Boom, sup));
    registry.tick();

    assert_eq!(restarts.load(Ordering::Relaxed), 1);
    assert!(registry.get(worker).is_some(), "restart keeps the same actor id");
    println!("worker restarted once and is still registered");
}
