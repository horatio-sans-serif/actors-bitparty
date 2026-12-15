import Foundation

// Pre-rendered responses are for the silent rehearsal only. Equality by identity
// keeps SwiftUI from comparing sample arrays when faders or visibility change.
struct PresetSignal: Equatable, Sendable {
  let cue: Cue?
  private let manifest, slot: String
  private let epoch: Int
  let wet: [Int]
  let samples: [[Float]]
  private let id = UUID()

  fileprivate init(_ cue: Cue, wet: [Int], samples: [[Float]]) {
    self.cue = cue
    manifest = cue.manifest
    slot = cue.slot
    epoch = cue.epoch
    self.wet = wet
    self.samples = samples
  }
  fileprivate init(manifest: String, epoch: Int, row: Occurrence, samples: [[Float]]) {
    cue = nil
    self.manifest = manifest
    self.epoch = epoch
    slot = row.id
    wet = [row.guitar, row.vocal]
    self.samples = samples
  }
  static func == (lhs: Self, rhs: Self) -> Bool { lhs.id == rhs.id }
  func matches(_ slot: Occurrence, manifest: String, epoch: Int) -> Bool {
    self.slot == slot.id && self.manifest == manifest && self.epoch == epoch
      && wet == [slot.guitar, slot.vocal]
  }
}

struct EffectCheck: Sendable {
  // A shared impulse rings for 50 ms before the simulated switch. Crossfade
  // for exactly five 96-frame blocks. Both responses use the same time base.
  static let boundary = 25 * MediaFixture.frames
  static let overlap = 5 * MediaFixture.frames
  let prepared: PresetSignal
  let selection: Cue
  let transition: [[Float]]
  let changed: [Bool]
  private let prior: Cue?
  private let owner: Data
  private let digest: String

  fileprivate static func validated(_ preset: Int, render: (Int) throws -> [Float]) throws
    -> [Float]
  {
    try Task.checkCancellation()
    guard (0...100).contains(preset) else { throw Fault.payload }
    let signal = try render(preset)
    guard signal.count == MediaFixture.rate, signal.allSatisfy({ $0.isFinite && abs($0) < 1 }),
      signal.contains(where: { $0 != 0 })
    else { throw Fault.payload }
    return signal
  }

  // Both the built-in preview and Studio test the actual samples at the switch.
  fileprivate static func blend(_ old: [Float], _ new: [Float]) throws -> [Float] {
    var fade = [Float]()
    fade.reserveCapacity(overlap)
    for k in 0..<overlap {
      let frame = boundary + k
      let mix = Float(k + 1) / Float(overlap)
      let value = old[frame] * (1 - mix) + new[frame] * mix
      guard value.isFinite && abs(value) < 1 else { throw Fault.payload }
      fade.append(value)
    }
    return fade
  }

  init(
    player: Player, signed: SignedDocument, selection: Cue,
    render: (Int) throws -> [Float] = { try Impulse.render(wet: $0).mono }
  ) throws {
    guard player.mode == .armed || player.mode == .live,
      player.nextSequence == selection.sequence, try player.read(signed) == selection,
      let next = player.show.rows.first(where: { $0.id == selection.slot })
    else { throw Fault.stale }
    let wet = [next.guitar, next.vocal]
    let before = player.active.map { [$0.guitar, $0.vocal] } ?? wet
    var cache = [Int: [Float]]()
    for preset in before + wet where cache[preset] == nil {
      cache[preset] = try Self.validated(preset, render: render)
    }
    var nextSignals = [[Float]]()
    var tested = [[Float]]()
    for i in wet.indices {
      guard let old = cache[before[i]], let new = cache[wet[i]] else { throw Fault.payload }
      nextSignals.append(new)
      if before[i] == wet[i] {
        tested.append(new)
        continue
      }
      var signal = new
      for frame in 0..<Self.boundary { signal[frame] = old[frame] }
      signal.replaceSubrange(
        Self.boundary..<(Self.boundary + Self.overlap), with: try Self.blend(old, new))
      tested.append(signal)
    }
    prepared = PresetSignal(selection, wet: wet, samples: nextSignals)
    self.selection = selection
    transition = tested
    changed = wet.indices.map { before[$0] != wet[$0] }
    prior = player.last
    owner = player.owner
    digest = signed.manifest
  }

  func commit(to player: inout Player, signed: SignedDocument, selection: Cue) throws {
    guard player.owner == owner, player.last == prior, player.nextSequence == selection.sequence,
      selection == prepared.cue, signed.manifest == digest,
      try player.read(signed) == selection
    else { throw Fault.stale }
    guard try player.accept(signed) else { throw Fault.sequence }
  }
}

// Distinguish completion from a selection. A retry gets a new request ID even
// for the same song. A late result can only replace its own pending request.
enum CuePreparation: Sendable {
  case testing(Cue, UUID)
  case ready(EffectCheck)
  case failed(Cue)

  var cue: Cue {
    switch self {
    case .testing(let cue, _), .failed(let cue): return cue
    case .ready(let checked): return checked.selection
    }
  }
  var request: UUID? {
    if case .testing(_, let id) = self { return id }
    return nil
  }
  var check: EffectCheck? {
    if case .ready(let value) = self { return value }
    return nil
  }
  var status: String {
    switch self {
    case .testing: return "Checking effects…"
    case .failed: return "Effects held. Retry preview."
    case .ready(let prepared):
      return prepared.changed.contains(true) ? "Effects ready · 10 ms test fade" : "Effects ready"
    }
  }
  mutating func finish(_ result: EffectCheck?, request id: UUID) {
    guard request == id else { return }
    if let result, result.prepared.cue == cue { self = .ready(result) } else { self = .failed(cue) }
  }
}

// Bound to one verified publication. Wet settings are integers in 0...100,
// so a show retains at most 101 one-second mono responses per consumer.
struct StudioEffects: Sendable {
  struct Failure: Error, Equatable {
    let role: String
    let wet: Int
    var message: String { "\(role) reverb \(wet)% failed." }
  }
  private let owner: Data
  private let manifest: String
  private let revision, epoch: Int
  private let cache: [Int: [Float]]
  var count: Int { cache.count }

  init(_ source: Player, render: (Int) throws -> [Float] = { try Impulse.render(wet: $0).mono })
    throws
  {
    guard source.mode == .prepared else { throw Fault.stale }
    var bank = [Int: [Float]]()
    for row in source.show.rows {
      for (i, preset) in [row.guitar, row.vocal].enumerated() where bank[preset] == nil {
        do {
          bank[preset] = try EffectCheck.validated(preset, render: render)
        } catch is CancellationError { throw CancellationError() } catch {
          throw Failure(role: InputPlan.duo.lines[i].role, wet: preset)
        }
      }
    }
    owner = source.owner
    manifest = source.manifest
    revision = source.show.revision
    epoch = source.epoch
    cache = bank
  }
  func matches(_ source: Player) -> Bool {
    source.owner == owner && source.manifest == manifest
      && source.show.revision == revision && source.epoch == epoch
  }
  func signal(for row: Occurrence, in player: Player, cue: Cue?, previous: PresetSignal?) throws
    -> PresetSignal
  {
    guard matches(player), let pinned = player.show.rows.first(where: { $0.id == row.id }),
      pinned.guitar == row.guitar, pinned.vocal == row.vocal
    else { throw Fault.manifest }
    let wet = [row.guitar, row.vocal]
    var responses = [[Float]]()
    for (i, preset) in wet.enumerated() {
      guard let response = cache[preset] else { throw Fault.payload }
      if let previous, previous.wet[i] != preset {
        _ = try EffectCheck.blend(previous.samples[i], response)
      }
      responses.append(response)
    }
    if let cue {
      guard cue.slot == row.id, cue.manifest == manifest, cue.epoch == epoch,
        cue.revision == revision, cue.sequence > 0
      else { throw Fault.stale }
      return PresetSignal(cue, wet: wet, samples: responses)
    }
    return PresetSignal(manifest: manifest, epoch: epoch, row: row, samples: responses)
  }
}

// Only the current review may publish its async result. Cancel and Retry
// retire the old request even if they are immediately followed by the same show.
struct StudioEffectReview {
  private(set) var request: UUID?
  private(set) var effects: StudioEffects?
  private(set) var failure: StudioEffects.Failure?
  mutating func start() {
    self = Self()
    request = UUID()
  }
  mutating func finish(
    _ outcome: Result<StudioEffects, StudioEffects.Failure>,
    id: UUID, source: Player
  ) {
    guard id == request else { return }
    request = nil
    switch outcome {
    case .success(let checked): if checked.matches(source) { effects = checked }
    case .failure(let reason): failure = reason
    }
  }
  func ready(for source: Player) -> Bool { effects?.matches(source) == true }
}
