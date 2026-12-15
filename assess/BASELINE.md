# Can the existing proof support the first integrated workflow?

All criteria below are numeric, exact and equally weighted. The runner records process exits and raw logs in this folder. The reference is the checked-out proof at f35cb7f, the earlier editor report and Local-Codex START-HERE.md sections 1 and 5. Only the local development fixture is under test.

| Measure | Target | Source |
| --- | --- | --- |
| Rust library, integration and bandplan example tests, all features | 41 passes, no failures | Historical proof, Cargo.toml and examples/bandplan/tests.rs |
| Rust tests with no default features | 29 passes, no failures | Historical proof and Cargo.toml |
| Executable examples | All four exit zero | README.md |
| WebKit editor | Reject stale preview, keep 104 until new preview, advance to 92, one receiver effect in two attempts, unchanged chart | examples/bandplan/test_editor.py and test_editor.swift |
| Isolation | The proof and main start on their named commits, only proof receives edits | START-HERE.md |

The real sound path, physical cutover and user judgment of the UI remain unmeasured. A test count does not qualify an audio route.
