import CryptoKit
import Foundation

// Fixed-format software rehearsal. The queue and simulated receiver share
// one temporary volume. Leave spare space for the index and atomic copies.
struct RecorderTrial: Sendable {
  enum Scenario: String, CaseIterable, Sendable {
    case outage = "Connection loss"
    case full = "Full buffer"
    case extended = "20 min offline"

    var segments: Int { self == .extended ? 240 : 3 }
    var queueSlots: Int { self == .full ? 1 : segments }
    var limit: Int { queueSlots * Spool.sealedBytes }
    var audioBytes: Int { segments * Spool.sealedBytes }
    var spare: Int { max(2 * Spool.sealedBytes, (audioBytes + 4) / 5) }
    var required: Int { audioBytes + spare }
    var queued: Int { self == .extended ? segments : min(2, queueSlots) }

    // A projection for capture continuing during reconnection. The temporary
    // receiver itself has no network model and never reports a link speed.
    func catchUpSeconds(bitsPerSecond rate: Int) -> Int? {
      let bits = Spool.sealedBytes * 8
      let seconds = Spool.seconds
      guard rate > bits / seconds else { return nil }
      if rate > Int.max / seconds { return 1 }
      let surplus = rate * seconds - bits
      return 1 + (queued * bits * seconds - 1) / surplus
    }
  }

  enum Rate: Int, CaseIterable, Sendable {
    case slow = 1
    case medium = 3
    case fast = 5
  }
  var rate = Rate.fast
  enum Space: Error, Sendable { case enough, short, unknown }
  static func available() -> Int? {
    let fs = FileManager.default
    let attributes = try? fs.attributesOfFileSystem(forPath: fs.temporaryDirectory.path)
    return (attributes?[.systemFreeSize] as? NSNumber)?.intValue
  }

  static func inspect(_ minimum: Int, using read: () -> Int? = available) -> Space {
    let first = read()
    let second = read()
    guard let first, let second, first >= 0, second >= 0 else { return .unknown }
    return min(first, second) >= minimum ? .enough : .short
  }

  enum Watermark: String, Sendable {
    case ready = "Ready"
    case low = "Low"
    case full = "Full"
  }
  struct Reading: Equatable, Sendable {
    let pending, free, confirmed: Int
    let gaps: [Range<Int>]
    var watermark: Watermark {
      free == 0 ? .full : pending > 0 && free <= Spool.seconds ? .low : .ready
    }
    init(_ spool: Spool) {
      let size = Spool.sealedBytes
      pending = spool.pendingBytes / size * Spool.seconds
      free = max(0, spool.limit - spool.pendingBytes) / size * Spool.seconds
      confirmed = spool.entries.filter(\.confirmed).count * Spool.seconds
      gaps = spool.entries.filter { $0.gap != nil }.map {
        let first = $0.startFrame / MediaFixture.rate
        return first..<(first + $0.frames / MediaFixture.rate)
      }
    }
  }
  struct Report: Sendable {
    let scenario: Scenario
    let readings: [Reading]
    let sizes: [Int]
    let uniqueLoops: Int
    let peak: Float
    let validSeconds: Int
    let complete: Bool
  }
  private(set) var selection: Scenario?
  private(set) var probe: UUID?
  private(set) var space: Space?
  private(set) var run: UUID?
  private(set) var report: Report?
  private(set) var failed = false
  var canRun: Bool { selection != nil && space == .enough && probe == nil && run == nil }

  mutating func choose(_ selection: Scenario) {
    self.selection = selection
    run = nil
    space = nil
    probe = UUID()
    report = nil
    failed = false
  }
  mutating func inspected(_ result: Space, id: UUID) {
    guard probe == id else { return }
    space = result
    probe = nil
  }
  mutating func start() {
    guard canRun else { return }
    report = nil
    failed = false
    run = UUID()
  }
  mutating func finish(_ value: Report?, id: UUID, problem: Space? = nil) {
    guard run == id else { return }
    if let problem { space = problem }
    report = problem == nil && value?.scenario == selection ? value : nil
    failed = report == nil
    run = nil
  }

  static func measure(
    _ scenario: Scenario, _ plan: Soundcheck, using read: () -> Int? = available
  ) throws -> Report {
    func verifySpace(_ minimum: Int) throws {
      try Task.checkCancellation()
      let space = inspect(minimum, using: read)
      guard space == .enough else { throw space }
    }
    try verifySpace(scenario.required)
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: dir) }
    let key = SymmetricKey(size: .bits256)
    func open() throws -> Spool {
      try Spool(root: dir, gig: plan.manifest, key: key, limit: scenario.limit)
    }
    var store = try open()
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
    // The long test starts the generated stereo loop one block later per
    // segment, so a different index should have different active audio.
    func renderLoop() throws -> Data {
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
      return pcm
    }

    let loop = try renderLoop()
    var sizes = [Int]()
    for sequence in 0..<scenario.segments {
      try verifySpace(scenario.spare + Spool.sealedBytes)
      let shift = scenario == .extended ? sequence * n * 6 : 0
      let pcm = shift == 0 ? loop : Data(loop.dropFirst(shift)) + loop.prefix(shift)
      digests.append(checksum(pcm))
      do { try store.append(pcm, sequence: sequence) } catch Fault.budget {
        guard scenario == .full, sequence == 1, store.entries.last?.gap != nil else {
          throw Fault.budget
        }
      }
      guard let entry = store.entries.last else { throw Fault.gap }
      if entry.gap == nil {
        let url = store.local.appendingPathComponent(entry.identifier)
        let file = try url.resourceValues(forKeys: [.fileSizeKey])
        guard let bytes = file.fileSize, bytes == entry.bytes, bytes == Spool.sealedBytes
        else { throw Fault.checksum }
        sizes.append(bytes)
      }
      if scenario != .extended && sequence == 1 {
        summaries.append(Reading(store))
        try verifySpace(scenario.spare)
        try store.upload(0)
      }
    }
    if scenario == .extended {
      let snapshot = Reading(store)
      guard snapshot.pending == 1200, snapshot.confirmed == 0, snapshot.gaps.isEmpty,
        store.pendingBytes == scenario.limit
      else { throw Fault.gap }
      summaries.append(snapshot)
      let before = store.entries
      store = try open()
      guard store.entries == before, Reading(store) == snapshot else { throw Fault.gap }
      try verifySpace(scenario.spare)
      try store.upload(0)
    }
    summaries.append(Reading(store))
    for item in store.entries where item.gap == nil && !item.confirmed {
      try verifySpace(scenario.spare)
      try store.upload(item.sequence)
    }
    try verifySpace(scenario.spare)
    let archive = try store.finish(expectedFrames: scenario.segments * Spool.frames)
    var valid = 0
    try archive.visit { item, bytes in
      try Task.checkCancellation()
      if let bytes {
        guard checksum(bytes) == digests[item.sequence] else { throw Fault.checksum }
        valid += item.frames
      }
    }
    summaries.append(Reading(store))
    return Report(
      scenario: scenario, readings: summaries, sizes: sizes, uniqueLoops: Set(digests).count,
      peak: peak,
      validSeconds: valid / MediaFixture.rate, complete: archive.complete)
  }
}
