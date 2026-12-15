import CryptoKit
import Foundation

/// One stereo fixture. Hard left and hard right make routing mistakes measurable.
/// Only RenderMix.render runs within the block-processing boundary. All inputs are synthetic.
func checkProgram(_ bundle: SignedDocument, trust: Data, receipts: [SignedDocument]) throws {
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: root) }
  let n = MediaFixture.frames
  let masterKey = SymmetricKey(size: .bits256)
  func reopen() throws -> Spool {
    try Spool(root: root, gig: bundle.manifest, key: masterKey, limit: 4 * Spool.bytes)
  }
  var spool = try reopen()
  var player = try Player(bundle: bundle, trust: trust)
  try player.soundcheck()
  var inputs = LineCheck()
  inputs.run(for: player)
  try player.arm(first: receipts[0], check: inputs)
  var endpoints = Array(repeating: player, count: 3)
  let lines = ["Guitar", "Vocal"].enumerated().map { i, label in
    Line(
      gig: bundle.manifest, player: i + 1, epoch: player.epoch, ssrc: UInt32(i + 500), channels: 1,
      label: label)
  }
  let senders = try lines.map { try MediaFixture($0, key: SymmetricKey(size: .bits256)) }
  var listeners = try senders.map { try Playout(codec: $0, depth: 3) }
  var mix = try RenderMix(lines: lines, pan: [-1, 1])
  try reject { try RenderMix(lines: lines, pan: [1, 2]) }
  try mix.recall(db: [-6, -6])
  mix.masterMuted = false

  // Reuse one known impulse per preset, shifted to leave one initial ramp buffer silent.
  var preset: [Int: [Int32]] = [:]
  for wet in [8, 15, 50] {
    let response = try Impulse.render(wet: wet)
    preset[wet] = response.mono.map { Int32(($0 * 8_388_608).rounded()) }
  }
  var input = [Float](repeating: 0, count: n * 2)
  var left = [Float](repeating: 0, count: n)
  var right = left
  var order = [String]()
  var tail = [Double]()
  var vocalDigests = [String]()
  var sealedDigests = [String]()
  var source = SHA256()
  var index: UInt32 = 0
  for (sequence, message) in receipts.prefix(3).enumerated() {
    for i in endpoints.indices { try endpoints[i].accept(message) }
    guard let guitar = endpoints[0].active, let vocal = endpoints[1].active,
      let scene = endpoints[2].active, guitar.id == scene.id, vocal.id == scene.id,
      let g = preset[guitar.guitar], let v = preset[vocal.vocal]
    else { throw Fault.slot }
    order.append(scene.id)
    try check(scene.guitar == [15, 50, 15][sequence] && scene.vocal == 8)
    let signals = [g, v]
    var bytes = Data(capacity: Spool.bytes)
    var voice = Data(capacity: Spool.bytes / 2)
    var energy: Double = 0
    for cursor in stride(from: 0, to: Spool.frames, by: n) {
      let within = cursor % 48000
      for i in 0..<2 {
        let chunk =
          within == 0
          ? Array(repeating: Int32(0), count: n) : Array(signals[i][(within - n)..<within])
        let packet = try senders[i].pack(index: index, samples: chunk)
        try listeners[i].enqueue(packet)
        guard let decoded = try listeners[i].take(), decoded == chunk else { throw Fault.gap }
        for j in 0..<n { input[i * n + j] = Float(decoded[j]) / 8_388_608 }
      }
      input.withUnsafeBufferPointer { samples in
        left.withUnsafeMutableBufferPointer { a in
          right.withUnsafeMutableBufferPointer { b in
            mix.render(input: samples, present: 3, output: a, right: b)
          }
        }
      }
      index += 1
      for j in 0..<n {
        guard left[j].isFinite && right[j].isFinite && abs(left[j]) < 1 && abs(right[j]) < 1 else {
          throw Fault.payload
        }
        // Every measured frame must equal the independent channel reference within one PCM step.
        let scale: Float = 0.50118723
        guard abs(left[j] - scale * input[j]) <= 1 / 8_388_608,
          abs(right[j] - scale * input[n + j]) <= 1 / 8_388_608
        else { throw Fault.identity }
        if within + j >= 2496 { energy += Double(left[j]) * Double(left[j]) }
        let a = Int32((left[j] * 8_388_608).rounded())
        let b = Int32((right[j] * 8_388_608).rounded())
        for shift in [16, 8, 0] { bytes.append(UInt8(truncatingIfNeeded: a >> shift)) }
        for shift in [16, 8, 0] {
          let x = UInt8(truncatingIfNeeded: b >> shift)
          bytes.append(x)
          voice.append(x)
        }
      }
    }
    try check(bytes.count == Spool.bytes && !mix.strips.contains(where: { $0.clip || $0.missing }))
    source.update(data: bytes)
    sealedDigests.append(checksum(bytes))
    vocalDigests.append(checksum(voice))
    tail.append(energy)
    try spool.append(bytes, sequence: sequence)
  }
  try check(order == player.show.rows.map(\.id))
  try check(listeners.allSatisfy { $0.lost == 0 && $0.cursor == 7500 })
  try check(Set(vocalDigests).count == 1)
  try check(tail[1] > tail[0] && tail[0] == tail[2] && tail[0] > 0)
  try check(sealedDigests[0] == sealedDigests[2] && sealedDigests[1] != sealedDigests[0])
  try result(
    "program",
    ["slots": order, "packets": Int(index) * 2, "stereoFrames": Spool.frames * 3, "lost": 0])
  try result(
    "programLevels",
    [
      "guitarTail": tail, "vocalSHA256": vocalDigests[0],
      "uniqueVocalChannels": Set(vocalDigests).count,
    ])
  // Acknowledge out of order, lose the second response, relaunch and reconcile the sealed objects.
  try spool.upload(2)
  do {
    try spool.upload(1, interrupt: true)
    throw Fault.sequence
  } catch Cut.beforeAck {}
  spool = try reopen()
  try spool.upload(1)
  try spool.upload(0)
  spool = try reopen()
  var recovered = SHA256()
  var segment = 0
  let finished = try spool.finish(expectedFrames: 3 * Spool.frames)
  try finished.rebuild { pcm in
    try check(sealedDigests.indices.contains(segment) && checksum(pcm) == sealedDigests[segment])
    recovered.update(data: pcm)
    segment += 1
  }
  let digest = recovered.finalize()
  try check(segment == 3 && digest == source.finalize() && spool.pendingBytes == 0)
  try result(
    "playback",
    [
      "bytes": Spool.bytes * segment, "sealedSegments": segment, "finalized": finished.complete,
      "sourceEqualsRecovery": true, "sha256": digest.map { String(format: "%02x", $0) }.joined(),
    ])
}
