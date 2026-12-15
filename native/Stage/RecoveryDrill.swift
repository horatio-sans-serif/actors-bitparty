import Foundation

// Manual, step-by-step simulation. Each action advances both synthetic clocks.
// No elapsed wall time, microphone, device route or speaker is involved.
struct RecoveryDrill {
  private struct Pilot {
    let source: ClockSource
    let origin: Int
    let rate, delay: Double
    var index: UInt32 = 0

    mutating func packet(reset: Bool = false, timed: Bool = true) throws -> ClockSource.Packet {
      let n = MediaFixture.frames
      let first = Int(index) * n
      let stamp = Double(origin) + Double(first) / rate + delay
      let samples = (0..<n).map { frame -> Int32 in
        let time = Double(origin) + Double(first + frame) / rate
        return Int32((2_097_152 * sin(2 * Double.pi * time / 384)).rounded())
      }
      defer { index += 1 }
      return try source.seal(
        index: index, samples: samples,
        marker: timed ? stamp - (reset ? Double(MediaFixture.rate) : 0) : nil)
    }
  }

  private let delays: [Double] = [3, 14]
  private let rates = [1.00018, 0.99985]
  private var pilots: [Pilot?] = [nil, nil]
  private(set) var bank: ClockedMixer
  private(set) var mix: RenderMix
  private(set) var left = Array(repeating: Float(0), count: MediaFixture.frames)
  private(set) var right = Array(repeating: Float(0), count: MediaFixture.frames)
  private(set) var target: Int?

  init(manifest: String, epoch: Int, desk: RehearsalDesk) throws {
    let lines = InputPlan.duo.lines.map { $0.line(manifest: manifest, epoch: epoch) }
    bank = try ClockedMixer(lines: lines, delays: delays)
    mix = try RenderMix(lines: lines, pan: [-1, 1])
    try mix.recall(db: desk.saved.level.map(Float.init))
    for i in lines.indices {
      try mix.setMute(desk.saved.mute[i], at: i)
      try start(i)
    }
    mix.masterMuted = desk.masterMuted
    try step()
    for i in lines.indices {
      guard case .review(let token) = bank.states[i] else { throw Fault.stale }
      try bank.approve(token, at: i)
    }
    try step()
    try step()
  }

  private mutating func start(_ i: Int) throws {
    let source = try bank.begin(at: i, expected: bank.lines[i])
    pilots[i] = Pilot(source: source, origin: bank.frame, rate: rates[i], delay: delays[i])
  }

  mutating func step(omitTimingOn i: Int? = nil) throws {
    for j in bank.lines.indices {
      while let clock = bank.clock(at: j), clock.buffered < 3 * MediaFixture.frames {
        guard let packet = try pilots[j]?.packet(timed: j != i) else { throw Fault.identity }
        do { try bank.accept(packet, at: j) } catch {
          guard case .held = bank.states[j] else { throw error }
        }
      }
    }
    bank.advance()
    if let held = bank.states.firstIndex(where: { state in
      if case .held = state { return true }
      return false
    }) {
      target = held
    }
    try bank.render(&mix, left: &left, right: &right)
  }

  mutating func interrupt(_ i: Int) throws {
    guard bank.lines.indices.contains(i), bank.states[i] == .playing,
      let reset = try pilots[i]?.packet(reset: true)
    else { throw Fault.sequence }
    do {
      try bank.accept(reset, at: i)
      throw Fault.sequence
    } catch Fault.stale {
      guard bank.states[i] == .held(.stale) else { throw Fault.sequence }
    }
    try step()
  }
  mutating func checkSource() throws {
    guard let i = target, case .held = bank.states[i] else { throw Fault.sequence }
    try start(i)
    try step()
  }
  mutating func restore(_ token: UUID) throws {
    guard let i = target else { throw Fault.slot }
    try bank.approve(token, at: i)
    try step()
  }
}
