import Foundation

func checkRecovery(_ gig: String) throws {
  let n = MediaFixture.frames
  let lines = InputPlan.duo.lines.map { $0.line(manifest: gig, epoch: 7) }
  let pulse = Array(repeating: Int32(2_097_152), count: n)
  var bank = try ClockedMixer(lines: lines, delays: [3, 14])
  func qualify(_ source: ClockSource, at origin: Int, from index: Int = 0) throws {
    for k in index..<(index + 3) {
      let packet = try source.seal(
        index: UInt32(k), samples: pulse,
        marker: Double(origin + k * n + 3))
      try bank.accept(packet, at: 0)
    }
    bank.advance()
  }
  try reject { try bank.begin(at: 0, expected: lines[1]) }
  let old = try bank.begin(at: 0, expected: lines[0])
  let replay = try old.seal(index: 0, samples: pulse, marker: 3)
  try qualify(old, at: 0)
  guard case .review(let expired) = bank.states[0] else { throw Fault.gap }
  let now = bank.frame
  let current = try bank.begin(at: 0, expected: lines[0])
  let good = try current.seal(index: 0, samples: pulse, marker: Double(now + 3))
  var badAudio = good.audio
  badAudio[20] ^= 1
  for packet in [
    replay, ClockSource.Packet(index: 0, audio: badAudio, marker: good.marker, tag: good.tag),
    ClockSource.Packet(index: 0, audio: good.audio, marker: nil, tag: good.tag),
    ClockSource.Packet(index: 0, audio: good.audio, marker: 3, tag: good.tag),
    ClockSource.Packet(index: 65536, audio: good.audio, marker: good.marker, tag: good.tag),
  ] {
    try reject { try bank.accept(packet, at: 0) }
    try check(bank.clock(at: 0)?.written == 0 && bank.states[0] == .checking)
  }
  try bank.accept(good, at: 0)
  try reject { try bank.accept(good, at: 0) }
  for k in 1...2 {
    try bank.accept(current.seal(index: UInt32(k), samples: pulse, marker: nil), at: 0)
  }
  bank.advance()
  try check(bank.states[0] == .checking && bank.present == 0)
  try reject { try bank.approve(expired, at: 0) }
  try qualify(current, at: now, from: 3)
  guard case .review(let fresh) = bank.states[0] else { throw Fault.stale }
  try check(fresh != expired && bank.present == 0)
  try reject { try bank.approve(expired, at: 0) }
  try reject { try bank.approve(fresh, at: 1) }
  try result(
    "rejoinIdentity",
    [
      "rejectedPackets": 6, "routeSwapRejected": true,
      "expiredReviewRejected": true, "wrongStripRejected": true,
    ])

  for _ in 0..<5 { bank.advance() }
  try check(bank.states[0] == .held(.gap) && bank.present == 0)
  try reject { try bank.approve(fresh, at: 0) }
  let backdated = try bank.begin(at: 0, expected: lines[0])
  try reject { try bank.accept(backdated.seal(index: 0, samples: pulse, marker: 3), at: 0) }
  try check(bank.states[0] == .held(.identity))
  let fast = try bank.begin(at: 0, expected: lines[0])
  let base = bank.frame + 3
  try bank.accept(fast.seal(index: 0, samples: pulse, marker: Double(base)), at: 0)
  try reject {
    try bank.accept(fast.seal(index: 1, samples: pulse, marker: Double(base + 94)), at: 0)
  }
  try check(bank.states[0] == .held(.budget))

  var desk = RehearsalDesk()
  desk.masterMuted = false
  desk.draft.level = [-3, -9]
  desk.apply()
  var compared = 0
  var stable = 0
  var ramps = 0
  for i in 0...1 {
    let j = 1 - i
    var drill = try RecoveryDrill(manifest: gig, epoch: 7, desk: desk)
    var reference = try RecoveryDrill(manifest: gig, epoch: 7, desk: desk)
    func bus(_ d: RecoveryDrill, _ side: Int) -> [Float] { side == 0 ? d.left : d.right }
    func compare() throws {
      try reference.step()
      try check(drill.bank.frame == reference.bank.frame)
      try check(bus(drill, j) == bus(reference, j) && bus(drill, j).contains { $0 != 0 })
      try check(drill.bank.clock(at: j)?.position == reference.bank.clock(at: j)?.position)
      try check(drill.mix.strips.map(\.line) == lines && !drill.mix.masterMuted)
      try check(drill.mix.strips.map(\.desired) == reference.mix.strips.map(\.desired))
      compared += n
    }
    func silence() throws {
      try compare()
      try check(bus(drill, i).allSatisfy { $0 == 0 })
      try check(drill.mix.strips[i].missing && !drill.mix.strips[j].missing)
      stable += n
    }
    func verifyRamp(_ last: Float?) throws {
      try compare()
      let levels = bus(drill, i)
      let gain = reference.mix.strips[i].desired
      for k in levels.indices {
        let fraction = Float(k + 1) / Float(n)
        let sample = last ?? drill.bank.block[i * n + k]
        let expected = sample * gain * (last == nil ? fraction : 1 - fraction)
        try check(abs(levels[k] - expected) < 0.0000001)
      }
      try check(levels.contains { abs($0) > 0.001 })
      ramps += 1
    }
    // Omit only timing for one source. Audio from that sender stays valid.
    for _ in 0..<510 {
      let prior = drill.mix.strips[i].last
      try drill.step(omitTimingOn: i)
      if drill.bank.states[i] == .held(.stale) {
        try verifyRamp(prior)
        break
      }
      try compare()
    }
    try check(drill.bank.states[i] == .held(.stale))
    try drill.step()
    try silence()
    try drill.checkSource()
    try silence()
    guard case .review(let token) = drill.bank.states[i] else { throw Fault.stale }
    let first = drill.bank.clock(at: i)?.outputFrames
    for _ in 0..<40 {
      try drill.step()
      try silence()
    }
    try check(drill.bank.clock(at: i)?.outputFrames == (first ?? 0) + n * 40)
    try check(abs((drill.bank.clock(at: i)?.estimatedPPM ?? 0) - (i == 0 ? 180 : -150)) < 0.01)
    try drill.restore(token)
    try verifyRamp(nil)
    try reject { try drill.restore(token) }
    try drill.step()
    try compare()
    try check(
      !drill.mix.strips[i].missing && drill.mix.strips[i].gain == drill.mix.strips[i].desired)
    let last = drill.mix.strips[i].last
    try drill.interrupt(i)
    try verifyRamp(last)
    try drill.checkSource()
    try silence()
    guard case .review(let next) = drill.bank.states[i] else { throw Fault.gap }
    try reject { try drill.restore(token) }
    try drill.restore(next)
    try verifyRamp(nil)
  }
  try result("rejoinIsolation", ["matchedSamples": compared, "differentSamples": 0, "lines": 2])
  try result(
    "rejoinTiming",
    [
      "expiredClocks": 2, "silentSamples": stable,
      "reviewBlocks": 40, "starvedReviewInvalidated": true, "oldOriginDenied": true,
      "excessDriftDenied": true,
    ])
  for master in [false, true] {
    desk.masterMuted = master
    desk.draft.mute = [!master, false]
    desk.apply()
    var drill = try RecoveryDrill(manifest: gig, epoch: 7, desk: desk)
    try drill.interrupt(0)
    try drill.checkSource()
    guard case .review(let token) = drill.bank.states[0] else { throw Fault.gap }
    try drill.restore(token)
    try drill.step()
    try check(drill.mix.masterMuted == master && drill.mix.strips[0].muted == !master)
    try check(drill.left.allSatisfy { $0 == 0 } && drill.right.allSatisfy { $0 == 0 } == master)
  }
  try check(ramps == 8)
  try result("rejoinRamp", ["ramps": ramps, "frames": n, "muteCases": 2])
}
