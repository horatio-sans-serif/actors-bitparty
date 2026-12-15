import CryptoKit
import Foundation

// In-memory protocol fixture only. Never transmit this format in place of SRTP.
struct Line: Codable, Equatable {
  let gig: String
  let player: Int
  let epoch: Int
  let ssrc: UInt32
  let channels: Int
  let label: String

  func context() throws -> Data {
    guard player > 0, epoch > 0, ssrc != 0, channels == 1 || channels == 2,
      !label.isEmpty, gig.count == 64
    else { throw Fault.identity }
    let encoder = JSONEncoder()
    encoder.outputFormatting = .sortedKeys
    return try encoder.encode(self)
  }
}

extension Data {
  fileprivate mutating func bigEndian<T: FixedWidthInteger>(_ value: T) {
    var word = value.bigEndian
    Swift.withUnsafeBytes(of: &word) { append(contentsOf: $0) }
  }
  fileprivate func word<T: FixedWidthInteger>(at offset: Int) -> T {
    withUnsafeBytes { T(bigEndian: $0.loadUnaligned(fromByteOffset: offset, as: T.self)) }
  }
}

struct MediaFixture {
  static let frames = 96
  static let rate = 48000
  static let mtu = 1200
  let line: Line
  let key: SymmetricKey
  private let context: Data
  init(_ line: Line, key: SymmetricKey) throws {
    self.line = line
    self.key = key
    context = try line.context()
  }

  func pack(index: UInt32, samples: [Int32]) throws -> Data {
    guard samples.count == Self.frames * line.channels else { throw Fault.payload }
    var header = Data([0x80, 0x60])
    header.bigEndian(UInt16(truncatingIfNeeded: index))
    header.bigEndian(index &* UInt32(Self.frames))
    header.bigEndian(line.ssrc)
    var bytes = Data()
    for x in samples {
      guard (-8_388_608...8_388_607).contains(x) else { throw Fault.payload }
      bytes.append(UInt8(truncatingIfNeeded: x >> 16))
      bytes.append(UInt8(truncatingIfNeeded: x >> 8))
      bytes.append(UInt8(truncatingIfNeeded: x))
    }
    guard
      let combined = try AES.GCM.seal(bytes, using: key, authenticating: context + header).combined,
      combined.count + header.count <= Self.mtu
    else { throw Fault.payload }
    return header + combined
  }

  func unpack(_ packet: Data, index: UInt32) throws -> [Int32] {
    guard packet.count == 12 + 28 + Self.frames * line.channels * 3 else { throw Fault.payload }
    let header = Data(packet.prefix(12))
    guard header[0] == 0x80, header[1] == 0x60, header.word(at: 8) == line.ssrc else {
      throw Fault.identity
    }
    guard header.word(at: 2) == UInt16(truncatingIfNeeded: index),
      header.word(at: 4) == index &* UInt32(Self.frames)
    else { throw Fault.sequence }
    let box = try AES.GCM.SealedBox(combined: packet.dropFirst(12))
    let bytes = try AES.GCM.open(box, using: key, authenticating: context + header)
    return stride(from: 0, to: bytes.count, by: 3).map { i in
      let top = Int32(Int8(bitPattern: bytes[i])) << 16
      return top | (Int32(bytes[i + 1]) << 8) | Int32(bytes[i + 2])
    }
  }
}

// Decryption and reordering are outside render. The playout clock advances even across a loss.
struct Playout {
  let codec: MediaFixture
  let depth: UInt32
  private(set) var cursor: UInt32
  private(set) var lost = 0
  private var pending: [UInt32: [Int32]] = [:]

  init(codec: MediaFixture, depth: UInt32, start: UInt32 = 0) throws {
    guard (2...12).contains(depth) else { throw Fault.budget }
    self.codec = codec
    self.depth = depth
    cursor = start
  }
  mutating func enqueue(_ packet: Data) throws {
    guard packet.count >= 12 else { throw Fault.payload }
    let sequence: UInt16 = Data(packet.prefix(12)).word(at: 2)
    let distance = UInt32(sequence &- UInt16(truncatingIfNeeded: cursor))
    guard distance < depth, cursor <= UInt32.max - distance else { throw Fault.stale }
    let index = cursor + distance
    guard pending[index] == nil else { throw Fault.sequence }
    pending[index] = try codec.unpack(packet, index: index)
  }
  mutating func take() throws -> [Int32]? {
    guard cursor < UInt32.max else { throw Fault.stale }
    defer { cursor += 1 }
    if let samples = pending.removeValue(forKey: cursor) { return samples }
    lost += 1
    return nil
  }
}

// Offline software receiver. Packet routing, decryption and conversion run before
// the render callback. All lines share the same synthetic playout clock.
struct LineBank {
  let lines: [Line]
  private let slot: [UInt32: Int]
  private var receivers: [Playout]
  private var recovering: UInt16 = 0
  private var firstGood: UInt16 = 0
  private(set) var block: [Float]
  private(set) var present: UInt16 = 0
  var losses: [Int] { receivers.map(\.lost) }
  var cursors: [UInt32] { receivers.map(\.cursor) }

  init(_ codecs: [MediaFixture], depth: UInt32, start: UInt32 = 0) throws {
    let routes = codecs.map(\.line)
    try RenderMix.validate(routes)
    lines = routes
    slot = Dictionary(
      uniqueKeysWithValues: routes.enumerated().map { ($0.element.ssrc, $0.offset) })
    receivers = try codecs.map { try Playout(codec: $0, depth: depth, start: start) }
    block = Array(repeating: 0, count: routes.count * MediaFixture.frames)
  }

  mutating func enqueue(_ packet: Data, expecting line: Line? = nil) throws {
    guard packet.count >= 12, packet.count <= MediaFixture.mtu else { throw Fault.payload }
    let id: UInt32 = packet.word(at: 8)
    guard let i = slot[id] else { throw Fault.identity }
    if let line, lines[i] != line { throw Fault.identity }
    // The header selects a candidate. The line context and sealed bytes must still verify.
    try receivers[i].enqueue(packet)
  }

  mutating func advance() throws {
    let n = MediaFixture.frames
    present = 0
    for i in receivers.indices {
      let bit = UInt16(1) << i
      let samples = try receivers[i].take()
      if samples == nil {
        recovering |= bit
        firstGood &= ~bit
      } else if recovering & bit == 0 || firstGood & bit != 0 {
        present |= bit
        recovering &= ~bit
        firstGood &= ~bit
      } else {
        // Require two consecutive, authenticated blocks after a gap. RenderMix
        // will ramp from zero when the second block becomes present.
        firstGood |= bit
      }
      for frame in 0..<n {
        block[i * n + frame] = present & bit == 0 ? 0 : Float(samples?[frame] ?? 0) / 8_388_608
      }
    }
  }

  // Only this offline adapter validates the route order. RenderMix has no codec or queue.
  func render(to mixer: inout RenderMix, output: inout [Float]) throws {
    guard mixer.strips.map(\.line) == lines, output.count == MediaFixture.frames else {
      throw Fault.identity
    }
    block.withUnsafeBufferPointer { incoming in
      output.withUnsafeMutableBufferPointer { bus in
        mixer.render(input: incoming, present: present, output: bus)
      }
    }
  }
}

// Preflight and scene changes happen outside render. Keep routes and the master latch separate.
struct Strip {
  let line: Line
  var pan: Float = 0
  var gain: Float = 0
  var last: Float = 0
  var peak: Float = 0
  var postPeak: Float = 0
  var muted = false
  var clip = false
  var missing = true
  var desired: Float = 0
}

struct RenderMix {
  private(set) var strips: [Strip]
  var masterMuted = true
  private var master: Float = 0

  static func validate(_ lines: [Line]) throws {
    guard (1...12).contains(lines.count), Set(lines.map(\.ssrc)).count == lines.count,
      Set(lines.map(\.label)).count == lines.count,
      lines.allSatisfy({ $0.channels == 1 && $0.gig == lines[0].gig && $0.epoch == lines[0].epoch })
    else {
      throw Fault.identity
    }
    for line in lines { _ = try line.context() }
  }
  init(lines: [Line], pan: [Float]? = nil) throws {
    try Self.validate(lines)
    strips = lines.map { Strip(line: $0) }
    if let pan {
      guard pan.count == lines.count, pan.allSatisfy({ (-1...1).contains($0) }) else {
        throw Fault.payload
      }
      for i in strips.indices { strips[i].pan = pan[i] }
    }
  }
  mutating func recall(db: [Float]) throws {
    guard db.count == strips.count, db.allSatisfy({ $0.isFinite && (-60...0).contains($0) }) else {
      throw Fault.payload
    }
    for i in strips.indices { strips[i].desired = powf(10, db[i] / 20) }
  }
  mutating func setMute(_ value: Bool, at index: Int) throws {
    guard strips.indices.contains(index) else { throw Fault.slot }
    strips[index].muted = value
  }

  // 96 contiguous samples per line. Optional second bus uses a linear stereo balance.
  mutating func render(
    input: UnsafeBufferPointer<Float>, present: UInt16, output: UnsafeMutableBufferPointer<Float>,
    right: UnsafeMutableBufferPointer<Float>? = nil
  ) {
    let n = MediaFixture.frames
    precondition(input.count == n * strips.count && output.count == n)
    precondition(right == nil || right?.count == n)
    for frame in 0..<n {
      output[frame] = 0
      right?[frame] = 0
    }
    for i in strips.indices {
      let leftLevel = right == nil ? 1 : min(1, 1 - strips[i].pan)
      let rightLevel = min(1, 1 + strips[i].pan)
      let missing = present & (1 << i) == 0
      let initial = strips[i].gain
      let end: Float = missing || strips[i].muted ? 0 : strips[i].desired
      let held = strips[i].last
      var peak: Float = 0
      var postPeak: Float = 0
      var sample: Float = 0
      for frame in 0..<n {
        let value = missing ? held : input[n * i + frame]
        sample = value.isFinite ? value : 0
        let gain = initial + (end - initial) * (Float(frame + 1) / Float(n))
        output[frame] += leftLevel * gain * sample
        right?[frame] += rightLevel * gain * sample
        peak = max(peak, abs(sample))
        postPeak = max(postPeak, abs(gain * sample))
      }
      strips[i].last = sample
      strips[i].peak = missing ? 0 : peak
      strips[i].postPeak = postPeak
      strips[i].clip = strips[i].clip || (!missing && peak >= 1)
      strips[i].missing = missing
      strips[i].gain = end
    }
    let end: Float = masterMuted ? 0 : 1
    for frame in 0..<n {
      let gain = master + (end - master) * (Float(frame + 1) / Float(n))
      output[frame] = min(1, max(-1, output[frame] * gain))
      if let right { right[frame] = min(1, max(-1, right[frame] * gain)) }
    }
    master = end
  }
}
