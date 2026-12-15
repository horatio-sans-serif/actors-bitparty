import CryptoKit
import Foundation

// Independent source clocks, analytic reference signal and an exact mixer clock.
func checkClocks(_ gig: String) throws {
  let n = 96
  let rate = 48_000
  let blocks = 15_000
  let nominal = [180.0, -150.0]
  let delays = [3.0, 14.0]
  let scales = nominal.map { 1 + $0 / 1_000_000 }
  let lines = (0..<2).map {
    Line(
      gig: gig, player: $0 + 1, epoch: 1, ssrc: UInt32(701 + $0), channels: 1,
      label: "Pilot \($0+1)")
  }
  let senders = try lines.map { try MediaFixture($0, key: SymmetricKey(size: .bits256)) }
  var followers = try senders.indices.map { try ClockedLine(senders[$0], fixedDelay: delays[$0]) }
  var mixer = try RenderMix(lines: lines, pan: [-1, 1])
  try mixer.recall(db: [0, 0])
  mixer.masterMuted = false
  var input = [Float](repeating: 0, count: n * 2)
  var mono = [Float](repeating: 0, count: n)
  var left = mono
  var right = mono
  func pilot(_ frame: Double) -> Double { 0.4 * sin(2 * Double.pi * 125 * frame / Double(rate)) }
  var maxMisalignment = 0.0
  var maxError = 0.0
  var peakAdjustment = 0.0
  var rateError = 0.0
  var high = 0
  var low = n * 8
  for block in 0..<blocks {
    let start = block * n
    // Run four and a half blocks behind the simulated senders. Only complete
    // packets that have arrived before this read are available to the mixer.
    let deadline = Double(start) + 432
    for i in followers.indices {
      let scale = scales[i]
      while Double(followers[i].written + n) / scale + delays[i] <= deadline {
        let first = followers[i].written
        let seq = first / n
        let samples = (0..<n).map {
          Int32((pilot(Double(first + $0) / scale) * 8_388_608).rounded())
        }
        let packet = try senders[i].pack(index: UInt32(seq), samples: samples)
        // First timestamp is exact. Later markers alternate by ±0.015 frame.
        let jitter = seq == 0 ? 0.0 : (seq % 500 == 0 ? 0.015 : -0.015)
        let stamp = seq % 250 == 0 ? Double(first) / scale + delays[i] + jitter : nil
        try followers[i].append(packet, index: UInt32(seq), marker: stamp)
      }
      high = max(high, followers[i].buffered)
      if start >= rate / 2 {
        rateError = max(rateError, abs(nominal[i] - followers[i].estimatedPPM))
      }
      if start >= 3 * rate {
        maxMisalignment = max(maxMisalignment, abs(followers[i].position - Double(start) * scale))
      }
      try followers[i].take(into: &mono)
      low = min(low, followers[i].buffered)
      peakAdjustment = max(peakAdjustment, abs(followers[i].appliedPPM))
      input.replaceSubrange((i * n)..<((i + 1) * n), with: mono)
    }
    input.withUnsafeBufferPointer { samples in
      left.withUnsafeMutableBufferPointer { l in
        right.withUnsafeMutableBufferPointer { r in
          mixer.render(input: samples, present: 3, output: l, right: r)
        }
      }
    }
    if start >= 3 * rate {
      for j in 0..<n {
        let target = pilot(Double(start + j))
        let diff = max(abs(Double(left[j]) - target), abs(Double(right[j]) - target))
        guard diff.isFinite else { throw Fault.payload }
        maxError = max(maxError, diff)
      }
    }
  }
  let uncorrected = Double(blocks * n) * abs(scales[0] - scales[1])
  try check(rateError <= 2)
  try result(
    "clockEstimate",
    [
      "sourcePPM": nominal, "fixedOffsetFrames": delays,
      "finalPPM": followers.map(\.estimatedPPM), "maxErrorPPM": rateError,
      "markersEverySourceFrames": 24_000,
    ])
  try check(maxMisalignment <= 0.12 && maxError <= 0.001 && uncorrected > 475)
  try result(
    "clockAlign",
    [
      "pilotHz": 125, "warmupSeconds": 3, "measuredSeconds": 27,
      "maxSourceFrameError": maxMisalignment,
      "maxSampleError": maxError, "uncorrectedRelativeFramesAtEnd": uncorrected,
    ])
  try check(high <= 8 * n && low > 0 && peakAdjustment <= 500)
  try check(followers.allSatisfy { !$0.held && $0.outputFrames == n * blocks })
  try result(
    "clockBuffer",
    [
      "virtualSeconds": 30, "perLineBlocks": blocks, "inputFrames": followers.map(\.written),
      "maxCorrectionPPM": peakAdjustment, "bufferRangeFrames": [low, high], "capacityFrames": 8 * n,
    ])
  try holdChecks(senders[0])
}

private func holdChecks(_ codec: MediaFixture) throws {
  let silent = [Int32](repeating: 0, count: 96)
  func packet(_ i: UInt32) throws -> Data { try codec.pack(index: i, samples: silent) }
  var mono = [Float](repeating: 0, count: 96)
  try reject { try ClockedLine(codec, fixedDelay: .nan) }
  try reject { try ClockedLine(codec, fixedDelay: 49) }
  func fresh() throws -> ClockedLine {
    var line = try ClockedLine(codec, fixedDelay: 0)
    try line.append(packet(0), index: 0, marker: 0)
    return line
  }
  var first = try fresh()
  var forged = try packet(1)
  forged[15] ^= 1
  try reject { try first.append(forged, index: 1, marker: nil) }
  try check(first.written == 96 && !first.held)
  try first.append(packet(1), index: 1, marker: nil)
  try first.take(into: &mono)
  try reject { try first.take(into: &mono) }
  try check(first.held && first.outputFrames == 96)
  try reject { try first.append(packet(2), index: 2, marker: nil) }
  for marker in [0.0, 95.0, Double.nan] {
    var line = try fresh()
    try reject { try line.append(packet(1), index: 1, marker: marker) }
    try check(line.held && line.written == 96)
  }
  var gap = try fresh()
  try reject { try gap.append(packet(2), index: 2, marker: nil) }
  try check(gap.held)
  var full = try fresh()
  for i: UInt32 in 1..<8 { try full.append(packet(i), index: i, marker: nil) }
  try reject { try full.append(packet(8), index: 8, marker: nil) }
  try check(full.held && full.buffered == 768)
  var stale = try fresh()
  var onTime = try fresh()
  for i: UInt32 in 1...500 {
    try stale.append(packet(i), index: i, marker: nil)
    try stale.take(into: &mono)
    try onTime.append(packet(i), index: i, marker: i == 500 ? 48_000 : nil)
    try onTime.take(into: &mono)
  }
  var late = stale
  try reject { try late.append(packet(501), index: 501, marker: 48_096) }
  try check(late.held && late.written == 48_096)
  try onTime.append(packet(501), index: 501, marker: nil)
  try check(!onTime.held && onTime.written == 48_192)
  try reject { try stale.append(packet(501), index: 501, marker: nil) }
  try check(stale.held)
  var reset = try fresh()
  try reset.append(packet(1), index: 1, marker: nil)
  try reset.take(into: &mono)
  try check(!reset.held && reset.outputFrames == 96)
  try result(
    "clockHold",
    [
      "overflow": true, "underrun": true, "gap": true, "expired": true,
      "markerFaults": 3, "lastAllowedFrame": 48000, "lateFrameRejected": 48096,
      "forgedConsumed": false, "explicitReset": true,
    ])
}
