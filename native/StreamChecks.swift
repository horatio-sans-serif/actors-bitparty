import CryptoKit
import Foundation

// Generated samples encode line, packet and frame. No input devices or wall clocks.
func checkStreams(_ gig: String) throws {
  let n = 96
  let blocks = 1000
  let count = 12
  let start: UInt32 = 65_535
  let lines = (0..<count).map { i in
    Line(
      gig: gig, player: i / 2 + 1, epoch: 2, ssrc: UInt32(501 + i), channels: 1,
      label: "Player \(i/2+1) · \(i%2+1)")
  }
  let senders = try lines.map { try MediaFixture($0, key: SymmetricKey(size: .bits256)) }
  let receivers = try senders.map { try MediaFixture($0.line, key: $0.key) }
  var bank = try LineBank(receivers, depth: 3, start: start)
  var mix = try RenderMix(lines: lines)
  try mix.recall(db: [Float](repeating: 0, count: count))
  mix.masterMuted = false
  var output = [Float](repeating: 0, count: n)
  var wrong = try RenderMix(lines: lines.reversed())
  try reject { try bank.render(to: &wrong, output: &output) }
  try reject { try LineBank([receivers[0], receivers[0]], depth: 3) }
  func sample(_ line: Int, _ time: Int, _ frame: Int) -> Int32 {
    Int32((line + 1) * 32768 + time % 128 * 128 + frame)
  }
  func packet(_ i: Int, _ t: Int) throws -> Data {
    try senders[i].pack(index: start + UInt32(t), samples: (0..<n).map { sample(i, t, $0) })
  }
  // A stream ID alone never gives a source permission to fill a slot.
  for (id, epoch, player) in [(999, 2, 1), (501, 1, 1), (501, 2, 6)] {
    let route = Line(
      gig: gig, player: player, epoch: epoch, ssrc: UInt32(id), channels: 1, label: lines[0].label)
    let other = try MediaFixture(route, key: senders[0].key)
    let candidate = try other.pack(index: start, samples: [Int32](repeating: 99, count: n))
    try reject { try bank.enqueue(candidate) }
  }
  var damaged = try packet(0, 0)
  damaged[20] ^= 1
  try reject { try bank.enqueue(damaged) }
  try reject { try bank.enqueue(packet(0, 3)) }
  try reject { try bank.enqueue(Data([0])) }
  try check(bank.cursors.allSatisfy { $0 == start })
  // One good packet followed by another gap must restart the recovery check.
  var intermittent = try LineBank([receivers[0]], depth: 2, start: start)
  var maskHistory = [UInt16]()
  for t in 0..<6 {
    if t != 1 && t != 3 { try intermittent.enqueue(packet(0, t)) }
    try intermittent.advance()
    maskHistory.append(intermittent.present)
  }
  try check(maskHistory == [1, 0, 0, 0, 0, 1] && intermittent.losses == [2])
  var sent = 0
  var returned = 0
  var firstHeld = 0
  var late = 0
  var compared = 0
  var maxError = 0.0
  // Three dropped packets per line, staggering gaps so eleven always continue.
  func offset(_ i: Int, _ t: Int) -> Int { t - (18 + 80 * i) }
  for pair in stride(from: 0, to: blocks, by: 2) {
    for t in [pair + 1, pair] {
      for i in lines.indices.reversed() where !(0...2).contains(offset(i, t)) {
        let data = try packet(i, t)
        try bank.enqueue(data)
        if t == 0 { try reject { try bank.enqueue(data) } }
        sent += 1
      }
    }
    for t in [pair, pair + 1] {
      try bank.advance()
      try bank.render(to: &mix, output: &output)
      try check(bank.cursors.allSatisfy { $0 == start + UInt32(t + 1) })
      try check(mix.strips.map(\.line) == lines)
      var expected = [Double](repeating: 0, count: n)
      for i in lines.indices {
        let phase = offset(i, t)
        let missing = (0...3).contains(phase)
        let strip = mix.strips[i]
        try check(strip.missing == missing && !strip.clip && strip.desired == 1)
        try check(strip.gain == (missing ? 0 : 1))
        if phase == 0 {
          try reject { try bank.enqueue(packet(i, t)) }
          late += 1
        }
        if phase == 3 { firstHeld += 1 }
        if phase == 4 { returned += 1 }
        for f in 0..<n {
          let level = Double(sample(i, t, f)) / 8_388_608
          let actual = Double(bank.block[i * n + f])
          guard actual == (missing ? 0 : level) else { throw Fault.payload }
          if !missing { compared += 1 }
          let ramp = Double(f + 1) / Double(n)
          if phase == 0 {
            let previous = Double(sample(i, t - 1, n - 1)) / 8_388_608
            expected[f] += previous * (1 - ramp)
          } else if !missing {
            expected[f] += level * ((phase == 4 || t == 0) ? ramp : 1)
          }
        }
      }
      for f in 0..<n {
        let master = t == 0 ? Double(f + 1) / Double(n) : 1.0
        let error = abs(Double(output[f]) - expected[f] * master)
        guard error.isFinite else { throw Fault.payload }
        maxError = max(error, maxError)
      }
    }
  }
  try check(sent == 11_964 && compared == 1_147_392)
  try check(bank.losses == [Int](repeating: 3, count: count))
  try check(
    bank.present == 4095 && firstHeld == 12 && late == 12 && returned == 12 && maxError <= 0.000001)
  try result(
    "streamOrder",
    [
      "clock": "synthetic", "players": 6, "lines": count, "blocks": blocks, "start": start,
      "framesCompared": compared, "deliveredPackets": sent,
    ])
  try result(
    "streamGuard",
    [
      "duplicatesRejected": 12, "lateRejected": late, "foreignRoutesRefused": 3,
      "damagedRefused": true, "wrongMixerRefused": true,
    ])
  try result("streamLoss", ["lossByLine": bank.losses, "unaffected": 11, "stableLabels": true])
  try result(
    "streamReturn",
    [
      "heldBlocks": firstHeld, "fadeIns": returned, "rampFrames": n, "masterSamples": blocks * n,
      "maxAbsoluteError": maxError, "intermittentPresence": maskHistory,
    ])
}
