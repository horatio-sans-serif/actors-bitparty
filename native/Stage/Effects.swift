import Foundation

// Pre-rendered responses are for the silent rehearsal only. Equality by identity
// keeps SwiftUI from comparing sample arrays when faders or visibility change.
struct PresetSignal: Equatable, Sendable {
  let cue: Cue
  let wet: [Int]
  let samples: [[Float]]
  private let id = UUID()

  fileprivate init(_ cue: Cue, wet: [Int], samples: [[Float]]) {
    self.cue = cue
    self.wet = wet
    self.samples = samples
  }
  static func == (lhs: Self, rhs: Self) -> Bool { lhs.id == rhs.id }
  func matches(_ slot: Occurrence, manifest: String, epoch: Int) -> Bool {
    cue.slot == slot.id && cue.manifest == manifest && cue.epoch == epoch
      && wet == [slot.guitar, slot.vocal]
  }
}

struct EffectCheck: Sendable {
  // A shared impulse rings for 50 ms before the simulated switch. Crossfade
  // for exactly five 96-frame blocks. Both responses use the same time base.
  static let boundary = 25 * MediaFixture.frames
  static let overlap = 5 * MediaFixture.frames
  let prepared: PresetSignal
  let transition: [[Float]]
  let changed: [Bool]
  private let prior: Cue?
  private let owner: Data
  private let digest: String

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
      try Task.checkCancellation()
      guard (0...100).contains(preset) else { throw Fault.payload }
      let signal = try render(preset)
      guard signal.count == MediaFixture.rate, signal.allSatisfy({ $0.isFinite && abs($0) < 1 }),
        signal.contains(where: { $0 != 0 })
      else { throw Fault.payload }
      cache[preset] = signal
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
      for k in 0..<Self.overlap {
        let frame = Self.boundary + k
        let mix = Float(k + 1) / Float(Self.overlap)
        signal[frame] = old[frame] * (1 - mix) + new[frame] * mix
        guard signal[frame].isFinite && abs(signal[frame]) < 1 else { throw Fault.payload }
      }
      tested.append(signal)
    }
    prepared = PresetSignal(selection, wet: wet, samples: nextSignals)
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
    case .ready(let checked): return checked.prepared.cue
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
