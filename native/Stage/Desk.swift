import Foundation

// Local synthetic signal selection is independent of Studio and never opens a route.
enum TestFeed: String, CaseIterable, Sendable {
  case both = "Both inputs"
  case guitarLoss = "Lose guitar"
  case vocalLoss = "Lose vocal"
  case overload = "Guitar overload"

  var mask: UInt16 {
    switch self {
    case .both, .overload: return 3
    case .guitarLoss: return 2
    case .vocalLoss: return 1
    }
  }
}

struct TestControls: Equatable, Sendable {
  var level: [Double] = [-12, -12]
  var mute = [false, false]
  var feed: TestFeed = .both
}

struct TestMeters: Sendable {
  var input: [Float] = [0, 0]
  var post: [Float] = [0, 0]
  var clip = [false, false]
  var absent = [false, false]
  var program: Float = 0
}

struct Soundcheck: Equatable, Sendable {
  let manifest: String
  let epoch: Int
  let wet: [Int]
  let controls: TestControls
  let masterMuted: Bool
  let signal: PresetSignal?

  // Run one second through the shared renderer. Warm the faders and master on silence.
  func render() throws -> TestMeters {
    let channels = InputPlan.duo.lines.map { $0.line(manifest: manifest, epoch: epoch) }
    var renderer = try RenderMix(lines: channels)
    try renderer.recall(db: controls.level.map(Float.init))
    for i in 0..<2 { try renderer.setMute(controls.mute[i], at: i) }
    renderer.masterMuted = masterMuted
    let pulses = try signal?.samples ?? wet.map { try Impulse.render(wet: $0).mono }
    let n = MediaFixture.frames
    var block = Array(repeating: Float(0), count: n * 2)
    var bus = Array(repeating: Float(0), count: n)
    func step() {
      block.withUnsafeBufferPointer { incoming in
        bus.withUnsafeMutableBufferPointer { output in
          renderer.render(input: incoming, present: controls.feed.mask, output: output)
        }
      }
    }
    step()
    var meters = TestMeters()
    for offset in stride(from: 0, to: MediaFixture.rate, by: n) {
      try Task.checkCancellation()
      for i in 0..<2 {
        block.replaceSubrange((i * n)..<((i + 1) * n), with: pulses[i][offset..<(offset + n)])
      }
      if controls.feed == .overload && offset == 0 { block[0] = 1.1 }
      step()
      for i in 0..<2 {
        let line = renderer.strips[i]
        meters.input[i] = max(meters.input[i], line.peak)
        meters.post[i] = max(meters.post[i], line.postPeak)
        meters.absent[i] = line.missing
        meters.clip[i] = line.clip
      }
      for x in bus { meters.program = max(meters.program, abs(x)) }
    }
    return meters
  }
}

struct SceneSelection: Equatable {
  struct Setting: Equatable {
    let gain: Double
    let mute: Bool
    let gainSource, muteSource: String
  }
  let manifest: String
  let epoch: Int
  let slot: String
  let lines: [Setting]
}

extension Player {
  var selectedScene: SceneSelection? {
    guard let slot = active?.id else { return nil }
    return scene(for: slot)
  }
  func scene(for slot: String) -> SceneSelection? {
    guard let mix = show.mix, show.rows.contains(where: { $0.id == slot }) else { return nil }
    let lines = InputPlan.duo.lines.map { line in
      let patch = mix.slots[slot]?[line.id]
      let base = mix.defaults[line.id]
      return SceneSelection.Setting(
        gain: Double(patch?.gainTenthsDb ?? base?.gainTenthsDb ?? -120) / 10,
        mute: patch?.mute ?? base?.mute ?? false,
        gainSource: patch?.gainTenthsDb != nil
          ? "Occurrence" : base?.gainTenthsDb != nil ? "Show" : "Safe",
        muteSource: patch?.mute != nil ? "Occurrence" : base?.mute != nil ? "Show" : "Safe")
    }
    return SceneSelection(manifest: manifest, epoch: epoch, slot: slot, lines: lines)
  }
}

struct RehearsalDesk {
  private(set) var scene: SceneSelection?
  var draft = TestControls()
  private(set) var saved = TestControls()
  private(set) var prepared: PresetSignal?
  var masterMuted = true
  private(set) var clip = [false, false]
  var clearClip = false
  var pending: Bool { draft != saved || clearClip }

  // A cue changes only the line controls. Do not clear clip holds, change the
  // operator's master switch, or apply pending test-feed changes on a cue.
  mutating func bind(_ selection: SceneSelection?) {
    guard selection != scene else { return }
    scene = selection
    undo()
    if selection != nil {
      stageRecall()
    } else {
      draft.level = TestControls().level
      draft.mute = TestControls().mute
    }
    apply()
  }
  mutating func stageRecall() {
    guard let scene else { return }
    draft.level = scene.lines.map(\.gain)
    draft.mute = scene.lines.map(\.mute)
  }
  func changes(on selection: SceneSelection) -> [String] {
    guard selection != scene else { return [] }
    return selection.lines.enumerated().compactMap { i, line in
      guard line.gain != saved.level[i] || line.mute != saved.mute[i] else { return nil }
      let label = InputPlan.duo.lines[i].role
      let status = line.mute ? "muted" : "unmuted"
      return label + " " + String(format: "%.1f dB", line.gain) + " " + status
    }
  }
  var hasLocalLevels: Bool {
    guard let scene else { return false }
    return draft.level != scene.lines.map(\.gain) || draft.mute != scene.lines.map(\.mute)
  }

  mutating func apply() {
    saved = draft
    if clearClip { clip = [false, false] }
    clearClip = false
  }
  mutating func undo() {
    draft = saved
    clearClip = false
  }
  mutating func observe(_ meters: TestMeters) {
    for i in 0..<2 where meters.clip[i] { clip[i] = true }
  }
  mutating func advance(_ player: inout Player, signed: SignedDocument, preview: CuePreparation)
    throws
  {
    guard let checked = preview.check else { throw Fault.stale }
    try checked.commit(to: &player, signed: signed, selection: preview.cue)
    prepared = checked.prepared
  }
  mutating func clearPreview() { prepared = nil }

  func request(
    _ slot: Occurrence, manifest: String, epoch: Int = 1,
    studio: PresetSignal? = nil
  ) -> Soundcheck {
    let checked = studio ?? prepared
    return Soundcheck(
      manifest: manifest, epoch: epoch, wet: [slot.guitar, slot.vocal], controls: saved,
      masterMuted: masterMuted,
      signal: checked?.matches(slot, manifest: manifest, epoch: epoch) == true ? checked : nil)
  }
}
