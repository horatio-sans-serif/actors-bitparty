# Brunch rehearsal on this Mac

[Open Brunch](../target/Brunch.app) for a silent local rehearsal. If the build folder is missing, use the verification command below. The Mac app starts with the same signed show, signed cue list and test public key packaged for iPad.

1. Select a view, then choose **Start soundcheck**. Choose **Check lines**, then **Arm rehearsal**.
2. Press **J** to preview. Wait for **Effects ready**, then press **Return** to advance. Repeat once for the 92 BPM Sea Glass copy. The original follows at 96 BPM.
3. Select **Mixer**. Change a slider and choose **Apply levels** or **Undo changes**. The readings are based on a generated test signal. Nothing is played.
4. Choose a song and **Use locally**. Choose **Check controller** to see what the controller selected. Choose **Rejoin** to follow it again.
5. Choose **End** and confirm. Choose **Prepare again** to reset the simulation.

## Read cues for your part

On a Studio build with **Performer notes**, select a song and follow the [editing steps](../docs/R0.md#performer-notes). Load the signed show for practice on its paired Mac. **Guitar** shows the capo, tuning and instrument above the chart. **Vocal** shows the entrance and phrasing above the lyric. **Mixer** hides both. Check the slot number when the same title appears twice.

Use synthetic, shareable cues only. Anyone with the export can read both parts. The signature verifies the publisher and content. It provides no confidentiality. Personal contacts and private notes belong outside this test.

## Save different levels for two copies of a song

1. In [Studio](http://127.0.0.1:31908/), select the song. Choose **Duplicate**, then **Apply**. Open **Mixer scene** on the copy.
2. Pick Guitar and **Show default**. Enter −18 dB and choose **Review gain**, then **Apply**. Choose Muted and use **Review mute**, then **Apply**.
3. Switch to **This occurrence**. Save 0 dB and Unmuted the same way. **Reset gain** removes only the gain override. The source for each value appears beside Gain or Mute.
4. Choose **Publish show**, then **Apply**. In Rehearsal, export the signed show. Load it for local practice on the paired Mac. Select Mixer and advance through both copies. The first guitar strip is muted. The second is at 0 dB and unmuted. The simulated master stays muted.
5. In Mixer, **Apply levels** makes a temporary change. **Recall scene** stages the signed settings again. Choose **Apply levels** to use them. Changing occurrence discards temporary levels on shows with scenes.

Studio stores each change in the local draft. Publishing pins the scene to the signed show. A later draft change takes effect only after publishing and loading the new show. A show with scenes alone requires a player that reads `bandplan.show/2`. Performer notes require `bandplan.show/3`, which can also carry scenes. Earlier shows keep their existing manual controls. Only the local Studio editor can save scenes here. Stage windows read them.

## Verify the inputs for one show

1. In **Start soundcheck** or **Follow Studio**, check the show revision. The signed test plan sends Guitar from A to strip 1 and Vocal from B to strip 2.
2. Select **Missing** for Vocal. The line asks for B and the app blocks Arm or Join. Swapping A and B shows which input belongs on each line.
3. Restore A and B, then choose **Check lines**. Both rows should say **Signal verified** before you can arm or join. Editing either input clears the check.
4. If the revision changes, review the new set and check it again. A chart-only file still opens for independent practice. Publish the set again from the current Studio to include its input plan.

On the Mac, **Check lines** starts two temporary copies of the app without windows. One generates Guitar and one generates Vocal. Each sends a separate 96-frame block through a private pipe to the muted mixer in the original app. The iPad build generates the same test blocks inside one process.

The mixer compares every sample and checks that the master output stays at zero. A result belongs to one attempt, signed show, publisher, revision and authority epoch. If **Input B timed out** appears, the vocal sender missed the deadline. Choose **Check lines** again. Arm and Join stay unavailable until both lines pass together. These generated signals cannot verify a cable, another device, a network route or a live sound path.

## Check a missing line in the silent mixer

1. Select **Mixer** while a song is active. The input meter shows the peak of a one-second test signal after the song's effect. The fader setting uses dB. The input and output readings use dBFS. The program stays silent while the master is muted.
2. Set **Test signal** to **Lose guitar**. The pending selection leaves both readings unchanged. Choose **Apply levels**. The guitar strip shows **Guitar missing** while the vocal keeps its level.
3. Choose **Both inputs**, select the vocal **Mute** button and apply. The vocal input meter still reads the signal. Its output now says **Line muted**. Select the button again and apply to restore vocal.
4. Choose **Guitar overload** and apply. Return to **Both inputs** and apply. **Clip held** remains until you select **Clear clip hold** and apply that change.
5. Change songs or disconnect the Studio controller in a disposable rehearsal. Master mute, applied faders and line mutes persist. Connection loss holds the selected song. **Prepare again** resets the local test.

The mixer runs a generated two-line test through the shared render code. No speaker, microphone, remote device, real stream or physical mute switch is involved. The meter shows a peak for this particular generated signal.

## Test the recorder in Mixer

1. On an active song, open **Mixer**. Apply or undo any pending edits. Choose **Recorder test**.
2. Select **Connection loss** and choose **Run test**. The test generates 15 seconds of stereo audio. During the outage it queues ten seconds. After the receiver catches up, the final row shows 15 seconds confirmed.
3. Select **Full buffer** and choose **Run test**. Only five seconds fit. The second interval is lost. After reconnection the first and third intervals verify. The display reports ten seconds verified and the missing range from second five to second ten.
4. Select **20 min offline**. Choose an assumed upload speed. Read the space check and projected catch-up time before choosing **Run test**. The test queues 240 generated stereo segments, reopens the queue, then verifies the entire archive in a second local folder. The final row should show 1,200 seconds confirmed.
5. Choose **Back to levels**. The master, applied levels, line mutes and clip hold stay in place.

The readings are snapshots from a temporary local simulation. Queued means audio awaiting acknowledgement. Free means capacity in complete five-second segments. Confirmed means audio verified by the local receiver. A muted master records silence. The test uses generated inputs and never opens an audio route, contacts an uploader or retains the temporary recording after a normal return.

### How much room does the 20-minute test need?

Each five-second segment holds 240,000 stereo PCM24 frames plus a 12-byte nonce and a 16-byte tag. The encrypted audio files total 345,606,720 bytes. This test requires 414,728,064 bytes of free space. The extra 20% covers working space for the index and copies. Short tests keep at least two segments spare. This is a free-space check. The operating system does not reserve the bytes. Brunch checks twice before starting and again as it writes. If storage falls below the threshold, the test stops and clears its temporary files.

**Full** means no further complete segment fits in the queue. **Low** means a nonempty queue has room for one more. Neither means a segment has been lost. A lost range appears separately. The simulated 20-minute outage fills the last slot before the receiver returns.

The speed control projects a different situation in which recording continues after reconnection. Divide the queued bits by the assumed upload rate minus the sealed capture rate of 2,304,044.8 bits per second. At 5 Mb/s, catching up takes an estimated 17 minutes 6 seconds. At 1 Mb/s the queue keeps growing. The test itself stops generating audio after 20 simulated minutes and checks the files locally. It measures no network throughput or real outage time.

## Follow Studio in separate Mac windows

1. In [Studio](http://127.0.0.1:31908/) choose **Structure**, **Publish show** and **Apply**. The operator decides when to publish. Tests use a disposable show.
2. Open [Brunch](../target/Brunch.app). Choose **Guitar**, then **Follow Studio**. Check the revision, song and settings. Choose **Check lines**. After **Effects verified** appears, choose **Join as Guitar**.
3. Use **Command-N** twice. Repeat the review for **Vocal** and **Mixer**. Each window keeps its own choice.
4. In Studio open **Rehearsal**, select a preview and choose **Advance**. The connected windows follow the committed cue. They stay silent.
5. In any window select another song and choose **Use locally**. The top row identifies the active slot. Beside **Rejoin**, check the proposed slot and cue. On a show with scenes, Mixer lists the line settings that will change. If the cue changes again, review it before rejoining.

Each window prepares every distinct reverb setting in the verified Studio show before Join. The review identifies a failed line and percentage. Choose **Retry effects** to recheck the same show. Canceling discards the pending review. The window confirms the current cue again before joining. A new show needs new checks.

The Mixer reads the checked samples for the current slot. **Checked cue** identifies a signed selection. **Checked locally** identifies a manual override. The windows keep the prepared responses in memory. They verify the same offline transition as the bundled Preview when a preset changes. This check runs entirely on generated input.

A connection loss or skipped cue leaves the current song in place. Reconnect and check the latest song before rejoining. If a replacement is published, choose **Leave Studio**, confirm, then **Prepare again** to review it. The old show stays loaded until you leave. Opening the same show by file gives you independent practice.

The second local follow test uses two copies of Sea Glass at 96 BPM. The test dispatches 100 cues to three processes. The mixer checks both post-fader levels with a generated signal on each cue. It then applies a temporary vocal level and stages a mute. The controller goes offline. The level and the pending edit must survive the outage and a stale confirmation. Rejoining a different occurrence restores that occurrence’s signed settings.

The Mac app checks a fresh signature from the paired Studio on this Mac. It reads only the latest committed cue. No other device can join this way. The iPad build omits the local Mac pairing.

## Practice a published Studio edit

1. In [Studio](http://127.0.0.1:31908/) open **Structure**, choose **Publish show** and confirm with **Apply**. Open **Rehearsal** and choose **Export show**.
2. In the Mac app, choose **Open Studio export** on the prepared screen. If a rehearsal is active, end it and choose **Prepare again** first. Select the downloaded Brunch JSON file.
3. Compare the revision, order, tempos and reverb levels. Choose **Load for practice** or **Cancel**. Select the next slot and press **Return** to switch. The local practice controls never send a controller command. Later edits require a fresh export and explicit review.

This development path uses synthetic songs only. It does not authorize personal files or stage equipment. The app accepts a signed show from its paired editor. It ignores the file's claimed identity until the signature checks against the separately pinned publisher. The embedded rehearsal uses a separate key. A publisher change requires a new verified pairing.

## Build and verify

Can an unsigned iPad build load the same signed show that the local Bitparty controller cued?

Run this in the proof checkout on a Mac with Xcode, XcodeGen, the Rust dependencies, Node 24 and Python 3.12 available.

```sh
python3.12 -B native/verify.py
assess run --no-judge
```

The Mac build uses the latest matching export from the recorded Chromium test. If the editor changed, run `~/projects/Local-Codex/.venv/bin/python -B studio/test_ui.py` first with the Rust toolchain on PATH. To include both Studio buttons in a new local build, start the known local editor with `./studio/start.sh` and run `python3.12 -B native/pin_studio.py` before verification. This reads only the public key through the Portboard loopback address. The first connection assumes the local operator started that editor. The pin command refuses to replace an existing key. The current build already includes the local pin.

The verifier honors DEVELOPER_DIR. It selects the Xcode installation on VAULT for its own child processes if present. It does not change the system developer directory. The command builds an unsigned arm64 iPad app under [the ignored build folder](../target/native-verify/DerivedData/Build/Products/Release-iphoneos). It never installs it. The source project uses [XcodeGen](project.yml). Each generated project and its log stay in a timestamped directory under `target/native-verify`.

The Mac build uses a local ad hoc signature. No developer identity or publishing service is involved. The verifier launches that executable in an offscreen review mode and checks the rendered text in 42 images using Apple Vision on this Mac. Only the generated rehearsal screens enter that check. It does not capture the desktop. The Mac evidence cannot establish iPad behavior or the readability of the screen during a performance.

[The sender review](desktop/SenderReview.swift) checks the actual child processes, faults, timeout and retry. [The independent reader](audit_senders.mjs) opens the generated blocks in Node, checks the headers and all 192 samples, and sends eight invalid requests. Run the reader alone with `node native/audit_senders.mjs target/Brunch.app/Contents/MacOS/Brunch`. Keys and packet contents stay in memory. The private pipes and single-use keys are only for this Mac test. They do not provide device enrollment or an audio transport for a show.

[The follow test](test_follow.py) starts an isolated editor and three separate Swift processes using the app's Studio connection and player code. It clicks Advance once in Chromium and uses the same command endpoint for the next 99 cues. Only one cue is in flight. The test then stops and restarts that editor, skips some songs and changes the published revision. It checks local selection, held songs and explicit recovery. Set `PLAYWRIGHT_PYTHON` to use a different Python environment for Chromium.

### Compare cue changes on one Mac

1. **Check the clock.** Before and after each 100-cue run, Python records a request and response using the Mac monotonic clock. Each Swift process must report an uptime reading inside that interval. All three process IDs must stay distinct and stable.
2. **Check the change.** The [Swift probe](FollowProbe.swift) records the times before and after it updates the player and again when the desk has applied the selected controls. Each process must match the published version, epoch, sequence and song occurrence. The [trace check](activation.py) bounds the spread using the earliest start and the last completed desk update. A pause inside those operations counts against the 30 ms ceiling.
3. **Check the wait.** In the native report, see `follow.activation` and `follow.scenes.activation`. For each run the 95th fastest dispatch through final update must take at most 150 ms. The first dispatch includes the browser click. The remaining delay through collection includes hashing, meter rendering and reading responses. The original full delivery check also keeps its 150 ms p95 limit. The raw trace stores integer nanoseconds in each run's `trace.ndjson`.

The numbers describe the silent models with effects prepared on one Mac. They exclude display refresh, sound and time differences between physical clocks. Only a wired rehearsal can establish B2.

## Layer 1. What the player loads

The Rust process creates a disposable show, copies Sea Glass, moves the copy up, sets it to 92 BPM and changes its guitar reverb from 15 to 50 percent. The original remains at 96 BPM. Both have 8 percent vocal. The copy and the original reference the same chart content and have different slot IDs.

The app contains three synthetic JSON resources. One is the signed show, one is its test public key, and one is a list of individually signed controller snapshots. The Rust host signs the active slot from the database after commit. Each run creates a fresh test identity. The caller must already trust the directory holding the build and the resources. No device enrollment is implied.

## Layer 2. What the buttons do

Choose Start soundcheck, Check lines and then Arm rehearsal. This checks the signed fixture and generated signals only. Use locally changes this screen without creating a controller command. Check controller simulates a new snapshot four cues ahead, capped at the last signed cue. Rejoin changes the song once. End closes the rehearsal. A controller handoff uses an in-memory test authority in the verification suite only.

Given that show, Preview next selects a cue. Advance applies the selection. Guitar draws the chord over the anchored word. Vocal uses the same words without the guitar annotation. Mixer exposes pending and applied levels separately. The test uses an offline impulse for each line. Input and post-fader readings precede the simulated master. The program meter follows the master. There is no live audio route.

## Layer 3. What the Mac verifies

Given those embedded files, the Mac runs the shared Swift model against 100 actual controller commits and retries. It checks three local consumers, earlier receipts, invalid show bodies and wrong occurrences. The test runs native Apple reverb offline on a quarter-scale impulse for each setting. It compares energy from frame 2400 through 47999. A difference in energy says nothing about whether a musician likes the sound.

The packet fixture feeds 96-frame blocks of interleaved signed 24-bit big-endian PCM at 48 kHz. It uses a version 2 RTP header, payload type 96, and a test-only AES-GCM envelope with line metadata and the header as authenticated data. Keys exist in memory. No network interface is opened. The 12-line mixer uses a 96-frame gain ramp. The fixture tests mono and stereo output buffers, limited reordering, wrap, isolated loss and return. Production transport, drift correction, route handling, physical output, live metering and audio callback timing remain open.

The recorder fixture uses generated stereo pulses in 240 five-second segments. A local conditional-write sink stands in for upload. An authenticated index commits the order, timestamps in frames, sizes and checksums. The test recreates the owner with the same key, verifies collision handling and compares reconstructed bytes with the source digest. A separate capacity test records a gap and preserves the next segment. This exercises a virtual outage. Power loss, physical disk exhaustion, key recovery, actual capture and S3 remain separate tests.

[Evidence](../assess/evidence) includes builds, receipts, inputs, measurements and content fingerprints. The wired criteria remain unmeasured. No human has evaluated sound or stage usability.

## Layer 4. What reaches the local archive

The [end-to-end check](ProgramChecks.swift) joins the signed cues, offline effects, packet queues, mixer and recorder described above. It uses the first three committed activations from the embedded sequence. Each of two synthetic players and the mixer independently verifies each activation. The generator sends one impulse per second for each channel. It routes guitar to the left and vocal to the right to expose any channel swap or leakage. Keep this routing isolated to the test.

Each five-second segment carries 240,000 interleaved stereo frames at 24 bits per sample. The test reads 15,000 encrypted mono blocks in total, interrupts one upload after the receiver writes its object, reopens the recorder, reconciles outstanding uploads and checks all the reconstructed PCM bytes. The expected guitar levels are 15, 50 and 15 percent. The 8 percent vocal waveform must be byte-identical across all three. The audio remains in temporary memory and encrypted test storage. No audio is played. [Future wired measurements](../docs/REHEARSAL.md) remain separate.

## Layer 5. What survives a recorder process ending

Given three five-second stereo segments as in Layer 4, [the test parent](test_spool.py) sends a one-use key and generated samples to a [disposable process](SpoolCrash.swift) through a pipe. A fresh process receives only the key. It has to recover all three segments from sealed files. The signal waits are compiled only into the test executable.

| Where the parent stops the child | What a fresh recorder checks |
| --- | --- |
| The sealed third segment exists and the index still lists two | Verify the exact next sequence, gig, byte count and authentication tag. Index the recovered bytes once. |
| The local receiver staged the third segment | Publish only a complete object. Check the existing local source. |
| The receiver published and the sender lost the acknowledgement | Compare the existing object's digest before confirming. Preserve its file identity. |
| The sender recorded confirmation and still has the local copy | Check both copies before reclaiming space. |
| The receiver published its final index before the recorder saved its receipt | Reopen that index and recover the receipt. Preserve the same four receiver files. |

Each restart rebuilds the full stream and compares its SHA-256 with the independent input. A second restart must leave all object identities and digests unchanged. The receiver uses local files on one volume. This covers process loss with a surviving parent holding the key. A power interruption, a missing key, a real object store and a live recording need independent evidence.

## Check a twelve-line rehearsal offline

The [generated stream test](StreamChecks.swift) runs in the normal native verification command. Six simulated players each send two mono streams. Their packets arrive in reversed pairs, including when the short sequence counter wraps. Each sample encodes its line, block and position. The test removes three consecutive packets from one line at a time and checks the other eleven against their generated inputs.

After a gap the receiver holds the first valid packet back. When the next packet also verifies, the mixer fades that line in over 96 frames. Another gap resets the check. The test compares the entire program against a separate reference sum. The same receiver checks the two inputs before Arm or Join.

These streams share one synthetic clock and stay in memory. The check cannot measure independent device clocks, wireless or wired transport, audible quality or an audio callback deadline. It adds no live route.

## Check two independent sample clocks

The [clock check](ClockChecks.swift) runs two generated 125 Hz tones through separate mono receivers and a stereo mixer. The source clocks run 180 parts per million fast and 150 parts per million slow. A known delay shifts one source by three frames and the other by fourteen. Markers link the first sample of a packet to a fractional mixer frame every 24,000 input frames. The test adds a small alternating timing error to those markers.

The [receiver](Stage/ClockedLine.swift) measures the rate between markers. It also corrects the remaining position error over half a second. It limits the total adjustment to 500 parts per million and uses a fixed eight-block buffer. A gap, an expired calibration, impossible timing or a buffer fault holds that receiver. The test explicitly creates a new receiver before restarting.

This is a separate offline experiment with a low-frequency pilot. It assumes the reference markers and fixed delays are already trustworthy. It does not estimate physical delays, synchronize devices or qualify the interpolation method for music. The Brunch input check continues to use the shared-clock receiver.

## Rehearse a clock interruption

1. Open **Mixer** on an active song. Apply or undo pending edits, then choose **Recovery drill**. The drill generates two separate test tones with your saved levels and mute settings.
2. Select Guitar or Vocal, then choose **Interrupt clock**. Check that the other strip stays in sync. The affected line fades out and stays silent.
3. Choose **Check source**. Confirm the input letter, role and measured clock rate. Only then choose **Restore Guitar** or **Restore Vocal**. A muted fader or master stays muted.
4. Choose **Back to levels** to discard the simulation. It never opens a device or edits Studio.

The [drill](Stage/RecoveryDrill.swift) advances both senders on each action. An idle screen freezes simulated time. The [worker](Stage/ClockedMixer.swift) issues fresh in-memory keys per check. It verifies the timing tag, packet, full index and route, then requires two timing observations and at least another block buffered. During simulated review it consumes new blocks with the line masked. A clock fault or missing block invalidates the review.

The [regression](RecoveryChecks.swift) expires the clocks in turn, compares the healthy bus to an uninterrupted run and checks every fade sample. An independent rendering test reads the Mac labels and actions. No real peer enrollment, timing source, network transport or audible assessment is implied.

## Check the next effect before Advance

Every generated response starts with a new instance of Apple's built-in Medium Hall reverb. The show chooses the wet percentage. Brunch saves the unit's state in memory, checks the component identity, version and settings, and applies the state to a new instance before it renders. A failed check leaves the previous cue in place.

The [restart test](RecallChecks.swift) uses temporary files. One process renders a direct reference. Another reopens the saved presets and repeats the render. The verifier compares a second of samples on each channel and reads the property lists independently. The rehearsal limits each state to 64 KiB and allows up to 96 frames of reported effect delay at 48 kHz. These are local test limits. A component reporting zero delay cannot establish the physical round trip. Third-party AUv3 support remains open.

1. In the bundled rehearsal, arm the first song. Choose **Preview next**. Brunch reads the signed cue and renders the required reverb responses in Apple’s offline mode.
2. Once **Effects ready** appears, choose **Advance**. Select Mixer and preview again. Cedar Street stays at 104 BPM and 15% guitar reverb. The preview shows Sea Glass at 92 BPM and 50%.
3. If the render fails, **Effects held** appears and Advance stays disabled. Choose **Preview next** to retry. You can still select a local song.
4. After a successful check, choose **Advance**. The mixer reads the prepared responses for cue 2. Vocal remains at 8%. The next occurrence returns guitar to 15% at 96 BPM.

[EffectCheck](Stage/Effects.swift) tests a transition between aligned one-second responses to the same synthetic impulse. The first 2,400 frames use the old response. The next 480 frames crossfade to the new one. Unchanged lines reuse their response. The [comparison](EffectChecks.swift) checks both directions against a separate calculation. It also rejects malformed data, superseded previews, changed signatures, stale selections and repeated Advance.

The test fade models a 10 ms overlap on an offline signal. The meter after Advance uses the new preset alone. The separate Studio review prepares the pinned presets before joining. Neither workflow controls a live graph, hosts a third-party plug-in or predicts audible quality.

## Verify a finished recording independently

The recorder closes a generated show with an independent frame count. The receiver stores one encrypted [final index](Stage/Archive.swift) covering the exact sequence. It validates each object, its size, its identity and both checksums before finishing. The recorder keeps a sealed copy as a receipt. Later attempts cannot append or replace that recording. Each test recording has its own directory and one-time key.

1. [The readback test](ArchiveChecks.swift) moves the working folder aside. The receiver gets the recording identity, expected duration, index digest and key. It reconstructs 240 sealed segments and compares the full stereo digest with the original 20 minutes of generated samples.
2. The capacity fixture has data from seconds 0–5 and 10–15. Strict playback refuses to begin. A timeline reader visits the missing middle range and the last segment in place.
3. [The independent checker](../assess/rig.py) reads temporary references to the sealed objects and a synthetic summary without a key. The verifier saves only the aggregate counts in the archive audit. The summary and sealed fixtures are temporary.

These tests exercise a single writer on local storage, a virtual interruption and synthetic signals. They cannot measure remote durability, battery loss, actual storage failure, a 20-minute network outage, recovery of lost keys or device capture.

## Compare a new Studio export

In silent Studio practice, **Review update** opens a signed file from the paired publisher. Choose a later revision of the same set and authority epoch. The review shows stable occurrence IDs, positions, removed and added songs, chart updates, tempo, effects, performer cues and mixer changes. Select Guitar or Vocal for the corresponding note changes. **Proposed set** expands the full incoming order.

**Cancel** keeps the loaded set. **Apply revision** keeps the selected occurrence by ID even if it moved. When its ID disappeared, the player clears selection. Pick the next slot explicitly and press **Advance**. A replacement with the same title has a new identity. The reviewer rejects stale selections, older revisions and a different publisher. The file picker is unavailable during an armed, live or connected session. A connected player keeps its old show when the controller changes revisions. End that session, prepare again and review the new connection.

This comparison works with local files and requires no network round trip. A file review compares the two supplied snapshots. It cannot discover an even newer publication while offline.
