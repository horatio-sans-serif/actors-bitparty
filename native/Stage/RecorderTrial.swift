import CryptoKit
import Foundation

// Short local rehearsal. Snapshot counters come from actual sealed files.
// Only this worker creates temporary state. The UI never holds audio or keys.
struct RecorderTrial: Sendable {
  enum Scenario: String, CaseIterable, Sendable {
    case outage = "Connection loss"
    case full = "Full buffer"
  }
  struct Reading: Equatable, Sendable {
    let pending, free, confirmed: Int
    let gaps: [Range<Int>]
    init(_ spool: Spool) {
      let size = Spool.bytes + 28
      pending = spool.pendingBytes / size * 5
      free = (spool.limit - spool.pendingBytes) / size * 5
      confirmed = spool.entries.filter(\.confirmed).count * 5
      gaps = spool.entries.filter { $0.gap != nil }.map {
        let first = $0.startFrame / MediaFixture.rate
        return first..<(first + $0.frames / MediaFixture.rate)
      }
    }
  }
  struct Report: Sendable {
    let readings: [Reading]
    let peak: Float
    let validSeconds: Int
    let complete: Bool
  }
  private(set) var selection: Scenario?
  private(set) var run: UUID?
  private(set) var report: Report?
  private(set) var failed = false

  mutating func choose(_ selection: Scenario) {
    self.selection = selection
    run = nil
    report = nil
    failed = false
  }
  mutating func start() {
    guard selection != nil, run == nil else { return }
    report = nil
    failed = false
    run = UUID()
  }
  mutating func finish(_ value: Report?, id: UUID) {
    guard run == id else { return }
    report = value
    failed = value == nil
    run = nil
  }

  static func measure(_ scenario: Scenario, _ plan: Soundcheck) throws -> Report {
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: dir) }
    let key = SymmetricKey(size: .bits256)
    let capacity = scenario == .full ? 1 : 3
    var store = try Spool(
      root: dir, gig: plan.manifest, key: key,
      limit: capacity * (Spool.bytes + 28))
    let lines = InputPlan.duo.lines.map { $0.line(manifest: plan.manifest, epoch: plan.epoch) }
    var mix = try RenderMix(lines: lines, pan: [-1, 1])
    try mix.recall(db: plan.controls.level.map(Float.init))
    for i in lines.indices { try mix.setMute(plan.controls.mute[i], at: i) }
    mix.masterMuted = plan.masterMuted
    let signals = try plan.signal?.samples ?? plan.wet.map { try Impulse.render(wet: $0).mono }
    let n = MediaFixture.frames
    var input = Array(repeating: Float(0), count: n * 2)
    var left = Array(repeating: Float(0), count: n)
    var right = left
    var peak: Float = 0
    func render() {
      input.withUnsafeBufferPointer { block in
        left.withUnsafeMutableBufferPointer { l in
          right.withUnsafeMutableBufferPointer { r in
            mix.render(input: block, present: plan.controls.feed.mask, output: l, right: r)
          }
        }
      }
    }
    render()
    var summaries = [Reading]()
    var digests = [String]()
    for sequence in 0..<3 {
      var pcm = Data(capacity: Spool.bytes)
      for cursor in stride(from: 0, to: Spool.frames, by: n) {
        try Task.checkCancellation()
        let offset = cursor % MediaFixture.rate
        for i in lines.indices {
          input.replaceSubrange((i * n)..<((i + 1) * n), with: signals[i][offset..<(offset + n)])
        }
        if plan.controls.feed == .overload && offset == 0 { input[0] = 1.1 }
        render()
        for j in 0..<n {
          for sample in [left[j], right[j]] {
            peak = max(peak, abs(sample))
            let word = Int32(clamping: min(8_388_607, Int((sample * 8_388_608).rounded())))
            pcm.append(UInt8(truncatingIfNeeded: word >> 16))
            pcm.append(UInt8(truncatingIfNeeded: word >> 8))
            pcm.append(UInt8(truncatingIfNeeded: word))
          }
        }
      }
      digests.append(checksum(pcm))
      do { try store.append(pcm, sequence: sequence) } catch Fault.budget {
        guard scenario == .full, sequence == 1, store.entries.last?.gap != nil else {
          throw Fault.budget
        }
      }
      if sequence == 1 {
        summaries.append(Reading(store))
        try store.upload(0)
      }
    }
    summaries.append(Reading(store))
    for item in store.entries where item.gap == nil && !item.confirmed {
      try Task.checkCancellation()
      try store.upload(item.sequence)
    }
    let archive = try store.finish(expectedFrames: 15 * MediaFixture.rate)
    var valid = 0
    try archive.visit { item, bytes in
      if let bytes {
        guard checksum(bytes) == digests[item.sequence] else { throw Fault.checksum }
        valid += item.frames
      }
    }
    summaries.append(Reading(store))
    return Report(
      readings: summaries, peak: peak,
      validSeconds: valid / MediaFixture.rate, complete: archive.complete)
  }
}
