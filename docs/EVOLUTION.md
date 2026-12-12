# bitparty — evolution

## 2026-12-12 — housekeeping from the OxCart brief

**Subject:** the five TODOs in `~/projects/pm/oxcart/data/briefs/actors__bitparty.md`.

**Claims**
- Read-only rule lifted by Brian ("It is not" read-only).
- Done: `.gitignore` (`/target/`), committed `Cargo.lock`, `AGENTS.md`, `README.md`,
  `examples/{ping_pong,broadcast,supervisor}.rs`. Each example asserts its own result.
- TODO 2 (wire-format test against bitparty-ts) already existed in
  `bitparty-ts/interop/`; it builds a harness against this crate by path. Ran it: 11/11 pass.
- `cargo test --all-features`: 34 passed, 0 failed.

**Questions (open)**
- TODO 3: move `Placement`/`ObjectType` out of `bridge.rs`? Users: `3d/realmer`
  (Rust) and `bitparty-ts/src/bridge/placement.ts` + golden tests.
- TODO 5: ship WebSocket / Unix-socket transports here behind feature flags?

**Risks**
- `bridge.rs` is a three-repo contract; an edit here without the other two breaks interop.

**Annotations**
- Pre-existing warning: unused import `MessagePayload` in `src/lib.rs` tests.
