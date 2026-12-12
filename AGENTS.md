# bitparty — agent notes

## What this is

A small Rust actor crate. Every component is an `Actor` that talks to others only by
messages through lock-free mailboxes (crossbeam). An `ActorRegistry` owns the actors and
runs a tick loop. The optional `serde` feature adds the wire types in `src/bridge.rs`
(`BridgeMessage`, `ReadyMessage`, `WorldObjectId`, plus the world types `Placement` and
`ObjectType`) that the TypeScript sibling `~/projects/actors/bitparty-ts` speaks too.

Not read-only. Brian lifted that rule on 2026-12-12; normal edits and local commits are fine.

## Commands

`cargo` and `rustc` in `~/.cargo/bin` are dead symlinks. Put the toolchain first:

```sh
export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH"
cargo test --all-features           # 34 unit tests, incl. the serde bridge
cargo run --example ping_pong       # also: broadcast, supervisor (each asserts its result)
```

Cross-runtime wire check (lives in bitparty-ts, builds a harness against this crate by path):

```sh
cd ~/projects/actors/bitparty-ts && npm run interop   # 11 tests
```

Run it after any change to `src/bridge.rs`.

## Traps that already cost time

- **`rustup run stable cargo` alone fails** with ``could not execute process `rustc -vV` ``:
  rustup does not put the toolchain bin on the child's PATH. Use the `export` above.
- **Each `tick()` delivers one hop.** A reply sent during a tick lands in the next tick, so a
  3-round ping-pong needs 6 ticks. Tests that tick once and assert a reply will fail.
- **`ActorRegistry::broadcast` is global by message type.** The scoped, nearest-ancestor
  routing lives in `MessageExchange`, which is a separate struct the registry does not use.
- **Changing a field in `bridge.rs` breaks two other repos**: `bitparty-ts`
  (`src/bridge/*.ts`, golden tests) and `~/projects/3d/realmer`, which depends on this
  crate. Change all three together.

## Working agreements

- `Cargo.lock` is committed so test and interop runs use the same dependency versions.
- `target/` is ignored.
