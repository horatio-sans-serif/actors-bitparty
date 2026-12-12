//! Two actors trade Ping/Pong three times, then stop.
//!
//! Run: cargo run --example ping_pong

use std::any::TypeId;

use bitparty::prelude::*;

#[derive(Debug)]
struct Ping(u32);
#[derive(Debug)]
struct Pong(u32);

/// Replies to every Ping with a Pong carrying the same number.
struct Ponger {
    id: ActorId,
    handles: [TypeId; 1],
}

impl Actor for Ponger {
    fn id(&self) -> ActorId {
        self.id
    }
    fn set_id(&mut self, id: ActorId) {
        self.id = id;
    }
    fn handles(&self) -> &[TypeId] {
        &self.handles
    }
    fn handle(&mut self, msg: Message, ctx: &mut ActorContext) -> HandleResult {
        let Some(Ping(n)) = msg.downcast_ref::<Ping>() else {
            return HandleResult::NotHandled;
        };
        println!("ponger: got Ping({n})");
        ctx.send(msg.source, Pong(*n));
        HandleResult::Handled
    }
}

/// Sends the next Ping until it has seen `rounds` Pongs.
struct Pinger {
    id: ActorId,
    handles: [TypeId; 1],
    rounds: u32,
}

impl Actor for Pinger {
    fn id(&self) -> ActorId {
        self.id
    }
    fn set_id(&mut self, id: ActorId) {
        self.id = id;
    }
    fn handles(&self) -> &[TypeId] {
        &self.handles
    }
    fn handle(&mut self, msg: Message, ctx: &mut ActorContext) -> HandleResult {
        let Some(Pong(n)) = msg.downcast_ref::<Pong>() else {
            return HandleResult::NotHandled;
        };
        println!("pinger: got Pong({n})");
        if n + 1 < self.rounds {
            ctx.send(msg.source, Ping(n + 1));
        }
        HandleResult::Handled
    }
}

fn main() {
    let mut registry = ActorRegistry::new();
    let ponger = registry.spawn(Box::new(Ponger {
        id: ActorId::default(),
        handles: [TypeId::of::<Ping>()],
    }));
    let pinger = registry.spawn(Box::new(Pinger {
        id: ActorId::default(),
        handles: [TypeId::of::<Pong>()],
        rounds: 3,
    }));

    // Kick off: a Ping to the ponger that appears to come from the pinger.
    let _ = registry.send(Message::new(ponger, Ping(0), pinger));

    // Each tick delivers one hop. 3 round trips = 6 hops.
    for _ in 0..10 {
        registry.tick();
    }

    let m = registry.metrics().snapshot();
    println!("delivered {} messages", m.messages_delivered);
    assert_eq!(m.messages_delivered, 6);
}
