# What would qualify a wired rehearsal?

The [Mac rehearsal](../native/README.md) and the unsigned iPad app are silent. They cannot drive the wired rig. The tools below screen recordings and event data offline. They cannot mark B2 through B5 as passed. Brian confirmed on December 14 that the rig is unavailable. The open requirements come from [section 10 of the specification](../../Local-Codex/SYSTEM-SPEC.md#10-definition-of-done-evidence-before-claims).

## 1. Record the test setup

Before capturing data, use an authorized test show, dedicated test pulses, a private encrypted location and an agreed retention period. Keep real recordings, identity keys, device identifiers and reusable links outside this checkout. Retain the commit, test date, app build, device models, OS, switch, cabling, hub, interface, route, sample rate, buffer sizes, plug-in versions, graph, scene changes and workload. Use local roles in traces. Keep the original raw evidence and its checksum with the rig report.

Use two player devices, a dedicated mixer, wired links and a separate recorder. A future live build needs device enrollment, actual audio routes, a supported AUv3 chain, authenticated transport, clock calibration, manual backup and a tested stereo capture path. Verify the active network route and WAN absence. Run every condition with the same routing. State any changes. Never connect this silent fixture to a live PA as a substitute for that build.

## 2. Measure song transitions

Run `python3.12 -B assess/rig.py cues /private/path/cues.json` on the sanitized event trace. All times are microseconds on one calibrated clock. Set `error_us` to the measured worst per-clock offset uncertainty. The checker adds twice that uncertainty to each budget comparison.

The file is one JSON object. Record `wired` and `wan_absent` as booleans, `epoch` as a positive integer, `manifest` as the lowercase SHA-256 of the pinned show, and `cues` as an array of at least 100 distinct transitions in commit order. Each cue has `sequence`, `slot`, `commit_us` and `applied`. Each of its three actual application events has `role` (guitar, vocal, mixer), `time_us`, `slot`, `sequence`, `epoch` and `manifest`. Log every event, including errors. Preserve separate rejection and route logs. The checker rejects missing, duplicate and conflicting rows.

Use the slowest application per cue. The nearest-rank p95 limit is 150 ms. Maximum skew per cue is 30 ms. Verify that a stale commit never activates, the line identities remain stable and the operator can switch to local mode and rejoin without playing missed scenes. Clock uncertainty, route evidence and omissions from the source must also be checked independently.

## 3. Measure a pulse path

Run `python3.12 -B assess/rig.py timing /private/path/calibration.wav /private/path/loopback.wav --count 100`. Both files must be stereo uncompressed PCM at 48 kHz with 16-bit or 24-bit samples. Channel one carries the reference burst and channel two carries the return on the same recorder. Measure alignment first by splitting the same pulse into both channels using a supported test input. Supply at least three alignment pulses. Recheck alignment after the session.

The analyzer is for isolated short pulses only. Space pulses 100 ms apart. Each should cross one eighth of full scale and return below it in under 10 ms. The detector groups crossings separated by less than 5 ms. It rejects an alignment spread over one sample and uses the lower median alignment offset. The accepted recorder offset range is ±10 ms. Match the first return in a 0–50 ms window after correction. Any ambiguous burst or unexpected extra pulse invalidates that measurement. Track all missing returns. A lost pulse cannot be counted as a zero delay.

Report p50, p95, maximum, sample count, losses and clipping. The 15 ms p95 limit equals 720 frames. This measures threshold-crossing delay only. Timing through sustained effects, frequency response, phase, DC, drift, audible artifacts and human response need separate evidence. Repeat on the built-in chain, one supported plug-in and the six-player, twelve-line configuration. Record a two-hour real-device soak and independent listener observations for each release configuration.

## 4. Exercise recovery and archive

| Isolated change | What to verify |
| --- | --- |
| Interface or one player link disappears | Only affected lines hold or ramp down. Preserve labels and show the precise fault. Recheck the route before restoring it. |
| WAN, recorder, UI or database becomes unavailable | Existing local audio keeps its verified settings. Confirm that archival backlog and losses stay visible. |
| Switch or mixer becomes unavailable | The operator identifies the failure and rehearses manual hardware cutover without double feed. Log actual interruption and recovery. |
| Uploader stops for 20 real minutes | Authorized stereo capture continues. Restart the recorder, reconcile remote acknowledgements, compare checksums and reconstruct the entire timeline. Test exhaustion separately. |

Run `python3.12 -B assess/rig.py archive /private/path/index.json /private/path/objects` against an authorized readback of the sealed objects. The index has a show `manifest`, independent `expected_frames` and a `segments` array. Entries contain zero-based `sequence`, `start_frame`, `frames`, `confirmed`, `bytes` and `sha256` of the sealed object. Store objects under zero-padded names such as `00000008.sealed`. Use `gap` with a reason instead of a digest for a lost interval. The screen checks contiguous coverage, confirmed bytes and checksums for at least 1,200 seconds. It cannot verify real outage duration, authority, playback, encryption key recovery or S3 policy.

## 5. Interpret the result

A command exits 0 when its numerical limits hold, 1 for a measured miss and 2 for invalid or incomplete input. The [synthetic command results](../assess/evidence/rig-20261215T013751755628Z/cli.json) demonstrate all three. Run `python3.12 -B assess/test_rig.py` for the generated reference cases. Run `assess run --no-judge` to include them in the local scorecard.

Record a physical judgment only after a witnessed rehearsal. Use `assess questions` for performer ratings. A favorable opinion cannot override a dropout, an unsafe route, a failed measurement or a missing raw trace. Leave physical results unmeasured until the corresponding evidence has been reviewed.
