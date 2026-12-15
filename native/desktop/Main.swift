import AppKit
import SwiftUI
import Vision

@main enum MacEntry {
  @MainActor static func main() {
    if CommandLine.arguments.dropFirst().first == "--line-source" {
      guard CommandLine.arguments.count == 3 else { exit(2) }
      do { try MacSenders.send(CommandLine.arguments[2]) } catch { exit(1) }
      return
    }
    if CommandLine.arguments.count == 3
      && ["--review", "--review-notes", "--review-revision", "--review-sections", "--review-chords", "--review-player"].contains(CommandLine.arguments[1])
    {
      do {
        try self.render(into: URL(fileURLWithPath: CommandLine.arguments[2], isDirectory: true))
      } catch {
        print("Review failed", error)
        exit(1)
      }
    } else {
      RehearsalApp.main()
    }
  }

  @MainActor static func render(into dir: URL) throws {
    let app = NSApplication.shared
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: false)
    app.setActivationPolicy(.prohibited)
    app.appearance = NSAppearance(named: .aqua)
    app.finishLaunching()
    var (player, records) = try LocalRehearsal.loadResources()
    guard records.count == 100, player.show.rows.map(\.bpm) == [104, 92, 96] else {
      throw Fault.payload
    }
    let size = NSRect(x: 0, y: 0, width: 960, height: 740)
    let window = NSWindow(
      contentRect: size, styleMask: [.borderless], backing: .buffered, defer: false)
    window.backgroundColor = .white
    window.isReleasedWhenClosed = false
    defer { window.close() }
    func capture(
      _ name: String, _ role: Role, preview: CuePreparation? = nil, proposal: StudioReview? = nil,
      join: StudioJoin? = nil, desk: RehearsalDesk = RehearsalDesk(),
      inputs: LineCheck = LineCheck(), drill: RecoveryDrill? = nil, recorder: RecorderTrial? = nil,
      effectReview: StudioEffectReview? = nil
    ) throws {
      let screen = try LocalRehearsal(
        snapshot: player, signed: records, role: role, preview: preview, proposal: proposal,
        join: join, desk: desk, inputs: inputs, drill: drill, recorder: recorder,
        effectReview: effectReview)
      let view = NSHostingView(rootView: screen)
      view.frame = size
      window.contentView = view
      view.layoutSubtreeIfNeeded()
      window.displayIfNeeded()
      // The offline render completes on another task. Wait for the displayed
      // result, keeping the last image for diagnosis if the meter never loads.
      let needsMeters =
        role == .mixer && player.active != nil && player.mode != .ended && drill == nil
        && recorder == nil
      let deadline = ContinuousClock.now + .seconds(recorder?.selection == .extended ? 60 : 5)
      var attempt = 0
      while true {
        attempt += 1
        RunLoop.current.run(until: Date(timeIntervalSinceNow: needsMeters ? 0.06 : 0.20))
        view.layoutSubtreeIfNeeded()
        guard let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds) else {
          throw Fault.payload
        }
        view.cacheDisplay(in: view.bounds, to: rep)
        guard let png = rep.representation(using: .png, properties: [:]) else {
          throw Fault.payload
        }
        guard let cg = rep.cgImage else { throw Fault.payload }
        let seen = try reviewText(cg)
        let words = seen.joined(separator: " ")
        let loaded =
          (!needsMeters || words.contains("test peak"))
          && (inputs.pending == nil || words.components(separatedBy: "Signal verified").count == 3)
          && (join == nil || effectReview != nil || words.contains("Effects verified"))
          && (recorder?.run == nil || words.contains("seconds verified"))
          && (recorder?.probe == nil || words.contains("Space checked"))
          && (preview?.request == nil || words.contains("Effects ready"))
        if !loaded && ContinuousClock.now < deadline { continue }
        try png.write(to: dir.appendingPathComponent(name + ".png"))
        try seen.joined(separator: "\n").write(
          to: dir.appendingPathComponent(name + ".txt"), atomically: true, encoding: .utf8)
        if needsMeters || preview?.request != nil || recorder?.run != nil || join != nil
          || inputs.pending != nil
        {
          print("Meter observations", name, attempt, loaded)
          guard loaded else { throw Fault.budget }
        }
        print(
          [
            name, role.rawValue, player.mode.rawValue, String(player.active?.bpm ?? 0),
            String(rep.pixelsWide), String(rep.pixelsHigh),
          ].joined(separator: "|"))
        break
      }
    }
    if CommandLine.arguments[1] == "--review-player" {
      let doc = dir.deletingLastPathComponent().appendingPathComponent("browser/mail-show.json")
      let paired = try StudioLink.paired()
      let review = try StudioReview(Data(contentsOf: doc), publisher: paired.publisher, current: player)
      try player.loadPractice(review)
      try player.choose(slot: "slot-glass", inManifest: player.manifest)
      guard let address = NoteAddress(player, role: "Vocal"), address.occurrence == 2,
        NoteAddress(player, role: "Mixer") == nil else { throw Fault.identity }
      try capture("singer", .vocal)
      print("Player export", player.manifest)
      return
    }
    let chordReview = CommandLine.arguments[1] == "--review-chords"
    if chordReview || CommandLine.arguments[1] == "--review-sections" {
      struct ScoreExport: Decodable {
        let trusted: [UInt8]
        let incoming: SignedDocument
      }
      let file = dir.deletingLastPathComponent().appendingPathComponent(chordReview ? "browser/chords.json" : "browser/sections.json")
      let export = try JSONDecoder().decode(ScoreExport.self, from: Data(contentsOf: file))
      let review = try StudioReview(JSONEncoder().encode(export.incoming), publisher: Data(export.trusted), current: player)
      try player.loadPractice(review)
      try player.choose(slot: "slot-glass", inManifest: player.manifest)
      guard player.active?.chart.arrangement?.order.count == (chordReview ? 3 : 4) else { throw Fault.manifest }
      try capture("guitar", .guitar)
      try capture("vocal", .vocal)
      print(chordReview ? "Verified chords" : "Verified sections", player.manifest)
      return
    }
    if CommandLine.arguments[1] == "--review-revision" {
      let files = try RevisionFiles(folder: dir.deletingLastPathComponent().appendingPathComponent("browser"))
      let refused = try files.refusals(base: player, cue: records[0])
      try files.load(&player)
      guard player.active?.id == "slot-cedar" else { throw Fault.slot }
      let lost = try files.review(player)
      try capture("orphan", .guitar, proposal: lost)
      try player.choose(slot: "slot-glass", inManifest: player.manifest)
      let update = try files.review(player)
      guard let comparison = update.comparison, comparison.from == 5, comparison.to == 17,
        comparison.removed == 1, comparison.added == 1, !comparison.losesSelection,
        comparison.changes.count == 4, let added = comparison.changes.last?.id,
        let copy = player.show.rows.last?.id, copy != "slot-glass", added != "slot-cedar",
        comparison.changes.map(\.id) == ["slot-cedar", "slot-glass", copy, added],
        comparison.changes[1].fields.contains("Position 2 → 1"),
        comparison.changes[1].fields.contains("Chart r1 → r2"),
        comparison.changes[1].fields.contains("Guitar settings changed"),
        comparison.changes[1].fields.contains(where: { $0.contains("Guitar mixer") && $0.contains("-18.0 dB") }),
        comparison.changes[2].fields.contains("Singer cues changed"),
        comparison.changes[2].fields.contains("Guitar reverb 15% → 50%")
      else { throw Fault.manifest }
      try capture("review", .guitar, proposal: update)
      guard player.show.revision == 5, player.active?.bpm == 96 else { throw Fault.stale }
      let before = player.manifest
      try player.loadPractice(update)
      guard player.mode == .practice, player.show.rows[0].id == player.active?.id,
        player.show.rows[1].id == added, player.active?.bpm == 108, player.last == nil
      else { throw Fault.slot }
      try capture("applied", .guitar)
      try player.choose(slot: copy, inManifest: player.manifest)
      try capture("copy", .vocal)
      let evidence: [String: Any] = [
        "loaded":before, "incoming":player.manifest, "refused":refused,
        "changes":comparison.changes.map { ["id":$0.id,"fields":$0.fields,"orphan":$0.orphan] as [String:Any] }
      ]
      try JSONSerialization.data(withJSONObject:evidence, options:[.sortedKeys]).write(
        to:dir.appendingPathComponent("review.json"))
      return
    }
    if CommandLine.arguments[1] == "--review-notes" {
      let input = dir.deletingLastPathComponent().appendingPathComponent("browser")
      let file = input.appendingPathComponent("notes-show.json")
      let publisher = try JSONDecoder().decode(
        [UInt8].self, from: Data(contentsOf: input.appendingPathComponent("notes-publisher.json")))
      let plan = try StudioReview.readFile(file, publisher: Data(publisher), current: player)
      try player.loadPractice(plan)
      let rows = player.show.rows
      guard rows.count == 3, rows[1].id != rows[2].id, rows[1].pin == rows[2].pin,
        rows[0].notes?.guitar?.capo == 3, rows[1].notes?.guitar?.capo == 0,
        rows[1].notes?.singer?.entrance == "After four bars",
        rows[2].notes?.singer?.entrance == "After two bars"
      else { throw Fault.payload }
      try capture("default", .guitar)
      try player.choose(slot: rows[1].id, inManifest: plan.source.manifest)
      try capture("guitar", .guitar)
      try capture("singer", .vocal)
      try capture("mixer", .mixer)
      try player.choose(slot: rows[2].id, inManifest: plan.source.manifest)
      try capture("original", .vocal)
      try JSONEncoder().encode(checkNoteImports(file)).write(
        to: dir.appendingPathComponent("refused.json"))
      print("Verified notes", player.manifest)
      return
    }
    try capture("01-start", .guitar)
    try player.soundcheck()
    let timeout = try MacSenders.review(
      player, first: records[0],
      at: dir.deletingLastPathComponent().appendingPathComponent("senders.json"))
    var local = LineCheck()
    local.begin(for: player)
    guard let initial = local.pending else { throw Fault.identity }
    local.finish(try MacSenders.check(initial), id: initial.id, for: player)
    try player.arm(first: records[0], check: local)
    try player.accept(records[0])
    let nextCue = try player.read(records[1])
    let id = UUID()
    var held = CuePreparation.testing(nextCue, id)
    let failed = try? EffectCheck(player: player, signed: records[1], selection: nextCue) { _ in
      throw Fault.budget
    }
    held.finish(failed, request: id)
    try capture("26-effect-held", .mixer, preview: held)
    try capture("27-effect-ready", .mixer, preview: .testing(nextCue, UUID()))
    var checkedDesk = RehearsalDesk()
    let checked = try EffectCheck(player: player, signed: records[1], selection: nextCue)
    try checkedDesk.advance(&player, signed: records[1], preview: .ready(checked))
    try capture("28-effect-applied", .mixer, desk: checkedDesk)
    var trial = RecorderTrial()
    func allow(_ scenario: RecorderTrial.Scenario) throws {
      trial.choose(scenario)
      guard let probe = trial.probe else { throw Fault.sequence }
      trial.inspected(RecorderTrial.inspect(scenario.required), id: probe)
      guard trial.canRun else { throw Fault.budget }
    }
    try capture("29-recorder", .mixer, desk: checkedDesk, recorder: trial)
    try allow(.outage)
    trial.start()
    try capture("30-complete", .mixer, desk: checkedDesk, recorder: trial)
    try allow(.full)
    trial.start()
    checkedDesk.masterMuted = false
    try capture("31-gap", .mixer, desk: checkedDesk, recorder: trial)
    trial.choose(.extended)
    try capture("40-storage", .mixer, desk: checkedDesk, recorder: trial)
    trial.rate = .slow
    guard let probe = trial.probe else { throw Fault.sequence }
    trial.inspected(
      RecorderTrial.inspect(RecorderTrial.Scenario.extended.required) { 0 }, id: probe)
    trial.start()
    guard !trial.canRun, trial.run == nil else { throw Fault.budget }
    try capture("41-space-held", .mixer, desk: checkedDesk, recorder: trial)
    try allow(.extended)
    trial.rate = .fast
    trial.start()
    try capture("42-restored", .mixer, desk: checkedDesk, recorder: trial)
    try capture("02-guitar", .guitar, preview: .testing(player.read(records[2]), UUID()))
    try capture("03-vocal", .vocal)
    try capture("04-mixer", .mixer)
    try player.local(slot: player.show.rows[0].id)
    try player.review(snapshot: records[5])
    try capture("05-rejoin", .guitar)
    // Use an isolated Chromium export with a publisher key retrieved before any edits.
    // This test authority is never copied into the Mac bundle.
    let input = dir.deletingLastPathComponent().appendingPathComponent("browser")
    let key = try JSONDecoder().decode(
      [UInt8].self, from: Data(contentsOf: input.appendingPathComponent("publisher.json")))
    let file = input.appendingPathComponent("show.json")
    let bytes = try Data(contentsOf: file)
    var (base, _) = try LocalRehearsal.loadResources()
    func denied<T>(_ test: () throws -> T) throws {
      do { _ = try test() } catch { return }
      throw Fault.identity
    }
    let review = try StudioReview.readFile(file, publisher: Data(key), current: base)
    try denied {
      try StudioReview.readFile(file, publisher: Data(repeating: 1, count: 32), current: base)
    }
    try denied { try player.loadPractice(review) }
    try denied { try StudioReview.select(file, current: base) }
    var altered = try JSONDecoder().decode(SignedDocument.self, from: bytes)
    altered = SignedDocument(
      body: altered.body.replacingOccurrences(of: "Glass", with: "Stone"),
      manifest: altered.manifest,
      signature: altered.signature, publicKey: altered.publicKey)
    try denied {
      try StudioReview(JSONEncoder().encode(altered), publisher: Data(key), current: base)
    }
    try denied {
      try StudioReview(
        Data(repeating: 0, count: StudioReview.limit + 1), publisher: Data(key), current: base)
    }
    guard base.active == nil, base.mode == .prepared, review.source.show.revision == 7 else {
      throw Fault.manifest
    }
    player = base
    try capture("06-export", .guitar, proposal: review)
    try base.soundcheck()
    try base.arm(first: records[0], check: local)
    try denied { try base.loadPractice(review) }
    try player.loadPractice(review)
    let rows = player.show.rows
    guard rows.map(\.bpm) == [104, 92, 96], rows.map(\.guitar) == [15, 50, 15],
      rows.map(\.vocal) == [8, 8, 8]
    else { throw Fault.manifest }
    try denied { try player.choose(slot: rows[1].id, inManifest: base.manifest) }
    try denied { try player.accept(records[0]) }
    guard player.last == nil, player.active?.id == rows[0].id else { throw Fault.stale }
    try player.choose(slot: rows[1].id, inManifest: review.source.manifest)
    guard player.mode == .practice, player.last == nil, player.active?.id == rows[1].id else {
      throw Fault.slot
    }
    try capture("07-practice", .mixer)

    // Reuse the signed responses recorded by the separate three-process test.
    let follow = dir.deletingLastPathComponent().appendingPathComponent("follow")
    func load<T: Decodable>(_ name: String) throws -> T {
      try JSONDecoder().decode(
        T.self, from: Data(contentsOf: follow.appendingPathComponent(name + ".json")))
    }
    let authority: [UInt8] = try load("publisher")
    let trusted = Data(authority)
    func frame(_ name: String) throws -> StageFrame {
      let nonce = name == "snapshot" ? "challenge" : name + "-challenge"
      return try StageFrame(document: load(name), key: trusted, challenge: load(nonce))
    }
    if Bundle.main.url(forResource: "publisher", withExtension: "json") != nil {
      _ = try StudioLink.paired()
    }
    player = try LocalRehearsal.loadResources().0
    let set = try StudioReview.readFile(
      follow.appendingPathComponent("show.json"), publisher: trusted, current: player)
    let waiting = try StudioJoin(review: set, frame: frame("snapshot"))
    let studioPresets = try StudioEffects(set.source)
    var silent = player
    var inputs = LineCheck()
    try denied {
      try silent.join(waiting, confirmed: waiting.frame, check: inputs, effects: studioPresets)
    }
    try denied {
      try silent.join(waiting, confirmed: waiting.frame, check: local, effects: studioPresets)
    }
    inputs.assign(.absent, at: 0)
    inputs.run(for: set.source)
    try denied {
      try silent.join(waiting, confirmed: waiting.frame, check: inputs, effects: studioPresets)
    }
    guard silent.mode == .prepared, silent.session == nil, silent.active == nil else {
      throw Fault.stale
    }
    inputs.assign(.a, at: 0)
    inputs.run(for: set.source)
    try silent.join(waiting, confirmed: waiting.frame, check: inputs, effects: studioPresets)
    let plan = try StudioJoin(review: set, frame: frame("current"))
    var refused = StudioEffectReview()
    refused.start()
    guard let attempt = refused.request else { throw Fault.sequence }
    do {
      _ = try StudioEffects(set.source) { wet in
        if wet == 50 { throw Fault.budget }
        return try Impulse.render(wet: wet).mono
      }
      throw Fault.sequence
    } catch let reason as StudioEffects.Failure {
      refused.finish(.failure(reason), id: attempt, source: set.source)
    }
    guard !refused.ready(for: set.source) else { throw Fault.stale }
    try capture("32-preset-held", .mixer, join: plan, inputs: inputs, effectReview: refused)
    var connecting = inputs
    connecting.begin(for: set.source)
    try capture("08-connect", .guitar, join: plan, inputs: connecting)
    try player.join(plan, confirmed: plan.frame, check: inputs, effects: studioPresets)
    try capture("09-follow", .mixer)
    try player.chooseLocal(player.show.rows[0].id)
    try capture("33-preset-local", .mixer)
    let latest = try frame("latest")
    try player.observe(latest)
    try capture("10-held", .guitar)
    try player.rejoinStudio(reviewed: latest, confirmed: latest)
    let next = try frame("replacement")
    try denied { try player.observe(next) }
    try capture("11-changed", .vocal)
    player = silent
    try capture("12-waiting", .vocal)
    try player.observe(plan.frame)
    guard player.active == nil, player.session?.state == .review else { throw Fault.gap }
    try player.rejoinStudio(reviewed: plan.frame, confirmed: plan.frame)
    player.holdStudio(.offline)
    try capture("13-offline", .guitar)
    var desk = RehearsalDesk()
    desk.draft.feed = .guitarLoss
    desk.draft.mute[1] = true
    try capture("14-pending", .mixer, desk: desk)
    desk.undo()
    desk.draft.feed = .guitarLoss
    desk.apply()
    try capture("15-missing", .mixer, desk: desk)
    desk.draft.feed = .overload
    desk.draft.mute[1] = true
    desk.apply()
    let hit = try desk.request(player.show.rows[1], manifest: player.manifest).render()
    desk.observe(hit)
    desk.draft.feed = .both
    desk.apply()
    try player.observe(latest)
    try capture("16-clip", .mixer, desk: desk)
    desk.clearClip = true
    desk.draft.mute[1] = false
    desk.apply()
    try player.rejoinStudio(reviewed: latest, confirmed: latest)
    try capture("17-restored", .mixer, desk: desk)
    var recovery = try RecoveryDrill(manifest: player.manifest, epoch: player.epoch, desk: desk)
    try capture("22-clock", .mixer, desk: desk, drill: recovery)
    try recovery.interrupt(0)
    try recovery.step()
    try capture("23-held", .mixer, desk: desk, drill: recovery)
    try recovery.checkSource()
    try capture("24-check", .mixer, desk: desk, drill: recovery)
    guard case .review(let token) = recovery.bank.states[0] else { throw Fault.sequence }
    try recovery.restore(token)
    try capture("25-resume", .mixer, desk: desk, drill: recovery)
    player.end()
    guard player.session == nil else { throw Fault.sequence }
    try denied { try player.observe(latest) }
    player = try LocalRehearsal.loadResources().0
    try player.soundcheck()
    var pending = LineCheck()
    pending.assign(.absent, at: 1)
    pending.run(for: player)
    try capture("18-input", .mixer, inputs: pending)
    pending.assign(.a, at: 1)
    pending.assign(.b, at: 0)
    pending.run(for: player)
    try capture("19-swapped", .mixer, inputs: pending)
    try capture("39-timeout", .mixer, inputs: timeout)
    var checking = local
    checking.begin(for: player)
    try capture("20-checked", .guitar, inputs: checking)
    player = try LocalRehearsal.loadResources().0
    let changed = try StudioReview.readFile(
      follow.appendingPathComponent("replacement-show.json"), publisher: trusted, current: player)
    let replacement = try StudioJoin(review: changed, frame: next)
    let replacementEffects = try StudioEffects(changed.source)
    guard changed.source.show.revision > set.source.show.revision,
      changed.source.show.inputs == set.source.show.inputs
    else { throw Fault.identity }
    try denied {
      try player.join(replacement, confirmed: next, check: inputs, effects: replacementEffects)
    }
    guard player.mode == .prepared, player.active == nil, player.session == nil else {
      throw Fault.stale
    }
    try capture("21-stale", .vocal, join: replacement, inputs: inputs)
    inputs.run(for: changed.source)
    try denied {
      try player.join(replacement, confirmed: next, check: inputs, effects: studioPresets)
    }
    guard player.session == nil, player.mode == .prepared else { throw Fault.identity }
    try player.join(replacement, confirmed: next, check: inputs, effects: replacementEffects)
    guard player.mode == .studio, player.active == nil, player.session?.applied == next else {
      throw Fault.identity
    }
    player = try LocalRehearsal.loadResources().0
    let sceneKey = try JSONDecoder().decode(
      [UInt8].self, from: Data(contentsOf: input.appendingPathComponent("scene-publisher.json")))
    let scenes = try StudioReview.readFile(
      input.appendingPathComponent("scene-show.json"), publisher: Data(sceneKey), current: player)
    try player.loadPractice(scenes)
    let songs = player.show.rows
    guard songs.count == 3, songs[1].pin == songs[2].pin, songs[1].id != songs[2].id else {
      throw Fault.slot
    }
    var sceneDesk = RehearsalDesk()
    for (index, screen) in [(1, "34-scene-show"), (2, "35-scene-copy"), (1, "36-scene-return")] {
      try player.choose(slot: songs[index].id, inManifest: player.manifest)
      sceneDesk.bind(player.selectedScene)
      guard sceneDesk.masterMuted, sceneDesk.saved.mute == [index == 1, false],
        sceneDesk.saved.level == [index == 1 ? -18 : 0, -12]
      else { throw Fault.identity }
      try capture(screen, .mixer, desk: sceneDesk)
    }
    // Replay the actual signed read on either side of a controller interruption.
    // Both occurrences have the same title, key and tempo.
    player = try LocalRehearsal.loadResources().0
    let secondKey: [UInt8] = try load("scenes/publisher")
    let signer = Data(secondKey)
    let linked = try StudioReview.readFile(
      follow.appendingPathComponent("scenes/show.json"), publisher: signer, current: player)
    func sceneFrame(_ name: String) throws -> StageFrame {
      try StageFrame(
        document: load("scenes/" + name), key: signer,
        challenge: load("scenes/" + name + "-challenge"))
    }
    let second = try sceneFrame("slot-two")
    let third = try sceneFrame("latest")
    let sceneJoin = try StudioJoin(review: linked, frame: second)
    var lineCheck = LineCheck()
    lineCheck.run(for: linked.source)
    try player.join(
      sceneJoin, confirmed: second, check: lineCheck, effects: StudioEffects(linked.source))
    sceneDesk.bind(player.selectedScene)
    let heldLevels = sceneDesk.saved
    guard player.active?.id == second.slot, heldLevels.level == [0, -12],
      heldLevels.mute == [false, false], player.active?.bpm == 96
    else { throw Fault.identity }
    player.holdStudio(.offline)
    try player.observe(third)
    guard let proposed = player.scene(for: third.slot ?? ""),
      sceneDesk.changes(on: proposed) == ["Guitar -18.0 dB muted"],
      sceneDesk.saved == heldLevels, player.active?.id == second.slot
    else { throw Fault.identity }
    try capture("37-scene-review", .mixer, desk: sceneDesk)
    try player.rejoinStudio(reviewed: third, confirmed: third)
    sceneDesk.bind(player.selectedScene)
    guard player.active?.id == third.slot, player.active?.bpm == 96,
      sceneDesk.saved.level == [-18, -12], sceneDesk.saved.mute == [true, false],
      sceneDesk.masterMuted
    else { throw Fault.identity }
    try capture("38-scene-rejoined", .mixer, desk: sceneDesk)
  }
}
