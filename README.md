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

## BANDPLAN local editor

From this worktree on kids-imac, launch a two-song practice fixture with:

```sh
export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH"
cargo build --locked --offline --features serde --example bandplan
python3 examples/bandplan/editor.py --store target/bandplan-practice
```

Open the printed loopback address (default `http://127.0.0.1:8731`). Stop with Ctrl-C. Run the same command and store path to resume. Choose a fresh directory for a separate fixture. If Cargo uses a custom target directory, pass its `debug/examples/bandplan` executable with `--binary`.

Save a Next tempo between 20 and 400 BPM. Preview next captures the current revision. Saving another edit makes that preview stale. Advance checks the captured revision in the actor transaction. The trace lists command receipts, pending deliveries, and correlated delivery attempts. The local fixture trusts the editor as the leader. The Python standard library serves the page and forwards commands to one Rust worker that owns the store.

The macOS browser test uses a temporary store and a nonpersistent WebKit view. Its adapter withholds one acknowledgement, then it restarts the public editor against the same directory.

```sh
swiftc -parse-as-library examples/bandplan/test_editor.swift -o target/webkit-check
python3 -B examples/bandplan/test_editor.py target/debug/examples/bandplan target/webkit-check
```

## GOATWAND Studio

Run `./studio/start.sh` in this checkout. It looks up `goatwand-studio` with Portboard, builds the locked local Rust consumer and serves a synthetic sandbox on loopback. On this Mac the address is [127.0.0.1:31908](http://127.0.0.1:31908/). Stop with Ctrl-C. The first build on a different machine needs a Cargo fetch and a separate port allocation. Keep the dedicated `target/studio-local` directory together through restarts. Never use the two-song store as a studio directory.

1. Open **Structure** and choose Sea Glass. Duplicate the occurrence, apply the change, then move the copy up. Review and apply each edit separately.
2. In **Trace** choose SetReverb and set a breakpoint. Return to the copied occurrence. Enter 50 for guitar reverb and review the mix. Apply queues the change. Step once at the breakpoint and inspect the receipt before resuming. **Tests** compares the observed result to the prediction.
3. Publish the show in Structure. **Rehearsal** verifies the signed show. Choose a song preview, then Advance. Disconnecting the browser leaves the verified show available for inspection. Reconnect to submit a cue. A stale preview requires a new selection.
4. Switch to the thermostat in the header. In **Handler**, add Input, Double and Return. Connect the numeric ports, test 5 and expect 10. Publish the handler before running it.
5. Drag the scene to orbit, Shift-drag to pan, wheel to zoom. Drag a node to move its local display. List provides a keyboard alternative. Use j/k or h/l to select, Enter to enter a song and Escape to return. Space in the handler opens its palette.

The browser is a local controller. Both systems use the same Bitparty host and SQLite journal. The show uses a local development signature. A public loopback session is not a provisioned stage identity. Use synthetic fixtures only. No audio plays. No service or external network binding is installed. See [the audit and current limits](docs/R0.md).

### Undo the last Brunch edit

1. In **Structure**, choose **Undo last edit**. Review the affected song, position and values. Choose **Cancel** to leave the draft intact or **Apply** to save the reversal as a new command.
2. Check **Trace** for the original record and the new **UndoDraft** entry. The published show, active cue and cue sequence stay unchanged. Restoring chart content assigns a new chart revision.
3. Studio keeps one saved draft change per set. A new edit replaces it. Publishing, cueing or applying undo clears it. If another browser saves first, refresh and review the new change. Existing installations start recording this information on the next draft edit.

### Compare a saved change

1. In **Trace**, pick a committed change for Brunch or the thermostat. Use **Compare before and after**. Paused, unfinished and rejected commands have no comparison link.
2. Bookmark the new tab on this Mac. The selected node shows the selected operation. Pick Before or After to see a single revision. Select the operation again to compare both. On a song change, match the occurrence ID as well as the title. Expand a recorded field to see the saved values.
3. Use **Open current trace** to return to the editable workspace. The historical tab only reads the original local journal. It needs Studio running. A missing record, mismatched state or unavailable worker leaves the view empty. Keep the original store intact.

### Recover a save after a lost connection

1. Reopen the same workspace and actor in the original browser. Choose **Reconcile**. Studio looks for the original command and verifies its identity, scope and contents. If Studio already applied it, a failed refresh only requires reloading the view.
2. If the store has no receipt and the revision still matches, Studio opens the original preview. **Retry original** uses the same operation ID. **Cancel** leaves the retry available. **Drop retry** checks again before clearing the local copy and cannot undo a saved change.
3. If another edit changed the revision, review a fresh change. An unavailable route or mismatched receipt keeps the pending command for another check. Keep the same browser storage and local Studio directory until the result is clear.

### Recheck the studio

```sh
export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH"
python3.12 -B assess/host.py
"$HOME/projects/Local-Codex/.venv/bin/python" -B studio/test_ui.py
assess run --no-judge
```

The browser test starts its own temporary worker. Inspect the new screenshots under `assess/evidence/ui-*/`. The assessor checks source fingerprints and artifact hashes. Older reports remain available.
