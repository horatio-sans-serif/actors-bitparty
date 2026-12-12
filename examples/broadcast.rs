//! One broadcast reaches every actor that handles its type, and no other.
//!
//! Run: cargo run --example broadcast

use std::any::TypeId;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bitparty::prelude::*;

#[derive(Debug)]
struct Announce(&'static str);

struct Listener {
    id: ActorId,
    name: &'static str,
    handles: Vec<TypeId>,
    heard: Arc<AtomicUsize>,
}

impl Actor for Listener {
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
        let Some(Announce(text)) = msg.downcast_ref::<Announce>() else {
            return HandleResult::NotHandled;
        };
        println!("{}: heard {text:?}", self.name);
        self.heard.fetch_add(1, Ordering::Relaxed);
        HandleResult::Handled
    }
}

fn main() {
    let heard = Arc::new(AtomicUsize::new(0));
    let mut registry = ActorRegistry::new();

    for (name, subscribes) in [("a", true), ("b", true), ("c", false)] {
        let handles = if subscribes {
            vec![TypeId::of::<Announce>()]
        } else {
            vec![]
        };
        registry.spawn(Box::new(Listener {
            id: ActorId::default(),
            name,
            handles,
            heard: heard.clone(),
        }));
    }

    let recipients =
        registry.broadcast(Message::broadcast(Announce("hello"), ActorId::default()));
    registry.tick();

    println!("recipients: {recipients}");
    assert_eq!(recipients, 2);
    assert_eq!(heard.load(Ordering::Relaxed), 2);
}
