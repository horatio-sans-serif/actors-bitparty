import CryptoKit
import Foundation

enum Failed: Error { case condition(String, Int) }
func check(
  _ condition: @autoclosure () throws -> Bool, _ file: String = #fileID, _ line: Int = #line
) throws {
  guard try condition() else { throw Failed.condition(file, line) }
}
func reject<T>(_ body: () throws -> T, _ file: String = #fileID, _ line: Int = #line) throws {
  do { _ = try body() } catch { return }
  throw Failed.condition(file, line)
}
func result(_ name: String, _ values: [String: Any]) throws {
  let data = try JSONSerialization.data(
    withJSONObject: ["case": name, "values": values], options: [.sortedKeys])
  print(String(decoding: data, as: UTF8.self))
}
func checkMedia(_ gig: String) throws {
  let key = SymmetricKey(size: .bits256)
  let line = Line(gig: gig, player: 1, epoch: 1, ssrc: 200, channels: 2, label: "guitar")
  let sender = try MediaFixture(line, key: key)
  let samples = Array(
    repeating: [Int32(-8_388_608), Int32(8_388_607), Int32(-1), Int32(0)], count: 48
  ).flatMap { $0 }
  let p = try sender.pack(index: 0, samples: samples)
  try check(p.count == 616)
  try check(Array(p.prefix(12)) == [0x80, 96, 0, 0, 0, 0, 0, 0, 0, 0, 0, 200])
  let raw = try AES.GCM.open(
    AES.GCM.SealedBox(combined: p.dropFirst(12)), using: key,
    authenticating: line.context() + p.prefix(12))
  try check(Array(raw.prefix(12)) == [128, 0, 0, 127, 255, 255, 255, 255, 255, 0, 0, 0])
  try reject { try sender.pack(index: 0, samples: [0]) }
  try reject { try sender.pack(index: 0, samples: Array(repeating: 8_388_608, count: 192)) }
  try reject { try MediaFixture(line, key: SymmetricKey(size: .bits256)).unpack(p, index: 0) }
  for wrong in [
    Line(gig: gig, player: 2, epoch: 1, ssrc: 200, channels: 2, label: "guitar"),
    Line(gig: gig, player: 1, epoch: 2, ssrc: 200, channels: 2, label: "guitar"),
    Line(gig: gig, player: 1, epoch: 1, ssrc: 201, channels: 2, label: "guitar"),
    Line(gig: gig, player: 1, epoch: 1, ssrc: 200, channels: 2, label: "vocal"),
    Line(
      gig: String(repeating: "0", count: 64), player: 1, epoch: 1, ssrc: 200, channels: 2,
      label: "guitar"),
  ] { try reject { try MediaFixture(wrong, key: key).unpack(p, index: 0) } }
  var q = try Playout(codec: sender, depth: 3)
  for i in [0, 1, 3, 5, 11, 12, 256, 615] {
    var bad = p
    bad[i] ^= 1
    try reject { try q.enqueue(bad) }
  }
  try reject { try q.enqueue(p.dropLast()) }
  try reject { try q.enqueue(sender.pack(index: 3, samples: samples)) }
  let opposite = Array(samples.reversed())
  try q.enqueue(sender.pack(index: 1, samples: opposite))
  try q.enqueue(p)
  try reject { try q.enqueue(p) }
  try check(try q.take() == samples)
  try reject { try q.enqueue(p) }
  try check(try q.take() == opposite)
  try check(try q.take() == nil && q.lost == 1)
  try reject { try q.enqueue(sender.pack(index: 2, samples: samples)) }
  try q.enqueue(sender.pack(index: 3, samples: samples))
  try check(try q.take() == samples)
  for depth: UInt32 in [2, 3, 6, 12] {
    var wrap = try Playout(codec: sender, depth: depth, start: 65535)
    try wrap.enqueue(sender.pack(index: 65536, samples: opposite))
    try wrap.enqueue(sender.pack(index: 65535, samples: samples))
    try check(try wrap.take() == samples)
    try check(try wrap.take() == opposite)
  }
  try result(
    "media",
    [
      "sampleRate": 48000, "frames": 96, "stereoPacketBytes": p.count,
      "wrongIdentities": 5, "damaged": 8, "depths": [2, 3, 6, 12], "deliberateLoss": q.lost,
    ])
}

func checkMix(_ gig: String) throws {
  let lines = (0..<12).map { i in
    Line(
      gig: gig, player: i / 2 + 1, epoch: 1, ssrc: UInt32(i + 1), channels: 1, label: "Line \(i+1)")
  }
  try reject { try RenderMix(lines: [lines[0], lines[0]]) }
  var mixer = try RenderMix(lines: lines)
  let key = SymmetricKey(size: .bits256)
  var samples: [Float] = []
  for (i, line) in lines.enumerated() {
    let codec = try MediaFixture(line, key: key)
    var receiver = try Playout(codec: codec, depth: 2)
    let pcm = Array(repeating: Int32((i + 1) * 65536), count: 96)
    try receiver.enqueue(codec.pack(index: 0, samples: pcm))
    guard let decoded = try receiver.take() else { throw Fault.gap }
    samples += decoded.map { Float($0) / 8_388_608 }
  }
  func render(_ present: UInt16 = 4095) -> [Float] {
    var buf = Array(repeating: Float(0), count: 96)
    samples.withUnsafeBufferPointer { input in
      buf.withUnsafeMutableBufferPointer { out in
        mixer.render(input: input, present: present, output: out)
      }
    }
    return buf
  }
  try mixer.recall(db: Array(repeating: 0, count: 12))
  try check(render().allSatisfy { $0 == 0 })
  mixer.masterMuted = false
  let fade = render()
  let total: Float = 78 / 128
  try check(fade.last == total && zip(fade, fade.dropFirst()).allSatisfy(<))
  let loss = render(4094)
  try check(loss.last == total - 1 / 128 && zip(loss, loss.dropFirst()).allSatisfy(>))
  try check(mixer.strips.filter(\.missing).map(\.line) == [lines[0]])
  try check(mixer.strips.dropFirst().allSatisfy { $0.gain == 1 && !$0.clip && $0.peak > 0 })
  try check(render().last == total)
  try mixer.recall(db: Array(repeating: -6, count: 12))
  let ramp = render()
  try check(zip(ramp, ramp.dropFirst()).allSatisfy(>))
  try check(abs(ramp[95] - total * powf(10, -0.3)) < 0.00001)
  samples[0] = 1.0
  samples[96] = .nan
  try check(render().allSatisfy(\.isFinite) && mixer.strips[0].clip)
  mixer.masterMuted = true
  try check(render().last == 0)
  try mixer.recall(db: Array(repeating: -12, count: 12))
  try reject { try mixer.recall(db: Array(repeating: Float.nan, count: 12)) }
  try check(mixer.strips.map(\.line) == lines && render().allSatisfy { $0 == 0 })
  try result(
    "mix",
    [
      "lines": 12, "players": 6, "beforeLoss": total, "afterLoss": loss[95],
      "rampFrames": 96, "latchedMute": mixer.masterMuted,
    ])
}

func checkSpool(_ gig: String) throws {
  let key = SymmetricKey(size: .bits256)
  let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: dir) }
  let count = 240
  let budget = (Spool.bytes + 28) * count
  func resume() throws -> Spool { try Spool(root: dir, gig: gig, key: key, limit: budget) }
  var recorder = try resume()
  func signal(_ i: Int) -> Data {
    var pcm = Data(repeating: 0, count: Spool.bytes)
    // Periodic stereo test pulses with a unique level per five-second interval.
    pcm.withUnsafeMutableBytes { (raw: UnsafeMutableRawBufferPointer) in
      for offset in stride(from: 0, to: raw.count, by: 480 * 6) {
        raw[offset + 1] = UInt8(i + 1)
        raw[offset + 4] = UInt8(255 - i)
      }
    }
    return pcm
  }
  let first = signal(0)
  do {
    try recorder.append(first, sequence: 0, interrupt: true)
    throw Fault.sequence
  } catch Cut.beforeCommit {}
  recorder = try resume()
  try check(recorder.entries.count == 1 && recorder.entries[0].pcmDigest == checksum(first))
  try reject { try recorder.append(first, sequence: 0) }
  var expected = SHA256()
  for i in 0..<count {
    let pcm = signal(i)
    expected.update(data: pcm)
    if i > 0 { try recorder.append(pcm, sequence: i) }
    if i == 99 { recorder = try resume() }
  }
  let peak = recorder.pendingBytes
  try check(peak == budget && recorder.entries.allSatisfy { !$0.confirmed })
  try reject { try Spool(root: dir, gig: gig, key: SymmetricKey(size: .bits256), limit: budget) }
  let collision = recorder.sink.appendingPathComponent(recorder.entries[1].identifier)
  let wrong = try Data(
    contentsOf: recorder.local.appendingPathComponent(recorder.entries[0].identifier))
  try wrong.write(to: collision)
  do {
    try recorder.upload(1)
    throw Fault.identity
  } catch Fault.checksum {}
  try check(!recorder.entries[1].confirmed && recorder.pendingBytes == budget)
  try FileManager.default.removeItem(at: collision)
  do {
    try recorder.upload(0, interrupt: true)
    throw Fault.sequence
  } catch Cut.beforeAck {}
  recorder = try resume()
  try check(!recorder.entries[0].confirmed)
  for i in 0..<count {
    try recorder.upload(i)
    if i == 15 { recorder = try resume() }
  }
  try recorder.upload(0)
  recorder = try resume()
  try check(recorder.entries.allSatisfy(\.confirmed) && recorder.pendingBytes == 0)
  var actual = SHA256()
  var rebuilt = 0
  try recorder.rebuild { bytes in
    actual.update(data: bytes)
    rebuilt += 1
  }
  let digest = actual.finalize()
  try check(rebuilt == count && digest == expected.finalize())
  let tiny = dir.appendingPathComponent("capacity-test")
  var limited = try Spool(root: tiny, gig: gig, key: key, limit: Spool.bytes + 28)
  try limited.append(first, sequence: 0)
  do {
    try limited.append(signal(1), sequence: 1)
    throw Fault.sequence
  } catch Fault.budget {}
  try limited.upload(0)
  try limited.append(signal(2), sequence: 2)
  try limited.upload(2)
  limited = try Spool(root: tiny, gig: gig, key: key, limit: Spool.bytes + 28)
  try check(limited.entries[1].gap == "spool capacity" && limited.entries[2].startFrame == 480000)
  try reject { try limited.rebuild { _ in } }
  try result(
    "archive",
    [
      "segments": count, "virtualSeconds": count * 5, "rawBytes": Spool.bytes * count,
      "peakSealedBytes": peak, "recovered": rebuilt, "missing": 0,
      "sha256": digest.map { String(format: "%02x", $0) }.joined(),
      "separateCapacityGapFrame": limited.entries[1].startFrame,
    ])
  try checkFinalArchive(
    &recorder, limited: &limited,
    originalDigest: digest.map { String(format: "%02x", $0) }.joined(), later: signal(2))
}

func checkReverb(_ show: Show) throws {
  let dry = try Impulse.render(wet: show.rows[2].guitar)
  let wet = try Impulse.render(wet: show.rows[1].guitar)
  let vocal = try Impulse.render(wet: show.rows[1].vocal)
  for test in [dry, wet, vocal] {
    try check(test.frames == 48000)
    try check(test.peak > 0 && test.peak < 1)
    try check(test.tail > 0)
  }
  try check(wet.tail > dry.tail && dry.tail > vocal.tail)
  try result(
    "reverb",
    [
      "tail15": dry.tail, "tail50": wet.tail, "tail8": vocal.tail,
      "peak": [dry.peak, wet.peak, vocal.peak], "stereoFramesEach": 48000,
    ])
}

@main enum Verification {
  static func main() {
    do {
      let dir = URL(fileURLWithPath: CommandLine.arguments[1])
      if CommandLine.arguments.count == 3 && CommandLine.arguments[2] == "--chords" {
        try checkChords(dir)
        return
      }
      if CommandLine.arguments.count == 3 && CommandLine.arguments[2] == "--sections" {
        try checkSections(dir)
        return
      }
      if CommandLine.arguments.count == 3 && CommandLine.arguments[2] == "--metadata" {
        try checkMetadataExport(dir)
        return
      }
      if CommandLine.arguments.count == 3 && CommandLine.arguments[2] == "--assignments" {
        try checkAssignmentExport(dir)
        return
      }
      func load<T: Decodable>(_ file: String) throws -> T {
        try JSONDecoder().decode(
          T.self, from: Data(contentsOf: dir.appendingPathComponent(file + ".json")))
      }
      let bundle: SignedDocument = try load("show")
      let trust: [UInt8] = try load("trusted")
      if CommandLine.arguments.count == 4 {
        let mode = CommandLine.arguments[3]
        guard mode == "save" || mode == "reopen" else { throw Fault.identity }
        try recallRun(
          save: mode == "save",
          folder: URL(fileURLWithPath: CommandLine.arguments[2], isDirectory: true),
          bundle: bundle, trust: Data(trust), cues: load("cues"))
        return
      }
      try checkCues(bundle, Data(trust), load("cues"))
      try checkMedia(bundle.manifest)
      try checkMix(bundle.manifest)
      try checkStreams(bundle.manifest)
      try checkClocks(bundle.manifest)
      try checkRecovery(bundle.manifest)
      try checkEffects(bundle, trust: Data(trust), receipts: load("cues"))
      try checkRecorderTrial(bundle, trust: Data(trust))
      try checkReverb(bundle.verified(trust: Data(trust)))
      try checkSpool(bundle.manifest)
      try checkProgram(bundle, trust: Data(trust), receipts: load("cues"))
      try checkDesk(bundle.verified(trust: Data(trust)), bundle.manifest)
      try checkScenes(bundle, trust: Data(trust))
    } catch {
      print("Failure", error)
      exit(1)
    }
  }
}

func checkDesk(_ show: Show, _ gig: String) throws {
  var desk = RehearsalDesk()
  let slot = show.rows[1]
  func capture(_ row: Occurrence) throws -> TestMeters {
    let meters = try desk.request(row, manifest: gig).render()
    desk.observe(meters)
    return meters
  }
  let baseline = try capture(slot)
  try check(
    baseline.program == 0 && baseline.input.allSatisfy { $0 > 0 }
      && baseline.post.allSatisfy { $0 > 0 })
  let start = desk.request(slot, manifest: gig)
  desk.draft.level[0] = -6
  desk.draft.mute[1] = true
  try check(desk.pending && desk.request(slot, manifest: gig) == start)
  desk.undo()
  try check(!desk.pending && desk.draft == start.controls)
  desk.masterMuted = false
  let unmuted = try capture(slot)
  try check(unmuted.program > 0)
  for (idx, loss) in [TestFeed.guitarLoss, TestFeed.vocalLoss].enumerated() {
    desk.draft.feed = loss
    desk.apply()
    let missing = try capture(slot)
    try check(
      missing.absent[idx] && !missing.absent[1 - idx] && missing.post[idx] == 0
        && missing.input[idx] == 0)
    try check(
      missing.input[1 - idx] == baseline.input[1 - idx]
        && missing.post[1 - idx] == baseline.post[1 - idx])
  }
  desk.draft.feed = .both
  desk.apply()
  let restored = try capture(slot)
  try check(restored.post == baseline.post && restored.absent == [false, false])
  try result(
    "deskLoss",
    [
      "isolatedDrops": 2, "before": baseline.post, "restored": restored.post,
      "input": restored.input,
    ])

  desk.draft.mute[1] = true
  desk.draft.level[0] = -6
  desk.apply()
  let quiet = try capture(slot)
  try check(quiet.input == baseline.input && quiet.post[1] == 0 && quiet.post[0] > baseline.post[0])
  try check(abs(quiet.post[0] - baseline.input[0] * powf(10, -0.3)) < 0.000001)
  desk.masterMuted = true
  let another = try capture(show.rows[2])
  try check(another.program == 0 && another.post[1] == 0 && desk.masterMuted && desk.saved.mute[1])
  let lines = [
    Line(gig: gig, player: 1, epoch: 1, ssrc: 1, channels: 1, label: "Guitar"),
    Line(gig: gig, player: 2, epoch: 1, ssrc: 2, channels: 1, label: "Vocal"),
  ]
  var mix = try RenderMix(lines: lines, pan: [-1, 1])
  try mix.recall(db: [0, 0])
  mix.masterMuted = false
  let n = MediaFixture.frames
  let samples = Array(repeating: Float(0.25), count: n * 2)
  func step() -> ([Float], [Float]) {
    var left = Array(repeating: Float(0), count: n)
    var right = left
    samples.withUnsafeBufferPointer { incoming in
      left.withUnsafeMutableBufferPointer { l in
        right.withUnsafeMutableBufferPointer { r in
          mix.render(input: incoming, present: 3, output: l, right: r)
        }
      }
    }
    return (left, right)
  }
  _ = step()
  try reject { try mix.setMute(true, at: 2) }
  try mix.setMute(true, at: 1)
  let fade = step()
  try check(
    fade.0.allSatisfy { $0 == 0.25 } && fade.1.last == 0
      && zip(fade.1, fade.1.dropFirst()).allSatisfy(>))
  try check(
    step().1.allSatisfy { $0 == 0 } && mix.strips[1].peak == 0.25 && mix.strips[1].postPeak == 0)
  try mix.setMute(false, at: 1)
  let raised = step().1
  try check(raised.last == 0.25 && zip(raised, raised.dropFirst()).allSatisfy(<))
  try result(
    "deskMute",
    [
      "rampFrames": n, "stableGuitar": fade.0[0], "mutedVocal": quiet.post[1],
      "afterRecall": another.program,
    ])

  desk.draft.feed = .overload
  desk.apply()
  let hit = try capture(slot)
  try check(hit.clip == [true, false] && desk.clip == [true, false] && hit.program == 0)
  desk.draft.feed = .both
  desk.apply()
  let clean = try capture(show.rows[2])
  try check(clean.clip == [false, false] && desk.clip == [true, false])
  desk.clearClip = true
  desk.undo()
  try check(desk.clip == [true, false])
  desk.clearClip = true
  desk.apply()
  try check(desk.clip == [false, false])
  try result(
    "deskClip", ["onlyGuitar": hit.clip, "latchedAfterRecall": true, "afterClear": desk.clip])
}
