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

#### Editor checks

The same scene and inspector ran both roots. The [second Chromium run](../assess/evidence/ui-20261215T010859124073Z/report.json) completed all five editor criteria. I inspected all twelve screenshots including the 390-pixel layout. A paused mix edit traversed three hops before the commit. Stepping produced guitar values of 15, 50 and 15. All vocals stayed at 8. The signed show reloaded with networking disabled. A one-word change to the locally cached body stopped rendering. After service restart the controller activated revision 7 and both distinct occurrences. The stale 96 BPM preview left 104 active until a valid 92 BPM cue. The word anchor survived insertion and became an orphan after deletion. A second thermostat client invalidated a tested proposal.

Only synthetic development grants are available. The numeric handler is intentionally restricted to pure local operations. Browser controls and the signed bundle are under test. No real audio or stage hardware is involved. Portboard reserved 31908 for this loopback editor. The original two-song proof remains independently runnable.

#### Local iPad rehearsal

Brian confirmed no wired rig is available. The [release-target build](../assess/evidence/native-20261215T011944066289Z/build.json) contains the measured fixture bytes. Xcode produced an unsigned arm64 app with iPad device family 2. No simulator runtime or connected device was available. The SwiftUI screens compiled. Visual behavior on iPad remains unmeasured.

The [Mac test](../assess/evidence/native-20261215T011944066289Z/measurements.ndjson) covered 100 Bitparty cues, 300 duplicate deliveries and 297 earlier cues across three local models. None changed to a wrong occurrence. The 12-line fixture lost one line intentionally and preserved the other eleven. The offline Apple reverb test measured 0.018855 tail energy for 50 percent and 0.005657 for 15 percent over the same window. That measures energy only. Duration, taste, wireless behavior and physical latency remain unmeasured.

The test reconstructed all 345,600,000 generated PCM bytes across a virtual 1,200-second upload hold. Separate tests caught a wrong existing object and recorded a capacity gap at frame 240000. No external service or recording was used. [The scorecard](../assess/assessments/2026-12-15-01-19-59-863-7e73257-dirty.md) has 21 local passes and four unmeasured hardware criteria. The [rerun guide](../native/README.md) names the limits. The next independent check is controller authority during local drift, reconnection and handoff.

#### Controller recovery on the Mac

The Bitparty adapter signs only the committed active slot, pinned revision, sequence, epoch and manifest for the Brunch fixture. A caller's extra slot, sequence and epoch were ignored. [The native run](../assess/evidence/native-20261215T012328979808Z/measurements.ndjson) verified all 300 deliveries and retried each one. A player went local after cue 1. Its operator saw cue 28 and then cue 81. The obsolete confirmation failed. The player kept its local 92 BPM choice until the operator approved 81, applied 96 BPM once, skipped 79 obsolete changes, then accepted cue 82. A separate owner key test rejected five bad grants and three messages after a controller change. Authority transfer is in memory and uses test-only keys. Real device enrollment, durable authority, lease expiry, clock synchronization and the physical rehearsal remain open.

[Host regression](../assess/evidence/host-20261215T012118665776Z/report.json) passed all six cases with local p95 of 9.490 ms. [Chromium regression](../assess/evidence/ui-20261215T012128173947Z/report.json) reproduced the five editor checks. I inspected its 12 screenshots. [The scorecard](../assess/assessments/2026-12-15-01-24-12-792-9a75426-dirty.md) records 24 software passes and no physical measurements.

#### Mac rehearsal

[Brunch](../target/Brunch.app) opens the same signed local resources that Xcode packaged in the unsigned iPad app. The Mac uses the shared SwiftUI view. The first draft left Start soundcheck hard to read against a dark background. The primary action now has a mint fill and dark lettering. The first Mac bundle's executable rendered correctly but strict verification rejected its resource seal. A local ad hoc signature now covers the Mac package and [verified successfully](../assess/evidence/native-20261215T012907128088Z/mac-signature.log). No Apple account, install or global configuration change was required.

I reviewed [five screens](../assess/evidence/native-20261215T012907128088Z/screens) and compared the two final versions byte for byte. Apple Vision read the button, song names, role-specific settings and local/remote status from those images. All five images matched across builds. [The assessment](../assess/assessments/2026-12-15-01-30-06-056-0b3d344-dirty.md) shows 27 local passes and four open wired gates. The native review renders known states offscreen. It does not establish live iPad interaction or a musician's judgment. The packaged show stays separate from subsequent [editor](http://127.0.0.1:31908/) edits. [Build and use](../native/README.md).

#### Practice an exported revision

I chose a signed file exchange as the first local handoff. This supersedes the earlier standalone limitation. [Chromium captured a separately obtained test publisher key](../assess/evidence/ui-20261215T013142477384Z/report.json) before editing anything. It downloaded the signed revision 7 after changing the copy. [The native verifier](../assess/evidence/native-20261215T013428737239Z/report.json) read that export with the paired test key. I inspected both [the review](../assess/evidence/native-20261215T013428737239Z/screens/06-export.png) and [the resulting practice screen](../assess/evidence/native-20261215T013428737239Z/screens/07-practice.png). Selecting the second slot shows 92 BPM and 50 percent guitar. The next picker shows the original at 96 BPM and 15 percent. The active controller sequence stays untouched. Earlier preview initialization selected the current slot again. The final test checks the correct upcoming tempo on the rendered screen.

The Mac package trusts the known local editor on Portboard 31908. I compared the public key from that server with the bundled file and verified the Mac application signature. No live set was edited to exercise import. The Chromium fixture used an isolated publisher and disposable workspace. The wrong publisher, different body, oversized file, stale selection, attempted replacement after arming and incoming controller activation during local practice all failed closed. The native file reader and rendered states were exercised without driving the macOS file chooser. The app verifies a development identity only. Launcher and [operator steps](../native/README.md) remain local.

[The latest scorecard](../assess/assessments/2026-12-15-01-34-57-812-c371f7a-dirty.md) counts 30 local checks. Physical B2–B5, human usability and audible quality remain unmeasured.

#### Future rehearsal instruments

The [rehearsal guide](REHEARSAL.md) documents input units, configuration and physical evidence requirements. The [offline analyzer](../assess/rig.py) never promotes a numerical result to a wired pass. The model test applied 100 synthetic transitions at the exact cue and skew limits. A one-microsecond skew excess failed. The 16-bit and 24-bit pulse cases recovered recorder offsets of +6 and −6 samples. The 15 ms boundary passed and one sample beyond failed. A missing pulse stayed missing. Echoes, unstable alignment, clipped peaks and incomplete records were also exercised. The range test used 240 generated digest objects with no real audio. All [eight command checks](../assess/evidence/rig-20261215T013751755628Z/cli.json) returned their expected status.

[The assessment](../assess/assessments/2026-12-15-01-38-27-908-970c4a3-dirty.md) records 34 measured software criteria, four open physical gates and two unmeasured human judgments. All current rehearsals use synthetic content. No rig, live route, physical failure recovery or field recording was tested.

#### End-to-end stereo verification

The [integrated fixture](../native/ProgramChecks.swift) links the previously separate components. Three signed scene changes drove two independent player models and a mixer. The built-in Apple effect generated impulses, the line codecs exchanged 15,000 encrypted in-memory packets, and the stereo mixer rendered 720,000 frames. Both channels matched their independently scaled references within one sample step. Guitar tail energies were 0.003578, 0.011927 and 0.003578. The isolated vocal had one identical SHA-256 digest across the three slots. The recorder reconciled a lost acknowledgement and rebuilt all 4,320,000 bytes in order. [Raw measurements](../assess/evidence/native-20261215T014203692696Z/measurements.ndjson).

The [Mac app](../target/Brunch.app) passed strict local signature verification and contained the public key from the running loopback editor. The seven native screen captures matched the last reviewed build byte for byte. [The scorecard](../assess/assessments/2026-12-15-01-42-36-507-acd43d4-dirty.md) records 37 local passes. The four wired checks and two human judgments are unmeasured. No release or device qualification follows. The physical rehearsal needs real equipment and a live-capable build. The current app remains silent.

### 2026-12-14 · Follow Studio from a Mac rehearsal

**Subject.** Can a single local Studio cue change the song for Guitar, Vocal and Mixer without taking over a window that chose a different song?

**Claims.** The [Chromium run](../assess/evidence/ui-20261215T014517256649Z/report.json) covered the editor again. I reviewed all 12 images. The [Rust run](../assess/evidence/host-20261215T014456990045Z/report.json) exercised 10,000 commands across 100 actors. The [three-process test](../assess/evidence/native-20261215T015213048109Z/follow/data.json) recorded all 300 expected deliveries, with the right revision, song, tempo and role settings. The 95th percentile to the last process was 3.448 ms. The initial browser click took 35.829 ms. The next 99 dispatches used the same command endpoint with one cue outstanding. This measures software on one Mac.

**Questions.** Can the performers read the status at playing distance and hear the intended change on actual equipment? Both require a physical rehearsal. Brian has no wired rig available yet.

**Risks.** The trial uses synthetic songs, loopback, a development signing key and a silent player. The first connection trusts the local operator's choice of publisher. The development server has no remote enrollment. The process timings exclude pixels and sound. I inspected the 13 [offscreen app renders](../assess/evidence/native-20261215T015213048109Z/screens) and the [browser advance](../assess/evidence/native-20261215T015213048109Z/follow/advance.png). Mac clicks across three open windows remain distinct from model and display tests. The iPad target compiled unsigned. No live route, cloud upload or hardware execution occurred.

**Annotations.** The read endpoint binds each signed snapshot to a fresh challenge. The wait ticket wakes readers and carries no authority. [Event records](../assess/evidence/native-20261215T015213048109Z/follow/trace.ndjson) show the duplicate, stop at 100, changed confirmation at 104, isolated local selection at 105, gap to 107 and republish. Missing cues leave the song in place. Rejoin requires a second read. Changed publishers or bad signatures cannot authorize a change. [The assessment](../assess/assessments/2026-12-15-01-53-58-067-b543624-dirty.md) counts 42 passing local criteria, four unmeasured wired checks and two unmeasured human ratings. I restarted the idle local Studio on its reserved port and checked that all four actor revisions stayed at zero. The Mac bundle matched its port and public key. [Window instructions](../native/README.md#follow-studio-in-separate-mac-windows).

### 2026-12-14 · Conditional pause and saved test results

**Subject.** Can the editor pause one mix change and show a verifiable assertion after the browser and worker restart?

**Claims.** [Eight host tests](../assess/evidence/host-20261215T015944167504Z/report.json) passed at 50032db. The 10,000-command run used 100 actors with p95 9.326 ms and zero lost outcomes. [Chromium](../assess/evidence/ui-20261215T015952526604Z/report.json) committed a 49 percent mix, [paused at the 50 percent edit](../assess/evidence/ui-20261215T015952526604Z/13-condition.png), and stepped just that edit. A separate browser read [the failed test](../assess/evidence/ui-20261215T015952526604Z/14-failure.png) even after a browser cache entry claimed success. Another profile read [the later pass](../assess/evidence/ui-20261215T015952526604Z/15-persisted.png). The actor state, trace, current revision and external effects stayed unchanged.

**Questions.** How should an operator compare a long series of runs? The current inspector shows the latest result for that target. It labels a different occurrence, changed inputs and an earlier revision separately. Older assertions stay in the local SQLite journal.

**Risks.** These checks cover a local development sandbox. The allowed values are reverb, tempo, thermostat target and sensor reading. No arbitrary predicates run. The active test fields are guitar reverb and thermostat target. The test journal stores only the synthetic examples here. No private feed, real recording, physical audio route or release was exercised.

**Annotations.** In **Trace**, select **SetReverb**, enter **50** for the equality test and choose **Set breakpoint**. Leaving the field empty matches any accepted value of that action. In **Structure**, choose the copy and review a mix change. Choose **Step** and then **Resume**. In **Tests**, select the copy, set the expected value and choose **Run assertion**. Expand **Test record** to see the route, revision and evidence. Retrying an identical request recovers the stored result. Using the UUID for a different result or a live command fails. The [native rerun](../assess/evidence/native-20261215T020001391635Z/report.json) received 300 correct responses across 100 transitions, p95 3.011 ms through the last Mac process. The 13 rendered screens matched the previous review byte for byte. I reviewed all 15 browser captures. [The scorecard](../assess/assessments/2026-12-15-02-01-07-987-ed49c82.md) records 46 software checks and six open measurements. The local editor kept both unpublished songs and its original public key.

### 2026-12-14 · Recovering the last five seconds after process termination

**Subject.** Can a new process reconstruct the exact encrypted synthetic stereo stream after the previous recorder stops at a file boundary?

**Claims.** [The first test failed](../assess/evidence/recorder-development/before.txt). Three encrypted files had been written. Only two were in the index, so the old recorder reopened with a missing final range. The new recorder authenticates the one valid next segment and records its frame range before upload. The local receiver publishes only complete objects and checks an existing receipt before reclaiming a local copy. The [four SIGKILL results](../assess/evidence/native-20261215T020713687869Z/process-recovery.ndjson) each reconstructed 4,320,000 bytes in sequence. Every digest matched the independently generated source. A second restart produced zero pending segments and the same objects. A wrong key and an altered unindexed segment failed.

**Questions.** Can the production recorder retrieve its protected key after a device restart and meet the budget with actual capture and an unavailable uplink? The test parent held a temporary key in memory. Only the disposable process was stopped.

**Risks.** Process termination leaves the Mac and its filesystem running. The four stops cover complete writes at boundaries. They cannot establish power-loss behavior, physical disk exhaustion, recovery of a partial incoming performance, cloud authorization or streaming stability. The sink is a local directory. No user audio, cloud requests or physical device tests took place.

**Annotations.** The [operator guide](../native/README.md#layer-5-what-survives-a-recorder-process-ending) explains the cuts. The first three local suites ran from 721fda8. The [host](../assess/evidence/host-20261215T020656298714Z/report.json) handled 10,000 commands with p95 10.143 ms. The [browser](../assess/evidence/ui-20261215T020704868002Z/report.json) passed seven workflow checks. I inspected all 15 images. The 13 Mac screens matched the previously reviewed images byte for byte. [Local follow](../assess/evidence/native-20261215T020713687869Z/follow/data.json) delivered all 300 messages with 2.936 ms p95 to the final process. The [assessment](../assess/assessments/2026-12-15-02-08-02-423-690bad4.md) records 49 software passes and six unmeasured criteria. The unsigned iPad build and the four crash boundaries remain software evidence only.

### 2026-12-14 · Silent mixer failure rehearsal

**Subject.** Can the operator tell input loss, a deliberate line mute, an earlier overload and controller loss apart?

**Claims.** The [Mac measurements](../assess/evidence/native-20261215T021346021887Z/measurements.ndjson) used two generated lines and the shared render loop. The guitar and vocal levels before loss returned exactly after recovery. Each loss affected only its own strip. Muting a line left its input meter active and faded output to zero across 96 samples. The other channel stayed at 0.25. The simulated master stayed muted across scene recall. Only the guitar held the generated overload. A new scene and an undone reset preserved that warning. An explicit reset cleared it.

**Questions.** Can a performer read the warnings at playing distance and hear the change on real equipment? The local render cannot establish either judgment.

**Risks.** The mixer in [Brunch](../target/Brunch.app) analyzes generated one-second samples. The indicators in this test do not report a real connection to a stage device. The tests drove the mixer model, generated the screens in the app offscreen and compared their text using Vision. They did not exercise live faders on iPad. A real audio route, AUv3 chain and hardware fallback remain open.

**Annotations.** [Try the mixer](../native/README.md#check-a-missing-line-in-the-silent-mixer). I inspected all 17 [Mac views](../assess/evidence/native-20261215T021346021887Z/screens) and 15 [browser captures](../assess/evidence/ui-20261215T021333952966Z). The first pending control only said Pending. The tested build says Mute pending or Unmute pending on the affected strip. Input meters show signal level separately from the fader. The [host](../assess/evidence/host-20261215T021326087631Z/report.json) finished 10,000 commands with p95 8.418 ms. All 300 [local cue deliveries](../assess/evidence/native-20261215T021346021887Z/follow/data.json) were correct with p95 3.469 ms to the final process. The [assessment](../assess/assessments/2026-12-15-02-14-40-977-5dd58f4.md) records 53 software passes. All four physical gates and both human judgments remain unmeasured.

### 2026-12-14 · Verify simulated inputs for the published revision

**Subject.** Can a performer tell which line blocks Arm or Join and whether a previous check still applies?

**Claims.** Studio signs a fixed duo plan in each new browser publication. The same IDs and routes remain when the operator changes a tempo and republishes. Brunch sends a distinct 96-frame mono block from each simulated source through the local sealed packet codec into the muted render path. [Results](../assess/evidence/native-20261215T022638235055Z/measurements.ndjson) showed strip peaks of 0.25 and 0.5 and a zero master peak. Either missing source, swapped lines, both duplicate choices and an edited assignment blocked arming. A changed manifest, signer, epoch or revision invalidated the check. Older chart-only exports remain usable for independent practice.

**Questions.** Will the same display help an operator recover at playing distance? That requires a performer. Each window verifies its own simulated pair. This establishes no physical readiness or agreement between independent devices.

**Risks.** The [first screen test](../assess/evidence/native-20261215T022420229663Z/screens/04-mixer.png) captured an unfinished render after a fixed delay. The review now checks for a visible meter within five seconds and fails with the last image on timeout. Two screens needed a second observation in the [rerun](../assess/evidence/native-20261215T022638235055Z/review.log). The simulator does not open audio devices, send packets to a rig or activate a physical output.

**Annotations.** Source 71769bb, [scorecard](../assess/assessments/2026-12-15-02-27-54-172-cc50994.md), [operator steps](../native/README.md#verify-the-inputs-for-one-show). I inspected all 15 browser captures and 21 Mac renders. See [missing](../assess/evidence/native-20261215T022638235055Z/screens/18-input.png), [swapped](../assess/evidence/native-20261215T022638235055Z/screens/19-swapped.png), [verified](../assess/evidence/native-20261215T022638235055Z/screens/20-checked.png) and [stale](../assess/evidence/native-20261215T022638235055Z/screens/21-stale.png). The real loopback publication moved from revision 5 to 114. Joining the new show required checking it again. The three local processes received all 300 deliveries with p95 6.127 ms to the last process. Run python3.12 -B assess/host.py, the Local-Codex virtual environment's Python with -B studio/test_ui.py, then python3.12 -B native/verify.py. All five readiness criteria passed. Four physical and two human criteria remain open.

### 2026-12-14 · Restore the queue after a damaged command

**Subject.** Can Studio preserve the last committed set, explain why an edit failed and still accept later edits?

**Claims.** [The first restart](../assess/evidence/isolation-development/before.txt) failed on a truncated synthetic command. The host now compares the admitted digest, length, actor, workspace and operation identity before each dispatch and replay. A damaged entry gets a terminal rejection in the same transaction as the trace, audit and dependency release. A repeat submission returns its stored outcome. The dispatch check can deny a turn without editing its command. Hook failure and an unwinding reducer stop that turn. The [host tests](../assess/evidence/host-20261215T023358197435Z/cargo.txt) exercised both damage cases across four pending phases, read-only preview failures, a substituted replay ID, 120 intervening trace rows and other actors. The separate 10,000-command load on 100 actors recorded p95 9.857 ms with no missing outcomes.

**Questions.** Which service should an operator use to reconcile uncertain external effects? No real effect connector runs here. An intentional replacement still requires an independent review.

**Risks.** The [first browser recovery](../assess/evidence/ui-20261215T023131775914Z/failed.png) still displayed a pending edit. A receipt read now returns the rejected outcome as data, enabling refresh. The sidebar lists the five most recent quarantined commands for this actor and the total. This local defense covers a damaged command body with intact admission metadata. It cannot authenticate a rewritten database, repair a damaged actor snapshot, catch a process abort or isolate arbitrary plug-in code. These tests ran exclusively on disposable SQLite stores. No fault endpoint or external effect was added.

**Annotations.** Source 0b7b478. Chromium paused Studio, submitted a 46% guitar change, then stopped the disposable worker. The test changed the queued value to 91% before restart. [After Resume](../assess/evidence/ui-20261215T023410765410Z/16-rejected.png), the original 50% remained. The exchange, route and target were marked skipped. [A separately reviewed edit](../assess/evidence/ui-20261215T023410765410Z/17-isolated.png) committed 47% at revision 17. The earlier failure remained visible. Reproduce with python3.12 -B assess/host.py, the Local-Codex virtual environment's Python with -B studio/test_ui.py and python3.12 -B native/verify.py. I reviewed all 17 browser and 21 Mac renders. The [assessment](../assess/assessments/2026-12-15-02-35-33-540-91883fd.md) passed all four isolation checks. All 300 loopback deliveries arrived. The 95th percentile to the third process was 2.822 ms. This is software timing on one Mac. Physical and performer results remain open.

### 2026-12-14 · Twelve independent synthetic mixer inputs

**Subject.** Will one interrupted line disturb the other eleven when packets arrive out of order?

**Claims.** The receiver checks stream identity and opens each sealed packet before filling a block. In the [test](../native/StreamChecks.swift), six synthetic players supplied two lines each. Each pair arrived in reverse order across a short sequence counter wrap. Of 12,000 scheduled blocks, 11,964 arrived and all 36 deliberate gaps occurred on the intended lines. The mixer retained its labels and the other eleven inputs matched their generated samples. The first returning block stayed muted. A second consecutive valid block started a 96-frame fade. Another gap restarted the check. The greatest absolute difference across 96,000 output samples was 3.92 × 10⁻⁸ or less, within the 10⁻⁶ test limit. The [measurements](../assess/evidence/native-20261215T023948040768Z/measurements.ndjson) include 1,147,392 valid input samples compared exactly and twelve restored lines.

**Questions.** How far will two independent sample clocks drift during a long set? This fixture advances every receiver on one synthetic clock.

**Risks.** Two consecutive good blocks are a software test policy. A real route needs clock acquisition, hardware measurements and performer judgment. No real-time callback, wired link, listener or hardware fallback was measured. Brunch still shows two strips. The twelve-line workload runs in verification only.

**Annotations.** [Scorecard](../assess/assessments/2026-12-15-02-40-57-661-b0cd8fa.md) for source 438c361. All four stream criteria passed. The Mac app uses the same receiver in its silent two-line soundcheck. I inspected 17 browser images and 21 Mac renders. The three loopback consumers received 300 cues with 3.368 ms p95 to the last process. The [reproduction instructions](../native/README.md#check-a-twelve-line-rehearsal-offline) explain the scope.

### 2026-12-14 · Two calibrated clocks in an offline rehearsal

**Subject.** Will the two channels stay aligned when their sources run at different rates?

**Claims.** [The synthetic pilot](../native/ClockChecks.swift) runs one 48 kHz source 180 parts per million fast and one 150 slow. Fixed offsets are three and fourteen frames. Calibrated markers carry a small alternating error. In thirty seconds the two uncorrected clocks would finish 475.2 frames apart. After three seconds of warmup the maximum corrected position error was below 0.052 frames for either stream. Absolute sample error stayed below 0.000336 against the generated 125 Hz reference. The maximum rate estimation error was 1.251 parts per million or less. The two buffers held between 226 and 430 frames with 768 slots each. The largest correction was under 360 parts per million.

**Questions.** When a sender returns, can the mixer recheck its identity and calibration on that line alone while every other strip continues?

**Risks.** This experiment assumes independently trustworthy timing markers and a known reference delay. It does not derive timing from network arrivals. Linear interpolation here serves the test tone only. No music, acoustic quality, physical transport, audio callback deadline or device synchronization was measured. Brunch continues to use the shared-clock simulator for preflight.

**Annotations.** [The regression](../assess/evidence/clock-development/before.txt) accepted a late replacement marker after the old one expired. The receiver now checks the old marker first. The last valid boundary passed at frame 48,000. Frame 48,096 required a new calibration. The [measurements](../assess/evidence/native-20261215T024733025935Z/measurements.ndjson) came from source 7f6f69d. Run the [native verification command](../native/README.md#check-two-independent-sample-clocks) to reproduce the experiment. The [scorecard](../assess/assessments/2026-12-15-02-48-55-046-cc499f3.md) passed all four clock criteria. All 300 control deliveries arrived with p95 13.674 ms to the last process on this Mac. That is independent of audio latency. The 10,000-command host run recorded p95 9.273 ms. I reviewed 17 browser and 21 native images, verified the Mac signature and confirmed the two private local slots stayed unpublished.

### 2026-12-14 · One held mixer line and a reviewed return

**Subject.** Can a fixed input stay silent until the operator verifies its source and timing while the healthy input continues?

**Claims.** [Recovery drill](../native/README.md#rehearse-a-clock-interruption) on an active Mixer song generates an independent test tone per line. A reset or clock expiry holds the affected strip. A fresh check binds the exact show, epoch and labeled route, issues new local keys and verifies each packet with its full sequence and timing. Two measurements and at least another buffered block enable review. Delayed review continues consuming blocks. Restore accepts one current approval. Previous approvals, mismatched routes and damaged packets cannot restore the signal. The first [failed run](../assess/evidence/rejoin-development/missing-recheck.log) only selected a target for manual resets. Selection now follows the receiver's actual hold state.

**Questions.** Can the rehearsal check the new song's effect settings while the current settings remain in place, then apply only the reviewed change at a block boundary?

**Risks.** This is a stepwise simulation using two generated pilots. Only simulated time advances. The local keys do not establish device identity on a LAN. No input, speaker, live render deadline, physical outage or human judgment was measured. A different physical interface still needs operator review and a new qualification.

**Annotations.** [The run](../assess/evidence/native-20261215T025623356936Z/measurements.ndjson) compared 105,120 unaffected samples to an uninterrupted path with zero differences. Across separate holds, 8,256 affected samples remained silent and eight 96-frame fades matched within 10⁻⁷. Master and line mute survived. I reviewed 17 browser captures and 25 Mac renders including [loss](../assess/evidence/native-20261215T025623356936Z/screens/23-held.png), [review](../assess/evidence/native-20261215T025623356936Z/screens/24-check.png) and [return](../assess/evidence/native-20261215T025623356936Z/screens/25-resume.png). The [scorecard](../assess/assessments/2026-12-15-02-58-25-346-524c5b3.md) covers the host, browser and native runs against 0fa12bb. The 10,000-command run recorded 10.084 ms p95. All 300 local cue deliveries arrived with 3.395 ms p95 to the last process. The Mac signature, loopback pin and two unpublished Studio slots verified.

### 2026-12-14 · Preflight the bundled rehearsal cue

**Subject.** Can the operator test the next reverb change before changing songs?

**Claims.** [Preview next](../native/README.md#check-the-next-effect-before-advance) checks the signed cue, renders each required preset once in offline mode and tests a bounded transition. Advance waits for the latest check and revalidates the controller signature, owner, prior cue, selection and sequence. A rejected check retains the current song. The Mixer reuses the checked response after Advance. The test rejected a late response, a changed signature, local mode, missing sequence, duplicates, five malformed outputs and a renderer failure. The two simulated changes went from 15% to 50% and back to 15%. A five-block fade starts at frame 2,400 in a one-second response. The largest difference across 96,000 guitar samples against the double-precision reference was below 1.11 × 10⁻⁹. Every vocal sample stayed identical. Mute and faders stayed in place.

**Questions.** Can a receiver prove the exact final duration and reconstruct an encrypted recording without access to the recorder's working index?

**Risks.** This is an offline test of two simultaneous impulse responses. The post-change meter uses only the destination response. These results cannot certify clicks, physical delay, AUv3 continuity or human judgments. The preflight applies to the bundled signed controller, leaving Studio following independent.

**Annotations.** The [measurements](../assess/evidence/native-20261215T030327998716Z/measurements.ndjson) and [scorecard](../assess/assessments/2026-12-15-03-05-03-495-5407d0b.md) bind source a6107ee. See [held](../assess/evidence/native-20261215T030327998716Z/screens/26-effect-held.png), [ready](../assess/evidence/native-20261215T030327998716Z/screens/27-effect-ready.png) and [applied](../assess/evidence/native-20261215T030327998716Z/screens/28-effect-applied.png). I reviewed 17 Chromium and 28 Mac captures. The 10,000-command host run recorded 14.281 ms p95. All 300 Mac control deliveries arrived with a 3.865 ms p95 to the last process. The Mac signature and private Studio pin verified. Both original slots stayed unpublished.

### 2026-12-14 · Close and verify a receiver-side stereo recording

**Subject.** Can the local receiver prove it has the complete show after losing access to the working recorder?

**Claims.** The [final index](../native/Stage/Archive.swift) binds a show, schema, independent frame count, ordered intervals, acknowledgements and checksums in a sealed object. Publication refuses replacement. Finishing again compares the recovered contents and keeps the same receiver files. Pending audio and an unindexed tail prevent closure. Confirmed files are verified before local reclamation. The process test stops after publication before saving the local receipt. Both subsequent launches preserve all four files. During [readback](../native/ArchiveChecks.swift) the working folder was unavailable. The complete 57,600,000 frames in 240 segments matched the original 345,600,000 bytes by SHA-256. The second timeline reported a gap at frames 240,000–479,999. Its later range remained at 480,000. Strict playback delivered zero frames of the incomplete recording.

**Questions.** How can a rehearsal operator see the recorder backlog, capacity and gaps without opening a test report?

**Risks.** The generated signals represent 20 minutes. No 20-minute physical outage was measured. The test keeps the key in the parent and uses a local private directory. It cannot certify power loss, real capture, durable key storage or a cloud upload. A new recording requires a separate directory. The independent Python checker receives only synthetic metadata and temporary links to sealed objects. No keys or audio files are included in evidence.

**Annotations.** [Reproduction](../native/README.md#verify-a-finished-recording-independently), [independent audit](../assess/evidence/native-20261215T030958061205Z/archive-audit.json), [interrupted processes](../assess/evidence/native-20261215T030958061205Z/process-recovery.ndjson) and [scorecard](../assess/assessments/2026-12-15-03-11-39-174-acf7005.md) cover source be92957. The three-cue test also finalized the stereo mix and checked its digest. All five interruption points recovered 4,320,000 bytes apiece. The host p95 was 10.174 ms across 10,000 commands. The local controller delivered 300 cues with 3.485 ms p95 to the last process. I reviewed 17 browser and 28 Mac captures, the signature, pin and unchanged local set.

### 2026-12-14 · Check a silent recording in Mixer

**Subject.** Can the operator see whether the receiver has the entire program after a simulated outage?

**Claims.** [Recorder test](../native/README.md#test-the-recorder-in-mixer) separates scenario selection from the Run test button. The worker generates 15 seconds from the active preset, applied faders, line mutes and master. It measures the actual local queue, remaining whole-segment capacity and confirmed duration during the interruption, after reconnection and at closure. The [successful case](../assess/evidence/native-20261215T031537306403Z/screens/30-complete.png) held ten seconds and recovered all fifteen. With five seconds of capacity, [the second case](../assess/evidence/native-20261215T031537306403Z/screens/31-gap.png) retained ten seconds and showed the interval from second five to second ten as missing. A muted run had zero peak. An unmuted generated signal produced a peak of 0.0886 at the selected test gain. No levels or clip indicators changed. A failed request discarded prior success and a late result could not replace a newer choice.

**Questions.** Can the same effect preflight used for local Preview safeguard independent Studio followers across a stale cue, a new show and a connection outage?

**Risks.** The screen shows snapshots of a completed offline exercise. It cannot show live hardware, network capture or S3 health. Temporary test files remain encrypted and are removed after a normal return. No microphone, audio route, real identities or uploads were involved. Mac rendering and unsigned iPad compilation leave all four physical and two performer checks open.

**Annotations.** Source 72c02c1 produced the [measurements](../assess/evidence/native-20261215T031537306403Z/measurements.ndjson) and [assessment](../assess/assessments/2026-12-15-03-17-16-238-544536b.md). I checked 17 browser captures, 31 Mac renders, app signature, publisher pin and idle Studio. The 10,000-command run reached 10.314 ms p95. All 300 loopback cue deliveries reached the three processes with 4.290 ms p95 to the last process. Measured audio latency remains open.

### 2026-12-14 · Prepare Studio effects before joining

**Subject.** Can Guitar, Vocal and Mixer follow signed Studio cues using only verified settings?

**Claims.** Each window checks the entire pinned show, prepares each distinct preset once and reuses those samples. A pending check cannot enable Join. A fresh request supersedes the previous one. Changing the publisher, epoch, manifest or show revision invalidates the bank. The [failed preset view](../assess/evidence/native-20261215T032310528707Z/screens/32-preset-held.png) names the line and percentage and offers a retry. The [local Mixer](../assess/evidence/native-20261215T032310528707Z/screens/33-preset-local.png) distinguishes local selection from a signed cue. The [process trace](../assess/evidence/native-20261215T032310528707Z/follow/trace.ndjson) includes full response digests. Each of three processes prepared three settings. All 600 channel responses across 300 cue deliveries matched an independently generated reference. Disconnection, changed confirmation, skipped sequence and replacement show preserved the last checked scene until a valid transition.

**Questions.** Can a saved mixer level for a specific occurrence override the show default without changing its duplicate or the master mute?

**Risks.** Silent generated tests on this Mac do not assess physical equipment, actual sound or recording uptime. The timing is local control delivery only. The review covers the built-in reverb. The offline fixture has no third-party effect host.

**Annotations.** The [scorecard](../assess/assessments/2026-12-15-03-24-50-466-b4a2406.md) covers source 6578750. The control run reached 3.008 ms p95 to the last process. The separate 10,000-command host run reached 10.083 ms p95. I verified 17 browser and 33 Mac screenshots, the ad hoc signature, local pin and two unpublished songs. [Follow Studio](../native/README.md#follow-studio-in-separate-mac-windows) describes the operating steps.

### 2026-12-14 · Recall a mixer scene by show, slot and line

**Subject.** Can an operator set a common level and mute while reserving a different mix for one Sea Glass?

**Claims.** Studio now previews and commits one field at a time through Bitparty. Gain uses tenths of a dB in half-dB increments between −60 and 0. Mute is boolean. Clearing a field restores inheritance. Explicit zero and false survive replay. The signed show carries the changes in version 2. Version 1 retains the manual workflow. The Mac checks the pinned duo profile and uses its line IDs. A recalled scene cannot move a route, clear clip holds or switch the master. The Mac rejected 17 independently signed invalid documents.

**Questions.** Will Guitar, Vocal and Mixer hold the last verified scene when Studio disappears, then apply only the reviewed replacement after reconnect?

**Risks.** This is a local synthetic fixture. Only the local editor writes the draft. Stage changes stay temporary. Production role enforcement, physical I/O and performer ratings remain open. Both original Studio songs were untouched. I restarted the idle local Studio after checking its process, port and empty queues. Its key and two unpublished songs matched afterward.

**Annotations.** Source 1cd5129 passed [five scene checks](../assess/assessments/2026-12-15-03-36-09-249-de7a6bb.md). I reviewed 20 Chromium and 36 native images. Compare [show](../assess/evidence/native-20261215T033408660737Z/screens/34-scene-show.png), [copy](../assess/evidence/native-20261215T033408660737Z/screens/35-scene-copy.png) and [return](../assess/evidence/native-20261215T033408660737Z/screens/36-scene-return.png). The [offline measurements](../assess/evidence/native-20261215T033408660737Z/measurements.ndjson) show guitar peaks of 0, 0.176777 and 0 after the fader and a zero master peak throughout. Studio's separate 10,000-command run had a 12.205 ms p95 and 306.837 ms maximum. The existing control fixture's p95 was 4.897 ms. Neither measures physical sound latency.

### 2026-12-14 · Check the proposed slot and levels before rejoining Studio

**Subject.** How does the operator distinguish two copies of Sea Glass when both say 96 BPM?

**Claims.** Brunch shows the current slot at the top. If the controller moved, the rejoin row shows the proposed slot, cue and any signed level or mute changes. A local adjustment stays applied through disconnection and stale confirmation. Rejoining a different slot discards temporary levels. Compare [the proposal](../assess/evidence/native-20261215T033955259512Z/screens/37-scene-review.png) with [the confirmed cue](../assess/evidence/native-20261215T033955259512Z/screens/38-scene-rejoined.png).

**Questions.** Can the editor recover a save when it loses the reply, without submitting a new change or confusing a later error with a missing receipt?

**Risks.** Both [follow runs](../assess/evidence/native-20261215T033955259512Z/follow.log) used local processes and a single outstanding cue. The mixer rendered generated impulse samples offline. The test stopped and reopened a disposable local controller. No physical disconnection, audio delay, remote access or performer quality was assessed.

**Annotations.** [Assessment](../assess/assessments/2026-12-15-03-41-55-402-9f83c0d.md) for 1dc3aaa. The second [trace](../assess/evidence/native-20261215T033955259512Z/follow/scenes/trace.ndjson) contains 300 matched role reports. All 100 mixer peak pairs matched the expected mute or level within 0.001 dB. The master peak was zero throughout. The p95 from dispatch to the last process report was 4.340 ms. The original fixture reached 3.582 ms p95. The separate 10,000-command host run reached 10.254 ms p95. I reviewed 20 Chromium captures and 38 native screens.

### 2026-12-14 · Reconcile uncertain saves in Studio

**Subject.** Is the command missing, or did the browser only lose the reply?

**Claims.** Studio checks the stored operation ID, workspace, actor, input fingerprint and expected result against the original receipt. Reconcile handles a failed view refresh independently. A missing receipt requires an explicit review with the original ID. A stale edit requires a new preview. Drop retry checks for a late receipt before dropping local state. Conflicting input, wrong output and a missing route leave the command pending.

**Questions.** How much of the slowest load-test batch occurred before individual commits, and how much elapsed between each commit and the batch receipt check?

**Risks.** These identifiers bind local development operations. They do not authenticate remote devices. Recovery depends on the same browser storage and Studio journal. Faults were limited to Chromium interception in a separate temporary store. The idle Studio on port 31908 restarted with the original publisher, two unpublished songs and four empty queues.

**Annotations.** [Assessment](../assess/assessments/2026-12-15-03-48-19-826-d758bb3.md) for beaa22e. I reviewed 23 Chromium and 38 Mac images. See [lost response](../assess/evidence/ui-20261215T034621788496Z/21-lost.png), [review](../assess/evidence/ui-20261215T034621788496Z/22-retry.png) and [mismatch](../assess/evidence/ui-20261215T034621788496Z/23-wrong-receipt.png). The [host trace](../assess/evidence/host-20261215T034611719294Z/load.json) records a 10.654 ms p95 over 10,000 commands. Eight adjacent observations exceeded 150 ms, reaching 678.895 ms. The harness checks each receipt after draining its batch. The trace cannot identify the cause. The scene follow run reached 4.576 ms p95 on a separate workload.

### 2026-12-14 · Time individual host commits

**Subject.** Separate the time before each command commits from the wait for the remaining batch and receipt read.

**Claims.** [The test build](R0.md#reading-the-two-load-timers) observes admission and all four transaction steps. The collector matched 40,000 steps to 10,000 operations and reproduced every original receipt duration. The p95 time from submission to commit return was 9.076 ms. Observing the receipt after draining the batch took 10.235 ms at p95. For the slowest receipt, the commit took 4.058 ms and the remaining time was 13.964 ms. Each service lane contributed 2,500 operations.

**Questions.** Can the operator inspect open checks, numeric claims and linked evidence from a single local view?

**Risks.** The previous maximum of 678.895 ms did not recur. The older trace lacks the new probes. Its cause remains unknown. SQLite call durations include OS scheduling. The control test has no hardware timing authority.

**Annotations.** Source 09d498e. [Raw samples](../assess/evidence/host-20261215T035036569927Z/timing.json), [summary](../assess/evidence/host-20261215T035036569927Z/report.json) and [scorecard](../assess/assessments/2026-12-15-03-52-36-742-cdc3f68.md). The four lane p95 values ranged from 6.793 to 9.660 ms. I checked both local 100-cue runs, 23 Chromium and 38 Mac images, the signed Mac build, the unsigned iPad build, the idle Studio key and unchanged unpublished songs. The probes compile only in Rust tests.

### 2026-12-14 · Reopen a saved change from Trace

**Subject.** Compare the state immediately before and after a committed Brunch or thermostat command, even if the workspace has moved on.

**Claims.** [Trace](../README.md#compare-a-saved-change) builds a link from the scoped trace, command receipt and event. It binds the actor, operation, timestamp in ticks, action, command hash, revision and both state hashes. The reader traverses the recorded commands once through the selected event. Chromium checks the event and both state hashes before rendering. The page has no editor or command path. The Rust fixture reopened revision 1 after a restart and 120 newer trace rows, including later commands with identical state. The database recorded zero writes. Six invalid references and eight damaged journal cases yielded no state.

**Questions.** Can an operator reverse a mistaken draft change without replacing the published show or replaying external actions?

**Risks.** This is a local integrity check. It supplies no device identity or remote grant. Reading a long history uses the local worker until replay finishes. The comparison needs its original journal and the running Studio service. An earlier uninstrumented 678.895 ms load observation remains unexplained. Physical audio, wired link timing, device installation and musician ratings remain unmeasured.

**Annotations.** [Brunch](../assess/evidence/ui-20261215T040710569209Z/24-edited-copy.png) showed 15% to 50% guitar, vocals 8% and 96 BPM at r2 and r3. The original link still resolved at r8. The [thermostat](../assess/evidence/ui-20261215T040710569209Z/25-room-comparison.png) showed 24 °C to 25 °C and a [changed response](../assess/evidence/ui-20261215T040710569209Z/26-mismatched-comparison.png) exposed no state. The [initial browser attempt](../assess/evidence/ui-20261215T040526102147Z/failed.png) expected a link on a rejected edit. The corrected test checks that the link is absent, then selects the earlier commit. [Host timings](../assess/evidence/host-20261215T040658697469Z/report.json) over 10,000 operations gave 8.850 ms p95 through commit and 10.054 ms p95 through receipt. [The synthetic follow run](../assess/evidence/native-20261215T040727123277Z/report.json) matched 300 role reports and all 100 generated peak pairs. I reviewed 26 Chromium and 38 Mac images and checked the signed Mac app and the unsigned iPad build. [Assessment](../assess/assessments/2026-12-15-04-09-15-907-2b99757.md) of 7763be1. Only the isolated branch changed. I restarted the idle loopback service and verified its five updated assets, original publisher and two unchanged, unpublished songs.

### 2026-12-14 · Reverse the latest Brunch draft edit

**Subject.** Can a musician undo a change while keeping the original receipts, the signed show and the song currently cued?

**Claims.** Use [Undo last edit](../README.md#undo-the-last-brunch-edit) in Structure. The [preview](../assess/evidence/ui-20261215T041617516602Z/27-undo-review.png) restores the third song's guitar from 50% to the 15% default. Cancel left the revision untouched. Apply created a distinct command with an [inspectable record](../assess/evidence/ui-20261215T041617516602Z/28-undo-comparison.png). A [competing edit](../assess/evidence/ui-20261215T041617516602Z/29-undo-conflict.png) left the two Sea Glass occurrences at 31% and 46% and rejected the stale reversal. The publisher, active song and sequence did not change.

**Questions.** What can a cold start restore from an independent copy of the journal while a sandbox edit is paused?

**Risks.** Only the last successful draft edit is reversible. The next draft edit replaces it. Publishing, cueing or reversing clears it. Older stores start tracking at the next edit. The saved draft and journal use the local synthetic fixture only. The iPad build is unsigned and uninstalled. All sound path and physical claims still require a rig and the musicians. The previous 678.895 ms observation remains unexplained.

**Annotations.** [The host](../assess/evidence/host-20261215T041605725596Z/cargo.txt) stores the previous projection in the same SQLite transaction as the event. The browser can reference only the source ID. Both preview and commit check the actor, source work item, revision, trace and state hashes. Damaged bytes inserted between delivery and commit rejected the edit. Replay derives its input directly from the journal and works without the cache. Tests restored the exact occurrence ID, sparse zero and false values and a G chord anchor while advancing the chart revision. I kept the [failed browser attempt](../assess/evidence/ui-20261215T041448870174Z/failed.png) where navigating with a fragment left the offline view active. The corrected test reconnected before opening Structure. [Host timing](../assess/evidence/host-20261215T041605725596Z/report.json) p95 was 8.899 ms for 10,000 commits and 9.867 ms through receipt inspection. I reviewed 29 Chromium images and 38 Mac rehearsal images. The [native run](../assess/evidence/native-20261215T041635679460Z/report.json) used the signed browser export. The same application key and both original unpublished songs remained in the idle loopback Studio. The [scorecard](../assess/assessments/2026-12-15-04-18-14-441-81f4739.md) covers source 1994fd0.

### 2026-12-14 · Two generated senders and a muted Mac mixer

**Subject.** Can Check lines reject a wrong or late signal before Arm or Join?

**Claims.** The [sender run](../assess/evidence/native-20261215T043426199669Z/senders.json) used three distinct Mac processes and private pipes. The signed input plan sends Guitar A and Vocal B to strips one and two. Each request has a fresh secret and is bound to the show, signer, revision, epoch, route and attempt. Only the mixer verifies the signed document. The Mac app checked 96 samples on each input, measured peaks of 0.25 and 0.5, and checked the master for zero on every frame. [Node](../assess/evidence/native-20261215T043426199669Z/sender-audit.json) independently opened two more generated blocks, checked every PCM24 value and rejected eight invalid requests. No request secrets enter the report.

The [timeout](../assess/evidence/native-20261215T043426199669Z/screens/39-timeout.png) identified Vocal B and blocked Arm. An on-time retry [enabled Arm](../assess/evidence/native-20261215T043426199669Z/screens/20-checked.png). Eighteen refusal cases covered a single sample changed under the same peak, crossed packets, wrong publisher or show, repeated replies, a reassignment during a check and a stalled worker. [Studio join](../assess/evidence/native-20261215T043426199669Z/screens/08-connect.png) requires both lines and the effects check. Changing inputs or cancelling invalidates any pending result.

**Questions.** Can a newly created effect reproduce a saved preset after an offline restart? Can the mixer reject a mismatched unit, state or latency before the next cue?

**Risks.** The child processes simulate a single block each. This is neither device authentication nor evidence of network audio. The iPad target compiled unsigned and uses the in-process path. No physical routes, performers, uploads, real media, device installs or public services were used. B2–B5, readability and sound remain open. A previous 678.895 ms batch observation remains unexplained.

**Annotations.** The first [Vision transcript](../assess/evidence/native-20261215T043137311553Z/screens/19-swapped.txt) read an uppercase A as U+0410. I inspected [the screen](../assess/evidence/native-20261215T043137311553Z/screens/19-swapped.png), retained the failed run and added a regression requiring the A label even when the recognizer uses the other code point. All eight assessment tests passed. Raw Cargo transcripts preserve the tool's whitespace. For source 59e3d95, [10,000 local operations](../assess/evidence/host-20261215T043401159641Z/report.json) measured 9.056 ms p95 through commit and 10.161 ms through receipt. Zero exceeded 150 ms. I reviewed [29 Studio images](../assess/evidence/ui-20261215T043410242884Z/report.json) and [39 Mac screens](../assess/evidence/native-20261215T043426199669Z/report.json). The [scorecard](../assess/assessments/2026-12-15-04-36-10-508-cad153e.md) has 124 passes and six open items. Run the [local verification](../native/README.md#build-and-verify) on matching sources.

### 2026-12-14 · Restore a built-in effect before applying it

**Subject.** Can the rehearsal render the approved reverb from saved settings in another process?

**Claims.** On source 37bfe94, the [original process](../assess/evidence/native-20261215T044308969949Z/hall-save.ndjson) ran Apple's built-in Medium Hall directly. A [new process](../assess/evidence/native-20261215T044308969949Z/hall-reopen.ndjson) restored the three generated states from a temporary directory. The two channels had matching digests for every 48,000-frame response at 8%, 15% and 50%. The six distinct channel digests cover 288,000 sample values. Each binary property list measured 326 bytes. Python independently checked its checksum, component identity and name. The rehearsal also checks the version against the local component and compares decoded values to a new reference because property-list order can change. It restores into a fresh instance in memory before rendering.

Twelve incompatible or corrupt cases and four bad delay values failed closed. A mismatched 50% preview left cue 1 at guitar 15% and vocal 8%. In a separate disposable run the reader rejected an empty object, truncation, a swapped file and excessive padding. Returning the original file reproduced the direct responses. These extra checks contribute no additional rubric points.

**Questions.** Can an approved third-party effect meet the same recall test and stay within the measured wired latency budget? Does the physical transition sound clean?

**Risks.** The local rehearsal limits state to 64 KiB and the effect's reported delay to one 96-frame block. These are local engineering choices. Version 67072 of this built-in unit reported zero delay. Neither that value nor the offline sample comparison measures hardware latency. The app saves state in memory. Only the restart test writes temporary presets. No third-party unit, device, physical signal, network audio or performer was tested.

**Annotations.** The first [default SDK build](../assess/evidence/native-20261215T044130657382Z/swift.log) rejected the older access method. The [adapter](../native/Stage/Offline.swift) uses scoped access on version 27 and retains the older target path. Both compilation targets reproduced five direct settings. [Host](../assess/evidence/host-20261215T044243162421Z/report.json) control p95 was 8.345 ms through individual commits and 10.193 ms through batch receipts. The earlier 678.895 ms observation remains unexplained. [Studio](../assess/evidence/ui-20261215T044252371820Z/report.json) produced 29 reviewed images. The 39 [Mac images](../assess/evidence/native-20261215T044308969949Z/report.json) matched the prior reviewed set byte for byte. The [scorecard](../assess/assessments/2026-12-15-04-45-16-640-2f7682e.md) reports 127 local passes and six open checks. Keep the raw Cargo output including its whitespace.

### 2026-12-14 · Size the local recording queue before a simulated outage

**Subject.** Can the operator check storage and see the difference between a full queue and a lost interval?

**Claims.** In [Mixer](../native/README.md#test-the-recorder-in-mixer), choose **Recorder test** and **20 min offline**. The [preflight](../assess/evidence/native-20261215T045259255933Z/screens/40-storage.png) compares two readings with a 414,728,064-byte minimum. It requires room for 345,606,720 bytes of sealed audio plus 20% spare. Short tests keep two segments spare. A stale response cannot start a test. The [low-space case](../assess/evidence/native-20261215T045259255933Z/screens/41-space-held.png) blocks Run. A fresh check at start and further checks during writes stopped the test when the available space changed.

The [long test](../assess/evidence/native-20261215T045259255933Z/screens/42-restored.png) uses a five-second generated stereo mixer loop, shifted by one 96-frame block each interval. All 240 active segments had different audio digests and each sealed file measured 1,440,028 bytes. The queue reached 1,200 seconds without confirmation, reopened intact and drained locally. Every range and checksum verified across 57,600,000 stereo frames. A separate [short test](../assess/evidence/native-20261215T045259255933Z/screens/31-gap.png) still reported the missing five seconds. A full queue alone does not mean audio was lost.

**Questions.** How closely can the three Mac processes apply the same signed cue when measured at the actual selection change? Can an observer identify a late peer separately from time spent collecting its response?

**Risks.** These are generated signals in temporary local storage. The free-space check does not allocate or reserve physical blocks. The queue has its own byte limit. The 20-minute test covers virtual sample time. It stops generating audio before local confirmation. Projected catch-up during continued capture uses measured sealed bits divided by the assumed surplus link rate. At 5 Mb/s it estimates 1,026 seconds. A 1 Mb/s link would fall behind. Neither is a throughput measurement. B2–B5 and musician ratings remain open.

**Annotations.** Source a377740. [Raw readings](../assess/evidence/native-20261215T045259255933Z/measurements.ndjson), [independent calculations](../assess/evidence/native-20261215T045259255933Z/report.json), [Studio](../assess/evidence/ui-20261215T045243160625Z/report.json), [control](../assess/evidence/host-20261215T045234396577Z/report.json) and [assessment](../assess/assessments/2026-12-15-04-55-07-298-3ae62f0.md). I reviewed six recorder screens, verified 36 unchanged Mac images against the prior review and inspected 29 browser images. The independent checker rejected five deliberate corruptions in memory. The 10,000 control commands measured 8.711 ms p95 through commit and 10.037 ms through receipt. The older 678.895 ms observation remains unexplained. The raw Cargo log preserves its original trailing whitespace.

### 2026-12-15 · Compare the two players with the mixer

**Subject.** Do all three local models change to the same song occurrence within the proposed timing budget?

**Claims.** Both 100-cue runs matched all 300 selections to the signed show, authority epoch, sequence, occurrence and prepared effect. [Run one](../assess/evidence/native-20261215T050048252969Z/follow/trace.ndjson) had a maximum spread of 0.433 ms and 2.982 ms p95 through the desk update. [Run two with scenes](../assess/evidence/native-20261215T050048252969Z/follow/scenes/trace.ndjson) had a maximum spread of 0.886 ms and 2.945 ms p95 through the update. The two p95 delays from the last update through collection were 0.323 and 0.479 ms. The slowest dispatch in each run was the first browser click, at 53.664 and 52.486 ms through the update. The remaining commands used the Studio command endpoint.

**Questions.** If Studio is paused with an accepted edit, how long should it remain eligible? What happens if the worker restarts after the ten-minute interactive limit?

**Risks.** The [test](../native/README.md#compare-cue-changes-on-one-mac) measures prepared models sharing a Mac clock. Each interval covers selection through desk binding. The outer timestamps give a conservative upper bound on spread. The test excludes screen refresh, physical device clocks, audible changes and network timing. It cannot qualify B2. No wired setup is available. The earlier 678.895 ms host observation remains unexplained.

**Annotations.** Tested 899331c. [Native report](../assess/evidence/native-20261215T050048252969Z/report.json), [Studio](../assess/evidence/ui-20261215T050032434164Z/report.json), [control](../assess/evidence/host-20261215T050023498728Z/report.json) and [assessment](../assess/assessments/2026-12-15-05-02-41-810-4f4ce39.md). The 10,000 host commands took 9.140 ms p95 through commit and 10.249 ms through receipt. Twelve assessment tests passed, including one-nanosecond failures against both limits, wrong identities, missing roles, mismatched clocks and slow report collection. Independent Ed25519 and integer timestamp checks reproduced the results. I reviewed 29 browser images. All 42 Mac screenshots matched the prior reviewed files byte for byte. The Cargo log preserves its original whitespace.

### 2026-12-15 · Prevent expired edits and cues from changing a show

**Subject.** Can a paused operation run after the interactive deadline?

**Claims.** [The journal](R0.md#when-a-queued-edit-is-too-old) records host admission time for new interactive and stage work. At the next step, a ten-minute-old edit or cue expires before it can change the show. A command one millisecond younger still committed. The [host tests](../assess/evidence/host-20261215T050748922066Z/cargo.txt) covered all four pending positions, duplicate retries, a dependency cycle, an earlier clock, a fresh cue prediction and the old schema. After restart, the [browser](../assess/evidence/ui-20261215T050759556874Z/30-expired.png) showed a skipped 58% edit. Guitar stayed at 15%. A repeat returned HTTP 409 and the identical receipt. A fresh 39% edit committed.

**Questions.** How much of the longest delay comes from waiting for the writer? Can an observer distinguish time spent in an SQLite call from time the thread could not run?

**Risks.** I applied the same ceiling to Studio cues as to interactive edits. Previously admitted commands have no original timestamp and keep the old behavior. The check runs on Step, Resume or normal scheduling. It uses the host wall clock, so a clock adjustment can affect age. Tests changed only a test clock or one stopped disposable store. The already running Studio worker was left on its previous build. B2–B5 and both musician judgments remain open.

**Annotations.** [Source 488530a assessment](../assess/assessments/2026-12-15-05-10-08-946-2b6de78.md), [browser results](../assess/evidence/ui-20261215T050759556874Z/report.json) and [native results](../assess/evidence/native-20261215T050815818052Z/report.json). I reviewed all 30 Studio images and verified all 42 Mac images were identical to the last inspected set. Both 100-cue runs reproduced the signed selections. Maximum same-Mac spreads were 0.531 and 0.268 ms. The raw Cargo log retains its whitespace.

The [10,000-command trace](../assess/evidence/host-20261215T050748922066Z/timing.json) measured 10.861 ms p95 to commit and 13.394 ms through receipt. All eight reads over 150 ms overlapped the final commit call for zero-based row 6155. That interval ran from 5,236,087,084 through 5,542,200,542 ns after the fixture started. Rows 6149 and 6151 had committed before it began. All six late commits overlapped the full 306.113 ms interval. The longest read was 348.219 ms. These wall-clock samples cannot identify the cause or explain the earlier 678.895 ms observation.

### 2026-12-15 · Check time spent in the SQLite writer

**Subject.** Can we attribute a long write to checkpoint processing?

**Claims.** The [separate test](R0.md#distinguish-time-in-a-checkpoint-from-time-on-the-writer-thread) verified 2,048 new operations and 10,240 host calls. The [raw data](../assess/evidence/host-20261215T051511689448Z/writer.json) includes 89 passive checkpoints at a 1,000-page threshold and 10,151 calls without one. Both synchronous readings were FULL. The longest call lasted 101.516 ms. The writer used 5.415 ms of CPU during that call, which had no checkpoint and reported 684 WAL frames. The longest checkpoint took 10.220 ms. Reopen and replay reproduced the final state without side effects. A second calculation matched the six duration distributions.

The [normal mixed workload](../assess/evidence/host-20261215T051511689448Z/report.json) retained the default SQLite callback. Across 10,000 commands p95 was 11.095 ms through commit and 13.451 ms through receipt. The longest receipt took 255.962 ms. There were 35 late outcomes and 47 late receipts above 150 ms. In [zero-based trace order](../assess/evidence/host-20261215T051511689448Z/timing.json), five long commit calls on rows 3039, 7566, 7831, 8111 and 8370 each overlapped eight late receipts. Row 7238 took 155.263 ms during admission and overlapped seven. All 10,000 operations committed once.

**Questions.** Would a record of writer CPU time on the same mixed commands isolate more of the wait? Which actor work can complete while a receipt is delayed?

**Risks.** I used a separate single-actor test connection so the main load keeps SQLite's automatic behavior. The test hook repeats the original checkpoint threshold. Its clock difference includes waiting or descheduling and cannot identify a storage cause. These results cannot explain the 306.113 ms commit window or the prior 678.895 ms observation. They do not qualify a live device.

**Annotations.** [Assessment](../assess/assessments/2026-12-15-05-17-33-712-183b134.md) for f37ce89. All 22 Rust tests and 14 assessment tests passed. I reviewed the [30 browser images](../assess/evidence/ui-20261215T051525390860Z/report.json), compared all 42 Mac screenshots byte for byte with the previous review and verified both [100-cue traces](../assess/evidence/native-20261215T051542319761Z/report.json). The widest same-host interval was 0.417041 ms. The original Cargo log retains its whitespace.

## 2026-12-15 · Recover the last saved song and its later edits

**Subject.** Can Studio resume an interrupted queue after reconstructing a damaged song and its Undo history?

**Claims.** The [five snapshot checks](../assess/assessments/2026-12-15-05-29-15-738-75086a6.md) passed on source 43b8ec6. [Raw results](../assess/evidence/host-20261215T052644334686Z/cargo.txt) show the first save on the 1,000th committed turn at cursor 5010 in a two-actor test. Rejected work and a duplicate never advanced the count. A simulated clock found no save at 899,999 ms and a save at 900,000 ms, including a restart and pause. Interruptions on both sides of the commit each ended with 1,000 events and 1,000 intents. A separate recovery restored revision 1000 and two later turns. The waiting Undo committed once at revision 1003. Studio refused 13 changes to evidence or metadata and six rehashed changes to the snapshot.

**Questions.** What is holding up the writer during the largest waits? Can the recording remain continuous while the control path waits?

**Risks.** The [mixed load](../assess/evidence/host-20261215T052644334686Z/timing.json) had 9 late commits and 23 late receipt reads in 10,000 operations. Commit p95 reached 10.968 ms and the maximum reached 1,292.658 ms. Three long commit calls and one slow admission overlapped all 23 late reads. No one actor reached the snapshot threshold in this workload. The separate writer fixture cannot establish the cause. [Recovery](R0.md#recover-one-actor-before-resuming-delivery) checks the snapshot and later turns. Replaying from the beginning remains the check for older events. No history was pruned. Recovery from an erased disk, real wired behavior, sound and performer judgment remain separate.

**Annotations.** All 27 Rust tests and 14 assessment tests passed. I reviewed the [30 browser captures](../assess/evidence/ui-20261215T052702651752Z/report.json) and matched all [42 Mac screens](../assess/evidence/native-20261215T052721798862Z/screens) byte for byte to the previous reviewed run. Two signed browser exports matched. All 600 selections across 200 same-Mac cues agreed with their manifests. Only synthetic input and muted output were used. The iPad build is unsigned. The existing loopback worker stayed up with its prior executable.

## 2026-12-15 · Respect a second tab when reviewing simulated temperatures

**Subject.** Does opting out in one browser tab stop a suggestion under review in another?

**Claims.** I reproduced two failures before editing. Reporting the same 19 °C again revived a dismissed proposal. Stopping suggestions in a second tab left Apply usable in the first, which committed a new target of 20 °C. The editor now associates dismissal with the two simulated readings and each opt-in with a fresh identity. It checks both again after the sandbox request and immediately before submission. A different observation can produce another suggestion. Manual edits remain available. A delayed test cannot reopen a suggestion after revocation, even when the user opts back in.

The [1280 px](../assess/evidence/ui-20261215T054432341920Z/room-proposal-1280.png) and [375 px](../assess/evidence/ui-20261215T054432341920Z/room-proposal-375.png) views compare current and tested heating state. With a 19 °C room, lowering the target from 20 to 19 switches the simulated heat off. Opening the preview changed no rows in the four inspected journal tables. After a separate Apply, the tested operation and resulting digest matched one command, five trace entries, one event and one intent. The [Chromium run](../assess/evidence/ui-20261215T054432341920Z/report.json) also exercised a changed response, opt-out during review, a second subscription, a delayed response, a stale click and reopening the local service.

**Questions.** How can the recipient of a committed intent recover a durable acknowledgement after its reply is interrupted?

**Risks.** One simulated room in a single browser profile is the scope of this check. It supplies no external observation source, remote permission service or live thermostat. A previous long write remains unexplained. The [new load trace](../assess/evidence/host-20261215T054417719912Z/timing.json) measured 9.471 ms p95 to commit, 10.672 ms through receipt and zero outcomes over 150 ms in this run. The separate SQLite observer measured a 148.726 ms passive checkpoint. The four wired tests and two performer judgments remain open.

**Annotations.** Tested source 917d0b1. [Scorecard](../assess/assessments/2026-12-15-05-46-46-953-27b5588.md), 27 passing Rust checks, 14 assessment tests, 32 inspected browser images and [42 matched Mac screens](../assess/evidence/native-20261215T054450253486Z/screens). The signed exports, two 100-transition traces and the unsigned iPad build were verified locally. The Studio worker that was already running stayed in place.

## 2026-12-15 · Recover a change when the local recipient has lost its reply

**Subject.** Can another component record a committed actor change once if the writer stops before the reply arrives?

**Claims.** Source 7ac5f6e saves a scoped notice, route position and fingerprint in the actor transaction. A separate SQLite recipient increments its local counter and stores its own receipt in one transaction. The sender records uncertainty before calling it. The [six interruption points](../assess/evidence/host-20261215T055926081823Z/cargo.txt) each ended with one increment and one stable receipt. Two cases needed an explicit retry after lookup found no receipt. The case after recipient commit reused the first receipt without calling again. A waiting route blocked its successors and left another scope able to advance. Prediction, pinned comparisons and replay caused zero deliveries.

**Questions.** Can an encrypted copy preserve both databases and a pending second change? Which transient failures can be retried before a recipient call starts?

**Risks.** This [local test recipient](R0.md) increments a counter. It cannot certify another service, a remote effect, or operator recovery after loss of both stores. The worker does not automatically retry an uncertain effect. Automatic retry timing remains open. The earlier long SQLite call remains unexplained. These [10,000 mixed commands](../assess/evidence/host-20261215T055926081823Z/report.json) measured 9.276 ms p95 and 66.571 ms maximum to commit without the opt-in feed. There were no reads over 150 ms. The active Studio worker stayed on its prior build. No hardware, live input, deployment or push was involved.

**Annotations.** All [six delivery checks](../assess/assessments/2026-12-15-06-02-13-089-1f6669a.md) passed. Chromium compared [a receipt](../assess/evidence/ui-20261215T055940561615Z/local-receipt.png) with both databases and showed [the held operation](../assess/evidence/ui-20261215T055940561615Z/local-hold.png) after a blocked recipient. A restart left its counter at two. The matching stopped-store retry took it to three. The wrong ID and a repeated retry failed. I reviewed 34 Chromium images and compared all 42 [native screens](../assess/evidence/native-20261215T060003582704Z/screens) byte for byte to the previous run. Two local 100-cue traces matched their signed shows and all 600 effect selections. The Mac signature passed and the iPad build was compile-only. Four wired checks and both performer ratings remain open.

## 2026-12-15 · Retry a busy writer before calling the local recipient

**Subject.** A busy SQLite writer previously produced a recorded attempt and an unknown outcome despite the absence of any recipient transaction. Can Studio prove a call has not begun and resume it safely?

**Claims.** Source 335957d reserves the receiver before the sender claims the operation. A busy reservation can now wait on its own route. After the claim, Studio still requires a receipt lookup and never resends automatically. The [host checks](../assess/evidence/host-20261215T061003208147Z/cargo.txt) used real SQLite locks and an injected actor clock. Five retries waited 304, 423, 1,450, 2,069 and 3,545 ms. An independent calculation reproduced all five offsets. A sixth failed reservation stopped the route. An exact operator retry restored order. A clock rollback and the ten-minute cutoff both stopped calls. The original command remained committed and its hold stayed visible after the trace rolled over.

Chromium showed the [scheduled local retry](../assess/evidence/ui-20261215T061017749333Z/local-delay.png) with zero effect attempts. The [release worker](../assess/evidence/ui-20261215T061017749333Z/report.json) retained the 301 ms delay through pause and restart. A database reader observed one delivery with no request to wake Studio. In the [separate interruption](../assess/evidence/ui-20261215T061017749333Z/local-hold.png), a failed receipt write inside a transaction still required an explicit retry.

**Questions.** What changes when the local feed runs under the same sustained load as the journal benchmark?

**Risks.** The [unsubscribed workload](../assess/evidence/host-20261215T061003208147Z/report.json) measured 9.502 ms p95, 13.238 ms maximum to commit. The earlier 1,287 ms SQLite write remains unexplained. Waiting routes preserve every position. There is no automatic skip or reset for an expired position. This is a local recipient. No new service was installed and the existing Studio worker stayed running. No device or audible test was performed.

**Annotations.** All four new [retry criteria](../assess/assessments/2026-12-15-06-12-28-949-1dafbad.md) and six previous delivery criteria passed. I checked all 35 Chromium views and compared the 42 native screens to the previous build. Both [100-cue runs](../assess/evidence/native-20261215T061037264078Z/report.json) passed with the same three prepared effect references, 600 matching selections, a muted master and no wired devices. The Mac signature passed. The iPad build was compile-only.

## 2026-12-15 · Measure the path from submission to a local recipient receipt

**Subject.** How often does the local recipient actually record a change, and how long does the actor wait for that record?

**Claims.** The [same release-mode driver](../studio/src/tests.rs) ran two separate workloads of 10,000 edits on 100 thermostat actors in four lanes. [Without the subscriber](../assess/evidence/host-20261215T061932608213Z/timing.json), the 95th percentile from submission to actor commit was 9.751 ms. [With the subscriber](../assess/evidence/host-20261215T061932608213Z/paired.json), it was 9.091 ms. Confirmation at the sender took 11.616 ms p95, 17.2015 ms maximum. Delivery sustained 851.5 changes per second in this batch test. The individual runs vary. These data do not show that subscribing speeds up commits.

After reopening, all 10,000 actor states in the event history matched an independently reduced fixture, with one actor change per ordinal and one acknowledgement per operation. All 1,000 commands repeated on admission and again after delivery kept their receipts. In [a different scheduling test](../assess/evidence/host-20261215T061932608213Z/paused-route.json), one route waited for its 269 ms retry. With the reservation released and the test clock one millisecond short of that deadline, the other 100 routes finished 200 changes. The second scope reused the held actor and operation identities. All 202 receipts matched in the end.

**Questions.** Can moving the SQLite checkpoint off the actor's write path reduce rare delays while retaining full synchronous durability and bounding disk use when a reader holds a snapshot?

**Risks.** Control timing excludes the browser, wire and sound hardware. The deadline for actor commit does not imply one for physical output. In a [separate isolated writer run](../assess/evidence/host-20261215T061932608213Z/writer.json), call 7,854 took 189.204 ms. A passive checkpoint copied all 1,000 frames in 189.049 ms of wall time and 1.718 ms of thread CPU time. That proves a checkpoint coincided with this wait. The earlier [1,287.216 ms call](../assess/evidence/host-20261215T052644334686Z/timing.json) lacks that instrumentation. It occurred in the third step of interactive command e3f7184d. All eight batch receipt reads spanned it. Five commands had committed before that call started. This does not explain why the call took so long.

**Annotations.** Source 95dc3df, [five new criteria](../assess/assessments/2026-12-15-06-22-24-788-13d6e9f.md), [report](../assess/evidence/host-20261215T061932608213Z/report.json) and [reproduction](R0.md#measure-a-local-recipient-under-the-same-control-workload). I reviewed 35 Chromium images and compared the 42 Mac screens to the previous build. The 200 local cues matched 600 effect selections with a muted master. The Mac bundle signature passed. The unsigned iPad app remains compile-only. I left the healthy Studio process on its earlier build. No device install, live audio, push or deployment occurred.

## 2026-12-15 · Keep SQLite’s default checkpoint behavior

**Subject.** Should Studio move passive checkpoint work off the foreground writer?

**Claims.** In [four runs](../assess/evidence/host-20261215T063238396429Z/report.json) on b650b46, each store committed 2,048 identical thermostat commands through 10,240 transactions with full synchronous durability. I verified the entire ID and state hash sequence independently. A separate connection copied during 78 foreground intervals per run. After changing the test to notify at 1,000-frame crossings, it issued 178 calls per run. Notifying on each commit above the threshold had produced 3,417 and 3,707 calls in the initial trial. Times include waiting and retrying at a full queue.

| Run | Method | 95th percentile | 99th percentile | Longest edit | Pauses |
|---|---|---:|---:|---:|---:|
| 1 | SQLite default | 1.634 ms | 4.494 ms | 4.922 ms | 0 |
| 2 | Separate | 0.920 ms | 5.145 ms | 10.864 ms | 44 |
| 3 | Separate | 0.900 ms | 5.149 ms | 6.833 ms | 44 |
| 4 | SQLite default | 1.771 ms | 4.799 ms | 5.865 ms | 0 |

Both separate runs had lower p95 values, higher p99 values and longer maxima. Keep the experiment test-only. [A real read transaction](../assess/evidence/host-20261215T063238396429Z/checkpoint-reader.json) locked revision zero. After 48 edits, the journal held 2,020 frames. Sixteen refusals left it at 8,322,432 bytes. After the reader released, the retry committed at revision 49 and the log reset to 43 frames. [A killed child](../assess/evidence/host-20261215T063238396429Z/checkpoint-kill.json) left zero edits in the main file. Recovery with the log returned all 48 original receipts. No duplicate retry changed position. The next request committed once. The first fixture had also left its schema in the log. Flushing only the empty schema before pinning the reader provided the necessary baseline.

**Questions.** How should each subscribed actor reserve space while its local recipient waits? What accounts for long calls outside the checkpoint path?

**Risks.** The [writer profile](../assess/evidence/host-20261215T063238396429Z/writer.json) recorded a 241.156 ms transaction with 0.170 ms thread CPU and no checkpoint at row 2,986. A different, older trace recorded a 189.049 ms checkpoint. Neither explains the earlier 1,287 ms delay. In the [paired run](../assess/evidence/host-20261215T063238396429Z/paired.json) p95 to commit was 11.250 ms and p95 to confirmation was 15.773 ms. There were 43 commits and 61 confirmations over 150 ms. The longest confirmation took 635.658 ms. The journal alone reached 9.731 ms p95 with none over 150 ms. Separate runs cannot identify the cause of the difference. Process interruption and one writer do not establish power-loss safety or a general journal limit.

**Annotations.** [Assessment](../assess/assessments/2026-12-15-06-35-48-727-690ba80.md) recorded four of four checkpoint criteria. All 40 release-mode Rust tests and 20 Python checks passed. I checked [35 browser views](../assess/evidence/ui-20261215T063319575545Z/report.json), [42 unchanged Mac screens](../assess/evidence/native-20261215T063339570504Z/report.json), both signed 100-cue sequences, 600 effect selections and the muted program. The iPad target was compiled only. B2–B5 and both human checks remain open. See [the fixture](R0.md#compare-sqlite-checkpoints-without-changing-the-running-server). The existing Studio process stayed up.

## 2026-12-15 · Hold a queue slot until Studio verifies local delivery

**Subject.** Can an actor with a stalled local recipient keep producing work beyond its own allowance?

**Claims.** On c8cf541 the [four initial regression tests](../studio/src/quota_checks.rs) accepted work above count and byte ceilings or emitted a larger notice than the allowance. On ec63795, the admission transaction counts pending commands, queued notices and uncertain results once per workspace and actor. Confirmed history stays readable. I kept the existing lane ceilings. An outstanding subscribed command reserves its own UTF-8 bytes plus 1 KiB. A committed notice uses its actual encoded size. When an affected field name measured 16,384 bytes, a 230-byte whole-state marker preserved the invalidation without copying any value. The command, actor revision and replay still matched.

[Five host tests](../assess/evidence/host-20261215T064846849104Z/cargo.txt) exercised 1,000, 1,016 and 1,024 positions, the exact three byte ceilings, a one-byte overflow, a snapshot at revision 1,000, process restart, an eligible sibling actor and a second workspace reusing both actor and operation ID. The initial fault injector intercepted replies for unrelated actors. I restricted it to one actor and required both unrelated routes to confirm. In BANDPLAN, a correctly typed cue for the published slot advanced once with 1,000 edits waiting on a dependency. Repeating the cue returned the original receipt. Malformed and stale cues could not move the sequence.

[Chromium](../assess/evidence/ui-20261215T064930181243Z/queue-full.png) showed the first committed receipt as unconfirmed while the other 999 changes waited. At 242,575 bytes the count limit applied. Applying another edit returned HTTP 429 with its operation ID, no new event and no new work. The [375-pixel view](../assess/evidence/ui-20261215T064930181243Z/queue-narrow.png) exposed the hold without clipping the receipt ID. After restart Studio recognized the first receipt, accepted the exact refused command and [cleared the queue](../assess/evidence/ui-20261215T064930181243Z/queue-resumed.png). I recomputed all 1,001 field changes, operation IDs, checksums and receipt fingerprints from [the raw delivery records](../assess/evidence/ui-20261215T064930181243Z/queue.json).

**Questions.** How should the next Brunch rehearsal distinguish the guitar settings and singer cues for two occurrences of the same song?

**Risks.** Pending capacity and retained history consume different storage. This gate does not compact the journal. The current [paired test](../assess/evidence/host-20261215T064846849104Z/report.json) confirmed 10,000 changes. Commit measured 10.477 ms p95 with 41 over 150 ms. Confirmation measured 14.156 ms p95 with 58 over 150 ms and a 619.516 ms maximum. The unpaired run also had 34 slow commits. The underlying delay remains unresolved. I kept SQLite’s standard checkpoint settings. The live Studio worker kept its older version. The separate release harness disabled debug stripping because the local Rust stripping tool could not load its LLVM library.

**Annotations.** [Assessment](../assess/assessments/2026-12-15-06-51-55-876-8d3712e.md) includes six of six backlog cases. All 45 Rust and 20 Python checks passed. I reviewed [38 editor images](../assess/evidence/ui-20261215T064930181243Z/report.json) and [42 unchanged Mac images](../assess/evidence/native-20261215T064953051245Z/report.json), validated both signed 100-cue sequences and checked all 600 effect selections. The iPad build remains compile-only. No live audio or wired result was inferred. [Operator guide](R0.md#how-a-stalled-local-recipient-uses-its-actors-capacity).

## 2026-12-15 · Preparing two performances of Sea Glass

**Subject.** Can a guitarist and a singer prepare different cues for each performance of one chart and still see the right ones offline?

**Claims.** On 36b9d8f the [seven new checks](../assess/rubrics/performer-notes.json) passed. The Brunch editor replaces the selected role at the selected layer. A show default of fret 3 resolves to 0 for Sea Glass. Clearing the copy’s capo restored 3, leaving Drop D and the nylon acoustic intact. Undo restored no capo. The [review](../assess/evidence/ui-20261215T070430891267Z/notes-review.png) and [editor](../assess/evidence/ui-20261215T070430891267Z/notes-editor.png) use the normal prediction and Apply path. The original and copy share a chart pin and have separate occurrence IDs. The copy starts after four bars. The original starts after two. A subsequent draft tuning change did not reach the [offline guitar view](../assess/evidence/ui-20261215T070430891267Z/notes-guitar.png) or the [singer preview](../assess/evidence/ui-20261215T070430891267Z/notes-vocal.png).

The [browser export](../assess/evidence/ui-20261215T070430891267Z/notes-show.json) at revision 9 and the Mac input were byte-identical. Independently checked the Ed25519 signature and SHA-256 with Node. In silent practice, SwiftUI rendered the [copy](../assess/evidence/native-20261215T070455584553Z/notes/singer.png) and [original](../assess/evidence/native-20261215T070455584553Z/notes/original.png) with the correct entrances. The [guitar](../assess/evidence/native-20261215T070455584553Z/notes/guitar.png) and [mixer](../assess/evidence/native-20261215T070455584553Z/notes/mixer.png) omitted singer cues. Verified 18 deliberately malformed signed documents were refused on Mac and seven in Chromium. Both accepted the new format with a valid mixer scene. The old no-notes state digests match the previous release binary at revisions 0, 2 and 4. All 42 previous Mac screen images matched byte for byte.

**Questions.** How can an editor compare a loaded set with a later publication by occurrence ID before deliberately changing the loaded version?

**Risks.** Notes are synthetic and stage-facing. Both parts share a signed file. Role selection filters the view and provides no access control. Private notes require separate protected delivery. The instrument list and text limits are fixture choices documented in [R0](R0.md#performer-notes). No wired result, live audio, iPad execution or human rating is inferred. The running Studio process was left untouched.

**Annotations.** [Assessment](../assess/assessments/2026-12-15-07-07-11-460-10be164.md) on 10be164. [Host](../assess/evidence/host-20261215T070353355855Z/report.json), [browser](../assess/evidence/ui-20261215T070430891267Z/report.json) and [native](../assess/evidence/native-20261215T070455584553Z/report.json) evidence all identify 36b9d8f. The suite ran with the release strip override and the verifier’s process-local Xcode selection. The system command line tools alone could not load the SwiftUI macro during the initial isolated compile. All 48 Rust tests and 20 proof-side Python tests passed. The 10,000-command test had p95 commit 9.686 ms and max 20.272 ms. The previous rare long delay remains unexplained. No checkpoint policy changed.

## 2026-12-15 · Load a replacement set only after review

**Subject.** How does the operator change one signed Brunch set without changing another occurrence or interrupting the active rehearsal?

**Claims.** On 682ee30 the [six revision tests](../assess/rubrics/revision.json) passed. After the initial load, Studio signs a separate proposal. It keeps serving the loaded document and its committed cue to readers. The [review](../assess/evidence/ui-20261215T072016260133Z/revision-review.png) compares old and proposed sets by slot ID. Removing Cedar Street and adding another Cedar Street produced one orphan and one addition. The two copies of Sea Glass share a chart pin and keep independent settings. The preview identified the changed chart, slot order, tempo, notes, guitar effect and effective scene. Cancelling and then losing a race to another publication kept revision 5 active. [Offline comparison](../assess/evidence/ui-20261215T072016260133Z/revision-offline.png) was read only. A corrupt proposal left the loaded set usable. Both the armed and live simulations held revision 5. Explicit maintenance approval selected revision 17. The old preview could not cue it. A new selection brought the moved occurrence up at 108 BPM and [no capo](../assess/evidence/ui-20261215T072016260133Z/revision-applied.png).

The [native comparison](../assess/evidence/native-20261215T072241360979Z/revision/review.png) reads both browser exports offline using the same publisher. It follows the selected slot by ID. If that ID disappears, the [removal warning](../assess/evidence/native-20261215T072241360979Z/revision/orphan.png) precedes a required manual choice. The [native trace](../assess/evidence/native-20261215T072241360979Z/revision/review.json) records nine refusals. Independent Ed25519 and SHA-256 checks matched original, held and incoming documents and all six chart fingerprints. On both 100-transition loopback runs, the old show was still active at sequence 107 after publishing a candidate. The approved replacement had no active cue at sequence 107. The three readers did not silently adopt it.

**Questions.** Can command timing distinguish time spent actively executing a SQLite commit from time its thread was waiting on this Mac?

**Risks.** The [10,000-operation run](../assess/evidence/host-20261215T071939543830Z/timing.json) met the outcome p95 budget at 9.501 ms but reached 662.864 ms. One commit interval of 658.240 ms overlapped all seven slow outcomes and eight slow receipts. This trace cannot identify a cause. No change to SQLite defaults. Two disconnected GET clients in the disposable web run closed before their responses were written. The editor completed every assertion and verified its signed output. The existing Studio process remains running on its prior backend. Native practice compares supplied local files, so it cannot discover a newer file while disconnected. The controller remains a silent local simulation. No wired timing, hardware, iPad execution or human assessment is inferred.

**Annotations.** [Assessment](../assess/assessments/2026-12-15-07-24-47-576-1686c56.md), [host](../assess/evidence/host-20261215T071939543830Z/report.json), [browser](../assess/evidence/ui-20261215T072016260133Z/report.json) and [Mac rerun](../assess/evidence/native-20261215T072241360979Z/report.json). The [first Mac attempt](../assess/evidence/native-20261215T072044677812Z/review.log) stopped on Vision error 13 while checking the recorder. The same binary passed all 42 original screen checks in a new folder. The full rerun on unchanged source passed, with identical images for those checks plus the five performer screens and four revision screens. Only four practice screens changed relative to the previous build. The [operator steps](R0.md#review-a-replacement-set) document the new commands and backward compatibility.

## 2026-12-15 · Writer CPU and automatic checkpoints during the mixed load

**Subject.** Can we tell whether the writer used CPU and whether SQLite copied pages in the very commit that held up a batch, while preserving the journal policy?

**Claims.** The [mixed-load collector](../assess/mixed_writer.py) joined all 10,000 admission commits and 40,000 actor commits to the original trace. An independent Node read matched every operation ID, phase, timer boundary, frame count and duration statistic. The [full run](../assess/evidence/host-20261215T073232685254Z/report.json) recorded 454 commits with copied frames and 49,546 without. Elapsed p95 was 4.784 ms and 0.102 ms respectively. At command 8,281, step 1, the longest delivery commit took 19.294 ms and used 3.070 ms of thread CPU. All 1,004 frames were copied by return. The [calibration](../assess/evidence/host-20261215T073232685254Z/mixed-controls.json) measured 35.129 ms elapsed and 0.104 ms CPU on the sleep commit, then 25.047 ms and 25.041 ms on the CPU commit.

**Questions.** A later long pause could now be matched to the writer clocks and counters in that run. Can a synthetic gig schedule preserve a venue’s local start and correct elapsed duration through a clock change without altering the pinned set?

**Risks.** SQLite 3.54.0 on this Mac supports NOOP. The test refuses to sample older runtimes below 3.51. The 50,000 frame observations used 71.122 ms in total after the commit calls. That overhead contributes to end-to-end timing. The observer keeps the default hook and full synchronization. It cannot identify the precise time spent copying, distinguish storage delay from descheduling, or explain the earlier 658.240 ms stall. The 10,000-command run yielded 8.573 ms p95 to actor commit and 9.683 ms p95 to receipt. None exceeded 150 ms. This describes synthetic controls only. Studio on 31908 remains on its earlier backend.

**Annotations.** [Rubric](../assess/rubrics/mixed-writer.json), [readings](../assess/evidence/host-20261215T073232685254Z/mixed-writer.json), [method](R0.md#check-a-mixed-load-commit-against-the-writer-clock), [browser](../assess/evidence/ui-20261215T073308116710Z/report.json), [native](../assess/evidence/native-20261215T073339711030Z/report.json) and [assessment](../assess/assessments/2026-12-15-07-35-48-347-4611195.md). On source fce329a, 51 Rust tests and 24 Python tests passed. The Mac app signature verified. I inspected 46 editor screenshots and checked the four changed images among 53 native-run screenshots against the previous proof. The first compile needed a mutable test connection. I corrected it and checked the hook registration result. The archived cargo output retains the runner’s original whitespace to preserve the digest. There are 193 software passes. Four wired checks and two human ratings remain open. iPad compilation was unsigned and unexecuted.

## 2026-12-15 · Venue time and actual performance times

**Subject.** Can the operator schedule a local gig across a clock change and keep the recorded performance and current song intact?

**Claims.** [Six criteria](../assess/rubrics/gig.json) passed on cfcced2. The [Gig tab](../assess/evidence/ui-20261215T074748866917Z/gig-spring.png) uses the existing actor scene, inspector and command review. The new Brunch actor resolves a stable venue ID against its original zone, derives end or elapsed minutes, and keeps observed times independent. From a browser in Tokyo, the New York spring gap refused 02:30. The first 01:30 to the second 01:20 in November took [50 minutes](../assess/evidence/ui-20261215T074748866917Z/gig-fold.png). Moving to Kathmandu preserved both observed instants. A competing save won at revision 7. The rejected change could not overwrite it. The [overnight edit](../assess/evidence/ui-20261215T074748866917Z/gig-narrow.png) after restart ended on the next day. Replay of revision 8 restored the state digest with zero external effects.

An independent Node check verified both Ed25519 signatures, all three SHA-256 digests, the exact UTC instants and durations, and the same song at sequence 1. The [saved documents](../assess/evidence/ui-20261215T074748866917Z/gig.json) exclude venue names, contacts and schedule data. In a separate [cross-check](../assess/evidence/gig-zones-cfcced2/audit.py) the actual JavaScript resolver and Python zoneinfo agreed on 14,394 local times across the four venues in 2026–28. This included 108 invalid times and 108 repeated times. The [result](../assess/evidence/gig-zones-cfcced2/result.txt) covers the sampled dates and offsets.

**Questions.** How can the operator maintain a venue and main contact by stable ID while retaining only an authorized historical snapshot and keeping contact details out of stage files?

**Risks.** These four fixture venues have unknown contacts. They support no real personal data entry. Scheduling requires the local backend. The older running Studio on 31908 remains untouched. Display uses the browser’s current zone data, while journal replay only uses recorded integer instants. The inspector works at minute resolution. I moved the narrow footer below the form after it covered the start field. The [new mixed run](../assess/evidence/host-20261215T074707683891Z/report.json) met the 150 ms p95 criterion at 9.826 ms to outcome and 13.797 ms to receipt. Twenty outcomes and 40 receipts exceeded 150 ms. The longest commit took 866.761 ms, of which 0.120 ms was writer CPU. It copied no frames. All five long transactions are in the [raw readings](../assess/evidence/host-20261215T074707683891Z/mixed-writer.json). The cause remains unknown. No durability settings changed.

**Annotations.** [Operator instructions](R0.md#schedule-brunch-in-the-venues-time-zone), [editor run](../assess/evidence/ui-20261215T074748866917Z/report.json), [native run](../assess/evidence/native-20261215T074819127767Z/report.json) and [assessment](../assess/assessments/2026-12-15-07-50-28-576-be55f15.md). The three new Rust tests first failed on the absent actor. The complete Studio suite passed 54 tests after implementation. The proof Python suite passed 24 tests. I inspected 50 Studio screenshots and compared the 53 native-run screenshots with the previous build, including the four changed views. The app signature verified. The iPad target compiled unsigned. The assessment has 199 local passes. B2 through B5 still require equipment and two performer ratings remain open.

## 2026-12-15 · Owner review of a synthetic venue contact

**Subject.** Can the person who prepares Brunch keep an approved copy of the venue details while changing the live contact and leaving the stage untouched?

**Claims.** All [seven directory criteria](../assess/rubrics/directory.json) passed on e51ba20. The [People inspector](../assess/evidence/ui-20261215T080355285301Z/directory-people.png) distinguishes two synthetic people who share a name. The actor accepts standard and custom roles. Neither Manager nor Owner grants access. An ordinary launch denied a directory read and replay. Removing retention permission before dispatch rejected a queued copy. The actor still reconstructed an earlier approved copy after the change of permission.

In the [browser record](../assess/evidence/ui-20261215T080355285301Z/directory.json) the owner saved a copy from r4 at r5, changed the original person's roles at r6, selected the other person at r7 and cleared the reference at r8. The [copy after restart](../assess/evidence/ui-20261215T080355285301Z/directory-history.png) retained the original details. Independent checks verified eight state hashes, eight local notices, both Ed25519 signatures, the manifest and unchanged signed cue. I moved the retention notice to the top of the [review](../assess/evidence/ui-20261215T080355285301Z/directory-review.png) because its last line could fall below the scroll area.

**Questions.** How should several stable mixer lines stay bound to one player through a simulated reconnect without including their private directory record in a show?

**Risks.** This fixture uses a fixed synthetic catalog with three identities and four venue profiles. The launch grant applies to all clients on the local service. It does not establish a person's identity. The journal and pending retry store are unsuitable for real personal data. The old loopback service remains unchanged. There was no physical rehearsal. The [load run](../assess/evidence/host-20261215T080309804049Z/report.json) recorded p95 of 14.820 ms to outcome and 17.342 ms to receipt. Of 10,000 commands, 27 outcomes and 40 receipts exceeded 150 ms. Of 50,000 measured commits, five exceeded 150 ms. Four copied frames and one copied none. The longest commit, operation 6,350 at step 3, took 537.143 ms with 1.132 ms writer CPU and 1,004 copied frames. The readings do not establish causation. FULL synchronization and the checkpoint threshold remain unchanged.

**Annotations.** [Operator instructions](R0.md#review-synthetic-venue-contacts), [Studio](../assess/evidence/ui-20261215T080355285301Z/report.json), [native](../assess/evidence/native-20261215T080429048968Z/report.json), [scorecard](../assess/assessments/2026-12-15-08-07-25-523-6cca755.md). The Python proof suite passed 24 tests. The Rust suite passed 58. The three reports matched their source and all 250 artifacts. I inspected the 54 browser screenshots and compared the 53 native-run screenshots with the previous run, including the four changed views. The Mac signature verified. The iPad target compiled unsigned. The scorecard records 206 software passes, four unmeasured physical checks and two pending ratings.

## 2026-12-15 · Performers and mixer inputs

**Subject.** Can a local owner map a single performer to two inputs and distinguish losing both signals from losing only one?

**Claims.** All [seven assignment checks](../assess/rubrics/assignments.json) passed on 4260ac6. The [input inspector](../assess/evidence/ui-20261215T082238282784Z/input-narrow.png) binds one of the two stable Brunch lines to a saved performer, a compatible role and a channel or adjacent pair. The private assignment keeps its ID across edits. Removing it and creating a replacement changes the assignment ID and preserves the strip ID. The actor refused a [stereo collision](../assess/evidence/ui-20261215T082238282784Z/input-conflict.png), role removal while in use, a competing edit and a queued change after owner access ended. It replayed accepted assignments without sending another notification.

The separate [signed plans](../assess/evidence/ui-20261215T082238282784Z/inputs.json) carry a set manifest, set and gig revisions, epoch, format and two allowlisted lines. Neither person IDs nor contact fields travel with them. The browser refused stale plans and mismatched readings. With [both lines on A](../assess/evidence/ui-20261215T082238282784Z/input-loss.png), losing A silenced both outputs. With the vocal on B, losing A left both channels at 5/32 full scale. On [reconnect](../assess/evidence/ui-20261215T082238282784Z/input-rejoin.png) the left and right channels returned to 6/32 and 7/32. The Swift helper used generated inputs, authenticated in-memory packets and separate left and right instances of the existing renderer. It opened no audio hardware. The worker kept the same active set, stage sequence and cue.

**Questions.** How should a shared song's title, original artist, key, year, source and notes change together while preserving an older show and its separate occurrence overrides?

**Risks.** The synthetic plan supports guitar and vocal, two simulated devices and a dry chain. This is an independent soundcheck. It cannot reconfigure the loaded player. The matching software uses one simulated playout clock. It measures neither clock drift nor physical audio quality. The [load test](../assess/evidence/host-20261215T082203025957Z/report.json) measured 8.464 ms p95 to outcome and 9.539 ms to receipt. The longest of 50,000 commits took 25.020 ms. No receipt exceeded 150 ms this time. Previous runs did have longer waits. The cause remains unknown and the database policy is unchanged.

**Annotations.** [Operator guide](R0.md#check-performer-inputs-without-a-rig), [browser](../assess/evidence/ui-20261215T082238282784Z/report.json), [native](../assess/evidence/native-20261215T082314336838Z/report.json), [signal trace](../assess/evidence/native-20261215T082314336838Z/inputs.ndjson) and [assessment](../assess/assessments/2026-12-15-08-25-32-855-bc63fba.md). The first browser test relied on list order when the two names matched. It now selects by ID. Independent verification checked four Ed25519 signatures and the full routing schema. A first text search matched the source label Microphone. The field check confirmed that no phone key was present. A second calculation checked all 3,072 output samples and found a maximum absolute error of 2.453 × 10⁻⁸ full scale. The native receiver refused 18 signed invalid plans, a wrong signature and a stale revision. I checked the 257 raw report artifacts, 58 browser images and four changed images among 53 native-run screenshots. The Mac app signature verified. The iPad app compiled unsigned. The 61 Rust tests and 24 Python proof tests passed. The scorecard records 213 software passes, four open physical checks and two pending ratings.

## 2026-12-15 · Shared song revisions

**Subject.** Can an editor update both copies of a chart and preserve separate occurrence settings, private Studio notes and the loaded show?

**Claims.** The [six song checks](../assess/rubrics/metadata.json) passed on 91cc98c. The editor reviews the title, original artist, key, chart tempo, year, copyright, provenance and notes. Omission leaves a field alone. Clearing an optional field removes it. The set revision and the chart revision must both match. Undo advances the chart revision. The [review](../assess/evidence/ui-20261215T083706586944Z/metadata-review.png) shows 108 BPM for the edited song and 92 for the other copy. The guitar values remain 15% and 50%. The signed show at 96 BPM, its active cue and the signed input plan stayed identical through the competing save, proposal and restart. The [Swift reader](../assess/evidence/native-20261215T083745623978Z/metadata.ndjson) authenticated the documents and reported the same per-slot changes. It rejected ten invalid signed metadata records and a conflicting pin.

**Questions.** How should the editor distinguish a shared refrain from a separate copy while preserving punctuation and stable lyric anchors?

**Risks.** This is a local synthetic set editor. Anyone with access to the editor journal can read its Studio notes. The stage files omit those notes. For changes with note text, a failed request leaves the browser only enough information to check for a receipt. The operator must review the edit again if the request never reached the worker. An edit to the key does not transpose chords. The chart still has a single flat word list. The iPad build was unsigned. Physical behavior and both ratings remain unmeasured.

**Annotations.** [Operator guide](R0.md#edit-a-shared-song), [host](../assess/evidence/host-20261215T083631326289Z/report.json), [Chromium](../assess/evidence/ui-20261215T083706586944Z/report.json), [native run](../assess/evidence/native-20261215T083745623978Z/report.json) and [assessment](../assess/assessments/2026-12-15-08-40-17-914-013b2c4.md). I corrected the lost-response test to resume on the open chart, use distinct interception callbacks and wait for the exact status. The final run passed 64 Rust tests and 24 proof Python tests. I verified 263 report artifacts, checked 62 browser images and inspected four changed images out of 53 from the native run. The Mac app signature verified. All 10,000 local receipts arrived within 150 ms in this run. The 95th percentile was 9.679 ms. Earlier longer delays remain unexplained. The scorecard records 219 software passes and six open criteria.

## 2026-12-15 · Ordered sections in a signed chart

**Subject.** Can the band play a repeated chorus twice, then sing a changed last line, without moving a chord or replacing the current show by accident?

**Claims.** All [seven section criteria](../assess/rubrics/sections.json) passed on 292dc9f. The [section inspector](../assess/evidence/ui-20261215T085527617387Z/sections-scene.png) preserved the original word IDs through conversion, insertion and reordering. Removing the target of G blocked publication until an editor chose the word “at”. The two shared choruses changed to “Bright,  come home!” and the copy kept “Light,  come home!”. The [offline review](../assess/evidence/ui-20261215T085527617387Z/sections-review.png) left the older cue alone until explicit loading. The [guitarist](../assess/evidence/native-20261215T085621427723Z/sections/guitar.png) saw G and the Dm cue at bar 3 beat 2. The [singer](../assess/evidence/native-20261215T085621427723Z/sections/vocal.png) saw the cue label without the guitar markings. The browser rejected nine malformed signed variants and [Swift](../assess/evidence/native-20261215T085621427723Z/sections.ndjson) rejected twelve.

**Questions.** How should a private note, a shared cue and a chord offset follow a line through a copy or deletion? What should a player see in the chord summary after a key change?

**Risks.** An early Mac view cut off the final chorus. Tighter vertical spacing kept it visible in both saved Mac frames. A [small screen](../assess/evidence/ui-20261215T085527617387Z/sections-last.png) still needs scrolling. Synthetic charts do not establish readability on stage. The iPad target only compiled unsigned. The current implementation supports attached chords and timed cues. General annotations, word offsets and a derived chord summary remain open. Eleven of 10,000 local receipts took over 150 ms. The 95th percentile was 9.915 ms and the longest took 757.267 ms. Two slow commits copied journal frames. Earlier delays occurred without copying, so the cause is unresolved. The journal settings are unchanged.

**Annotations.** [Operator guide](R0.md#arrange-a-song-for-rehearsal), [host](../assess/evidence/host-20261215T085451163595Z/report.json), [browser](../assess/evidence/ui-20261215T085527617387Z/report.json), [native](../assess/evidence/native-20261215T085621427723Z/report.json) and [assessment](../assess/assessments/2026-12-15-09-00-19-696-37a4cd0.md). All 67 Rust tests and 24 proof Python tests passed. I verified the report digests for 278 artifacts, inspected the 69 browser images and all six changed images among 55 native captures and verified the Mac app signature. The assessment records 226 local software passes, four unmeasured wired checks and two open human ratings.

## 2026-12-15 · Studio notes and cues on chart targets

**Subject.** Can the editor attach a cue to one word, copy a chorus, and repair one attachment without changing the stage file?

**Claims.** The [five annotation checks](../assess/rubrics/annotations.json) passed on 4f62712. The actor stores each annotation on the draft, outside the public chart. The set revision serializes edits and the chart revision checks the target. The [editor](../assess/evidence/ui-20261215T090947802731Z/annotations-editor.png) offers six targets. A field remains available even if the editor clears its value. A shared repeat preserves the original record. The section copier maps old IDs to new ones so an [independent copy](../assess/evidence/ui-20261215T090947802731Z/annotations-copy.png) receives its own note. Removing a target leaves an unresolved record and blocks publication. [Explicit repair](../assess/evidence/ui-20261215T090947802731Z/annotations-review.png) retains the annotation ID. Cancel, undo, restart and replay passed. The browser recovered the lost reply by receipt without storing the cue text or issuing a second write.

**Questions.** Which cues belong on a shared stage chart? How should the summary list chords with the chart key and optional word offsets?

**Risks.** This protects the stage exports. A local editor with access to the Studio journal can read the annotations. They support Studio scope only. Role-specific delivery needs separate access checks. The chart, its fields, sections, parts, lines and words are covered. Gig, set and occurrence targets remain open. The existing service on 31908 predates the new controls. The iPad target compiled unsigned. Four wired tests and two ratings remain open.

**Annotations.** [Guide](R0.md#keep-a-cue-in-studio), [host](../assess/evidence/host-20261215T090903741217Z/report.json), [Chromium](../assess/evidence/ui-20261215T090947802731Z/report.json), [native](../assess/evidence/native-20261215T091037680557Z/report.json) and [assessment](../assess/assessments/2026-12-15-09-13-00-796-c066815.md). The first browser probe expected lyrics in the mixer. I corrected it to select both performer views offline. All 70 Rust tests and 24 proof Python tests passed. I verified 283 report artifacts and the Mac signature. I inspected all 43 changed browser captures and the four changed native captures. The assessment has 231 software passes. For 10,000 local receipts the 95th percentile was 10.136 ms and maximum 12.431 ms. In a separate [paired test](../assess/evidence/host-20261215T090903741217Z/paired.json) the 95th percentile to acknowledgment was 12.533 ms and the maximum was 562.796 ms. All eight receipts above 150 ms came from one batch, actors 8 through 15 at input revision 14. The interval from admission to commit ranged from 548.772 to 559.920 ms. This places the delay before confirmation and does not identify its cause. Database settings are unchanged.

## 2026-12-15 · Place a chord over the sung character

**Subject.** Does the guitarist see each chord above its intended character, in playing order, when two linked verses lead into a different last verse?

**Claims.** All [seven chord checks](../assess/rubrics/chords.json) passed on 32afd6e. Studio derives the progression from the chart key, performed visits, word IDs and timed cues. The label stays in the chord table. Optional positions carry an identity and an offset in extended grapheme clusters. Inserting before a word keeps its ID. Shortening it past the chord fails. Removing the word requires explicit repair or removal. Copy and detach allocate new IDs. A repaired copy keeps its own ID. The [browser](../assess/evidence/ui-20261215T092547575532Z/chords-guitar.png) and [Mac](../assess/evidence/native-20261215T092647615426Z/chords/guitar.png) showed Am over the third character of “morning” twice, then F over the second character of “pier”. The [vocal view](../assess/evidence/native-20261215T092647615426Z/chords/vocal.png) kept the lyrics and three timing labels. Both readers rejected thirteen re-signed variants. A version 5 show requires at least one explicit chord position. The older formats still load.

**Questions.** Which published cues should be visible to everyone? How should a cue associated with one occurrence behave after that occurrence is removed from a draft?

**Risks.** One label per word is supported. The editor checks position, length and text safety, and leaves musical interpretation to the player. Changing a key label leaves chord names alone. The Rust consumer now locks unicode-segmentation 1.14.0. The public crate is unchanged. Different versions of Unicode could segment newly assigned characters differently. The native iPad target compiled unsigned. This does not measure readability, sound or wired behavior.

**Annotations.** [Guide](R0.md#place-a-chord-on-a-character), [host](../assess/evidence/host-20261215T092501421547Z/report.json), [browser](../assess/evidence/ui-20261215T092547575532Z/report.json), [native](../assess/evidence/native-20261215T092647615426Z/report.json), [assessment](../assess/assessments/2026-12-15-09-29-13-141-7e58733.md). The initial narrow summary clipped the last Dm and the desktop view needed scrolling to the last cue. Wrapping the summary and tightening section spacing fixed the fixture. I verified all 298 artifacts, the Mac app signature, 51 changed browser captures and 17 changed native captures. A connection reset occurred while sending a read-only state or replay response. The six chord, section and annotation browser checks ran again in a separate worker without a reset. All 73 Rust tests and 24 proof Python tests passed. The scorecard has 238 software passes, four unmeasured wired checks and two pending ratings. Of 10,000 local receipts none exceeded 150 ms. Of 10,000 [paired confirmations](../assess/evidence/host-20261215T092501421547Z/paired.json), 21 exceeded it. The longest took 652.487 ms. The first commit accounted for 14 slow cases, waiting for delivery for six and the receiver for one. The cause is unresolved.

## 2026-12-15 · Keep a Studio note on one set occurrence

**Subject.** Can two performances of Sea Glass carry different rehearsal notes while the running show stays pinned?

**Claims.** The [five new criteria](../assess/rubrics/set-annotations.json) passed on 3f45644. The set owns the new records and validates the expected revision. A [duplicate](../assess/evidence/ui-20261215T093814803088Z/set-notes-copy.png) gets an independent ID for each text note. Set notes stay on the set and cues stay on the original occurrence. Moving the copy changes the displayed position. Removing it [leaves its note unattached](../assess/evidence/ui-20261215T093814803088Z/set-notes-missing.png) and blocks publication. Undo restores the occurrence. [Repair](../assess/evidence/ui-20261215T093814803088Z/set-notes-repair.png) moved the same note ID to Cedar Street after a second removal. In the [editor fixture](../assess/evidence/ui-20261215T093814803088Z/set-notes.json) only the revision changed between the two signed shows. Both offline roles omitted Studio annotations. The browser recovered a lost reply at revision 4 without persisting the text. I separately aborted a submission before the server received it and raced two independent editors. The first case left revision 0. In the second case only the first writer committed.

**Questions.** How should the gig actor protect older notes in replay when a later ordinary launch opens the same journal? What explicit review should a cue require before a performer can receive it?

**Risks.** Local editors can read Studio notes. This fixture assumes one set per workspace, one shared limit of 128 annotations and no automatic promotion of a cue. The Mac [first attempt](../assess/evidence/native-20261215T093915882497Z/review.log) stopped in Vision with an e5rt error during text recognition. The [new run](../assess/evidence/native-20261215T094134712678Z/review.log) finished on the same commit and unchanged criteria. Its result does not establish the cause of the first failure. The unsigned iPad build did not run on a device. Four wired tests and two ratings remain open.

**Annotations.** [Guide](R0.md#keep-a-note-on-one-occurrence), [host](../assess/evidence/host-20261215T093732077870Z/report.json), [browser](../assess/evidence/ui-20261215T093814803088Z/report.json), [native](../assess/evidence/native-20261215T094134712678Z/report.json), [assessment](../assess/assessments/2026-12-15-09-44-39-479-1f25eda.md). All 243 software criteria, 76 Rust tests and 24 proof Python tests passed. I verified 303 evidence files, the ad hoc Mac app signature, 50 changed browser images and four changed native images. The first targeted browser check opened the previous release worker after I built only the debug binary. Rebuilding release exposed the new inspector. In the full run no single-store receipt or individual write exceeded 150 ms. Of 50,000 writes, 454 copied WAL pages. In the [paired run](../assess/evidence/host-20261215T093732077870Z/paired.json), four of 10,000 confirmations exceeded 150 ms for actors 96 through 99 at revision 24. Two waits occurred before the first commit and two during delivery queueing. The longest took 633.629 ms. I left the durability settings unchanged.

## 2026-12-15 · Keep a gig note out of ordinary sessions

**Subject.** Can an owner recover a removed gig annotation without exposing the text through replay or changing the playing song?

**Claims.** The [five criteria](../assess/rubrics/gig-annotations.json) passed on df984e5. A scheduled gig acquired a note, then a cue. The owner edited the original, undid that edit, removed the cue, reopened the gig, undid the removal and removed both records. A lost submission left revision 1, and a lost reply led to one committed change at revision 2. The [browser record](../assess/evidence/ui-20261215T095335271915Z/gig-notes.json) has nine revisions. The separate reader verified every digest, both signatures and the two offline views of Sea Glass. After removal, an ordinary session could read the set and active song. It received three denials for the gig, its earlier revision and an operation receipt. The worker also checks queued writes when it resumes. The schedule, assignments, controller and actual times stayed intact.

**Questions.** How can a performer receive a confidential note without putting it inside a show every role reads? What should the owner see when reviewing each recipient?

**Risks.** I kept an empty, protected annotation list after the last removal because earlier journal entries retain the text. Owner access applies to an entire local launch. The fixture uses generated examples and cannot authenticate individual musicians. Two browser connections closed while the server wrote read-only responses. All 48 checks passed and a separate run of nine related checks finished without a disconnect. The cause remains unknown. The unsigned iPad target compiled. Four wired tests and two human ratings remain open.

**Annotations.** [Operator steps](R0.md#keep-a-gig-note-for-the-owner), [host](../assess/evidence/host-20261215T095241509727Z/report.json), [browser](../assess/evidence/ui-20261215T095335271915Z/report.json), [native](../assess/evidence/native-20261215T095434401477Z/report.json) and [assessment](../assess/assessments/2026-12-15-09-58-02-026-33baf27.md). All 248 software criteria, 79 Rust tests and 24 proof Python tests passed. I verified 308 evidence files, the ad hoc Mac signature, 49 changed browser images and four changed Mac images. I corrected an invalid fixture role and made the interrupted-request test wait for the new reconciliation message. Of 50,000 writes, 454 copied WAL pages. No individual write or single-store confirmation took over 150 ms. The [paired run](../assess/evidence/host-20261215T095241509727Z/paired.json) had a 19.271 ms p95 and 26 of 10,000 confirmations over 150 ms. Nineteen slowed before the first commit and seven waited for delivery. The longest took 889.939 ms with 888.009 ms spent in the queue. Durability settings stayed unchanged.

## 2026-12-15 · Deliver a note to one approved profile

**Subject.** Can Vocal recover a private instruction on the first occurrence of Sea Glass while Guitar, another Vocal profile and the repeat get no plaintext?

**Claims.** All [six criteria](../assess/rubrics/sealed.json) passed on 58b174d. The operator approves a public file for one published manifest. Browser profiles create non-exportable signing keys and each player adds a decryption key. Studio pads one line to 256 bytes. It seals the line with RSA-OAEP and SHA-256 and binds the grant, role, occurrence, operation and expected revision in the label. The owner signs the header and encrypted payload with Ed25519. The [mail actor](../studio/src/sealed.rs) checks the grant at admission and dispatch, persists the encrypted letter and returns a publisher-signed receipt. An independently signed read covers the exact mailbox revision, role, occurrence and a fresh challenge. The [browser check](../assess/evidence/ui-20261215T101852543717Z/sealed.json) verified the original after reload offline. The same bytes opened only for the authorized key and original label. The approved singer received no message at the duplicate. A repeated write after a lost reply and restart returned the same receipt. Only one event and one confirmed delivery remained. An explicit switch to show revision 6 invalidated a reviewed send against revision 2.

**Questions.** How should an enrolled native player obtain its private messages while retaining the same publisher, show and occurrence checks? How should the operator replace a lost profile without silently forwarding previous messages?

**Risks.** Only the local browser path has this capability. Test profiles share a trusted loopback origin. A person who controls a profile can use it. The operator must check fingerprints. I chose a four-hour grant for this rehearsal. The offline reader uses its local clock and last verified ciphertext. It cannot observe a revocation until reconnect. Removal of authority does not erase copies. Use synthetic examples only. Older performer fields in the signed show are shared. The iPad target only compiled. Four physical checks and two ratings remain open.

**Annotations.** [Guide](R0.md#send-one-encrypted-note-to-a-paired-browser), [host](../assess/evidence/host-20261215T101755399936Z/report.json), [UI](../assess/evidence/ui-20261215T101852543717Z/report.json), [native](../assess/evidence/native-20261215T102006580146Z/report.json) and [assessment](../assess/assessments/2026-12-15-10-22-31-579-092b448.md). All 254 software checks, 82 Rust tests and 24 proof Python tests passed. I verified 316 evidence files, the Mac signature, 49 changed browser views and four changed Mac views. The first cancellation test exposed residual text until the dialog close event. Closing and Escape now clear it synchronously. The grant expiry test starts just before its deadline to exercise it independently of the shorter command lifetime. A reload test now explicitly reloads when a fragment is unchanged.

The journal-only run had 27 receipts over 150 ms, with p95 of 19.086 ms. Four individual writes exceeded 150 ms. Two copied log frames and two did not. The [paired trace](../assess/evidence/host-20261215T101755399936Z/paired.json) recorded 30 slow confirmations across five batches, p95 of 19.777 ms and a maximum of 981.067 ms. The longest gap between recorded marks spanned 961.936 ms between recipient commit and confirmation. The cause is unknown. Durability settings stayed unchanged.

## 2026-12-15 · Receive a private note on a Mac player

**Subject.** Can an approved player open a saved private instruction for the right occurrence after a restart, while another player continues using the browser?

**Claims.** All [six checks](../assess/rubrics/private-player.json) passed on 4ce0455. The operator can create a separate [paired app copy](R0.md#send-one-private-note-to-a-mac-player) using a public link generated by a disposable Studio. A fresh launch of that signed copy loaded the [expected occurrence](../assess/evidence/native-20261215T104910803639Z/player/singer.png). A separate Swift test process used the app's actual reader and SwiftUI views. The approved Vocal profile opened a note for the first Sea Glass, both [online](../assess/evidence/ui-20261215T104708051821Z/mail-live.png) and [after reopening offline](../assess/evidence/ui-20261215T104708051821Z/mail-offline.png). The [repeat](../assess/evidence/ui-20261215T104708051821Z/mail-repeat.png) was empty. Browser Guitar opened its own message. A deliberately lost reply and a retry on restart returned the same signed receipt. Two distinct messages produced two confirmed deliveries.

The operator compares the public profile fingerprints and loads an explicit approval. A three-field browser identity retains version 1. A fourth field selects the native format. The grant binds the format to the player. The owner signs the exact header and encrypted line. Version 2 encrypts the header digest with the 256 padded bytes using RSA-OAEP with SHA-256. The Swift reader checks the exact signed message, a fresh signed read challenge, pinned publisher, show, role, slot, revision, grant expiry and inner header digest. The profile and signed responses use a separate AES-GCM file with a random 256-bit unlock code held by the player. A denied identity clears the local saved messages. The [cross-client test](../assess/evidence/ui-20261215T104708051821Z/mail.json) covers missing approval, a second player with the same role, expiry, wrong unlock code, Mixer view, modified show, damaged file, changed publication, revocation and a later attempt to reopen the cleared copy.

**Questions.** How should an operator replace a lost player profile without forwarding prior notes? How can a stage operator prove identity on physical devices away from this Mac?

**Risks.** This is a loopback rehearsal with synthetic text and keys. The live server at port 31908 still runs its earlier build. An offline copy relies on the local clock and can be stale until reconnect. The signed set's original performer fields remain shared. The test exercised the reader with the real browser and rendered its actual SwiftUI views. It did not type the unlock code through a native window. The arm64 iPad build compiled unsigned. Four physical checks and the sound and readability ratings are still open.

**Annotations.** [Host](../assess/evidence/host-20261215T104632009619Z/report.json), [browser and cross-client](../assess/evidence/ui-20261215T104708051821Z/report.json), [native](../assess/evidence/native-20261215T104910803639Z/report.json), [assessment](../assess/assessments/2026-12-15-10-52-02-370-e32ed9d.md). I verified 327 file hashes and the Mac app signature, inspected 53 changed client images and 18 changed native suite images, and ran 83 Rust tests and 24 proof Python tests. The first format test failed on the old three-field parser. The initial screenshot run timed out during Vision work. An app-copy review then hit a compute initialization error. I moved the probe's recognition off the main thread and selected CPU for local test OCR, keeping the recognition criteria unchanged. One browser test client disconnected during a GET of a state or replay view. The adapter logged a broken pipe writing that response. All 55 browser checks completed.

Journal-only receipt p95 was 9.799 ms and no receipt exceeded 150 ms. With the separate local recipient, actor outcome p95 was 9.204 ms. Confirmation p95 was 11.878 ms and maximum 583.845 ms. All three confirmations over 150 ms spanned one 572.404 ms interval between submission and admission for actor 50 at input revision 14. The [recorded marks](../assess/evidence/host-20261215T104632009619Z/paired.json) locate the wait. Its cause remains unknown. I left durability unchanged.

## 2026-12-15 · Two paths in one handler

**Subject.** Can one published program keep executing the selected branch while a draft changes the comparison?

**Claims.** [Five numeric checks](../assess/rubrics/handler.json) passed on 60bd2e3. Both roots use the [same compiler and actor](../studio/src/logic.rs). The [Chromium test](../studio/handler_test.py) built both eight-node programs with nine connections from the actual palette. At input 10, a threshold of 10 selected Double in Brunch for 20, while 12 selected Increment in Thermostat for 11. [Editing the Brunch draft](../assess/evidence/ui-20261215T110932342363Z/logic-draft.png) gave 11 without changing the published 20. Cancel, removal of a condition wire, failed publication and undo preserved the old version. Manual port swaps, crossed paths, cycles, a missing endpoint, duplicate ports, disjoint guards and excess work have explicit checks at connection or publish. The browser focused the exact [failing Validate step](../assess/evidence/ui-20261215T110932342363Z/logic-fault.png) at input 51.

The actor traverses explicit input dependencies in order. It records immutable node IDs on each instruction, takes Yes before No in the static map and emits a runtime value on only one branch. A stack verifies the orientation and nesting at every Join. The unused path cannot overflow or fail validation. The draft, preview and commit share this compiler. Publishing does not reinterpret a queued run. Its expected actor revision must still match. Plain old edges and empty fields retain their old JSON representation. New test submissions cannot use the live queue. Old accepted operations still replay through the original reducer interface. The test endpoint can record a separate scoped assertion.

[The published run](../assess/evidence/ui-20261215T110932342363Z/logic.json) paused on input 9 at the target inbox. The browser reopened the same store after a real process restart. One Step committed 10 at actor revision 24, with one unconfirmed notice. Resume confirmed it. The original request retrieved one receipt. An altered body failed. A replay through that event reproduced the exact state hash with zero effects. A fresh draft assertion produced the same ordered steps without a new live turn. Thermostat kept its own program.

**Questions.** How can a Reduce node change an actor-owned field once while a draft test still shows the proposed change? Which timing interval accounts for repeated pauses in the local recipient test?

**Risks.** This is a numeric fixture on an isolated logic actor. It cannot change an actual thermostat or live set. Read State, Reduce, deferred work and capability-checked effect nodes remain open. A breakpoint pauses the local workspace at the actor boundary. The path is a record of executed instructions. A selected card cannot pause an individual arithmetic instruction. Four wired measurements and two player ratings remain open. The callback and physical sound path are unmeasured. The original port 31908 is unchanged.

**Annotations.** [Guide](R0.md#build-and-step-a-handler-with-two-paths), [host](../assess/evidence/host-20261215T110847566930Z/report.json), [browser](../assess/evidence/ui-20261215T110932342363Z/report.json), [native](../assess/evidence/native-20261215T111148940640Z/report.json), [assessment](../assess/assessments/2026-12-15-11-15-13-935-3957168.md). The first three new tests failed on the original handler. A browser assertion then mistook a pending notification for a pending actor command. I verified those separately and corrected a sticky footer overlapping the phone view. A local development run that had captured the previous commit went into target/handler-development. All three recorded runs use 60bd2e3. The suite passed 86 Rust and 24 proof Python tests. I checked 336 artifact hashes and the signed Mac app, reviewed the eight logic captures and scanned the 108 browser images at thumbnail size. The iPad app only compiled.

Journal-only receipt p95 was 10.287 ms. In a separate 10,000 command, 100 actor run with the paired local recipient, actor completion p95 was 10.051 ms, confirmation p95 12.892 ms and longest confirmation 672.277 ms. Five actor outcomes and eight confirmations exceeded 150 ms. All eight confirmations span one 666.383 ms gap between recorded completions for actors 87 and 80 at input revision 15. The [paired trace](../assess/evidence/host-20261215T110847566930Z/paired.json) has no measurements inside that gap. These figures describe the thermostat workload. I preserved the storage and delivery settings.

## 2026-12-15 · Commit the handler's saved fields with its result

**Subject.** Can an operator try a field change, reject it, or restart at the commit boundary and still get one correct saved value?

**Claims.** The [five checks](../assess/rubrics/handler-state.json) target the logic actor on c4c0fd9. [Studio](../studio/web/handler.js) and the [Rust worker](../studio/src/logic.rs) use the same node IDs. Brunch saved 7. The [draft](../assess/evidence/ui-20261215T112939139431Z/state-draft.png) showed 7 → 12 with an input of 5. Changing the destination to `other` proposed 0 → 12 for that field while the [published preview](../assess/evidence/ui-20261215T112939139431Z/state-preview.png) still addressed `total`. A second client undid the edit. The stale preview failed with VersionConflict. The next input of 99 would have staged 106. Validate rejected the turn and kept 7. Thermostat held 4 under `visits`.

The [worker tests](../studio/src/state_checks.rs) interrupted processes immediately before and after the transaction. The pending command survived the first interruption. In the second case, the committed update and its undelivered notice survived together. Two reopens and resubmissions ended at 12 with a single local notice. The [browser run](../assess/evidence/ui-20261215T112939139431Z/logic-state.json) resumed a breakpoint in a fresh Studio process. Step advanced the actor from revision 15 to 16. Resume confirmed one notice. The saved draft assertion, exact retry and read-only replay matched. The [compatibility check](../studio/src/logic_checks.rs) uses the previous Chromium branch example with short test IDs to check the program and execution digest. The older linear snapshot still omits optional fields.

**Questions.** How much of the longest interval in a slow batch falls inside a SQLite commit? Which steps run before that commit? The paired test already captures each start, precommit and finish in memory, then [retains only the final finish](../studio/src/paired_load.rs).

**Risks.** The [guide](R0.md#save-a-running-total-in-a-handler) describes field and number limits. These fields belong only to the selected workspace's logic actor. This handler cannot update a live song, thermostat or connector. There is no operation for deleting a field. The new palette needs a new worker. Port 31908 still has its previous worker. No stage or audio claim follows from these numbers.

**Annotations.** [Host](../assess/evidence/host-20261215T112834672358Z/report.json), [Studio](../assess/evidence/ui-20261215T112939139431Z/report.json) and [native](../assess/evidence/native-20261215T113238777271Z/report.json) records cover the same source. The test suites ran 89 Rust tests and 24 Python tests. Chromium passed 59 checks. I inspected eight state examples and scanned all 116 Studio images as thumbnails.

Journal receipt p95 was 27.328 ms. Across the separate [10,000 paired commands](../assess/evidence/host-20261215T112834672358Z/paired.json), actor completion p95 was 14.104 ms and confirmation p95 was 20.574 ms. Maximum confirmation time was 749.223 ms. Fourteen outcomes and sixteen confirmations exceeded 150 ms. At input revision 83, six slow outcomes and eight slow confirmations covered the 734.043 ms between the commits for actors 87 and 81. At revision 98, eight of each covered the 292.504 ms from actor 7 admission to actor 3 completion. These figures cover simulated room controls. Neither trace establishes whether the delay came from SQLite. I kept the durability settings unchanged.

The [assessment](../assess/assessments/2026-12-15-11-37-38-270-38a062b.md) has 270 software passes, four unmeasured wired checks and two open human ratings. All 345 artifact hashes matched. The ad hoc Mac app passed local signature verification. The iPad build was unsigned. No physical device was used.
