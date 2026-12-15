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

## 2026-12-12 — decisions on the two open TODOs

**Claims**
- TODO 3 (move `Placement`/`ObjectType`): **left as is.** Brian hasn't worked here in ~8 months
  and had no context for the question; leaving them breaks nothing in realmer or bitparty-ts.
- TODO 5 (Rust transports): **not yet** (Brian). The crate stays free of networking deps.

**Annotations**
- Lesson saved to memory: in dormant projects, decide safe defaults or re-orient before asking.

## 2026-12-14 · R0 local proof audit

### Subject

Can the isolated proof support the first shared GOATWAND editor?

### Claims

The Local-Codex supervisor qualified with three fresh 24/24 runs and a witnessed scheduled check. The [baseline](../assess/BASELINE.md) reproduced 35 library and integration tests plus six separate example tests, 29 without default features, all four examples and the original WebKit workflow. [The audit](R0.md) maps the runtime contract and prior projects. No historical store was changed.

### Questions

Can we preserve actor routing while making all three message hops inspectable across abrupt exit? Can one renderer handle both a thermostat and a pinned show?

### Risks

The old pair of songs has no distinct occurrence IDs. A global broadcast could reach unintended actors. A snapshot of the growing trace on every hop would repeatedly write all past commands. Device authorization, physical failover, live audio and user preference remain unmeasured.

### Annotations

I ran the [baseline script](../assess/baseline.sh) before editing the proof. The raw output includes the pre-existing Rust warnings. The disk test used the same Mac, a disposable directory and nonpersistent WebKit. Only the isolated branch receives commits.

#### Local journal assessment

The [adapter decision](R0.md#adr-1--local-single-writer-development-adapter) follows six successful release tests. Direct Bitparty ticks carry the outbox, exchange, edge and target work. I killed a child process at six boundaries and restored the recovered database into an independent directory each time. All copies converged to one revision and one intent. The load and lane fixtures cover synthetic control only. The lane regression corrected the test's stale revision. The development toolchain could not find LLVM during optional stripping. The recorded runner uses unstripped release builds. The host score is 5/5. No browser or device result is implied.
