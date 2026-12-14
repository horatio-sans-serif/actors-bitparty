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

## Local snapshot persistence

With the `serde` feature, `bitparty::persistence::SnapshotStore<T>` opens a JSON snapshot in an existing dedicated directory. Keep the store handle open while using it. A directory lock excludes other cooperating writers, and concurrent updates on one handle are serialized. Each successful update syncs a staged file, replaces the snapshot, then syncs the directory. A process killed before replacement leaves the previous snapshot authoritative on reopen.

Applications choose stable IDs and put state, consumed-command receipts and outgoing events in the same value to commit them together. Applications also implement retries, acknowledgement and receiver deduplication. Keep external effects outside update closures. A failure syncing the directory after replacement has an uncertain commit outcome; check the persisted command receipt before retrying. The tests cover local process termination on macOS. Power-loss durability and network filesystems remain unverified.

Run the two-song consumer with `cargo run --locked --offline --features serde --example bandplan`. A separate counter consumer exercises the public API in `tests/persistence.rs`.
