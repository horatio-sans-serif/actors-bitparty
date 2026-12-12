# bitparty

A Rust actor framework for real-time programs. Each component is an actor; actors
talk only by messages, delivered through lock-free mailboxes by a tick loop.

```rust
use bitparty::prelude::*;

let mut registry = ActorRegistry::new();
let a = registry.spawn(Box::new(MyActor::default()));
let _ = registry.send(Message::new(a, Hello, a));
registry.tick(); // delivers one hop
```

Inside a handler, reply with `ctx.send(msg.source, Reply)`.

## Examples

| Example | Shows |
|---|---|
| `cargo run --example ping_pong` | two actors trading messages |
| `cargo run --example broadcast` | one message reaching every actor that handles its type |
| `cargo run --example supervisor` | a parent restarting a failed child |

## Features

- `serde`: wire types for talking to other runtimes as newline-delimited JSON
  (`BridgeMessage`, `ReadyMessage`, `WorldObjectId`). The TypeScript runtime
  [bitparty-ts](../bitparty-ts) speaks the same format and tests against this crate.

## Building on this machine

See `AGENTS.md`: `cargo` on PATH is a dead symlink, so the toolchain must be put on
PATH first.
