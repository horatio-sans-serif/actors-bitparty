import CryptoKit
import Foundation

// Local calibration fixture. A new check issues both secrets from the mixer.
// There is no network key exchange, device enrollment or hardware clock here.
struct ClockSource {
  struct Packet {
    let index: UInt32
    let audio: Data
    let marker: Double?
    let tag: Data
  }
  fileprivate let codec: MediaFixture
  fileprivate let origin: Int
  private let timingKey = SymmetricKey(size: .bits256)

  fileprivate init(line: Line, origin: Int) throws {
    codec = try MediaFixture(line, key: SymmetricKey(size: .bits256))
    self.origin = origin
  }
  // Bind timing (including its absence) to the complete packet and full index.
  // The codec authenticates the pinned gig, epoch and route separately.
  private func message(_ index: UInt32, _ audio: Data, _ marker: Double?) -> Data {
    var bytes = Data("brunch-clock/1".utf8)
    withUnsafeBytes(of: index.bigEndian) { bytes.append(contentsOf: $0) }
    bytes.append(marker == nil ? 0 : 1)
    withUnsafeBytes(of: (marker ?? 0).bitPattern.bigEndian) { bytes.append(contentsOf: $0) }
    bytes.append(audio)
    return bytes
  }
  func seal(index: UInt32, samples: [Int32], marker: Double?) throws -> Packet {
    let audio = try codec.pack(index: index, samples: samples)
    let tag = HMAC<SHA256>.authenticationCode(
      for: message(index, audio, marker), using: timingKey)
    return Packet(index: index, audio: audio, marker: marker, tag: Data(tag))
  }
  fileprivate func verify(_ packet: Packet) throws {
    guard packet.audio.count <= MediaFixture.mtu, packet.tag.count == 32,
      HMAC<SHA256>.isValidAuthenticationCode(
        packet.tag,
        authenticating: message(packet.index, packet.audio, packet.marker), using: timingKey)
    else { throw Fault.signature }
  }
}

// Worker-side block preparation for ordered streams. A bad packet can be
// replaced before playout. A broken clock or missed deadline needs a new check.
struct ClockedMixer {
  enum State: Equatable {
    case held(Fault)
    case checking
    case review(UUID)
    case playing
  }
  private struct Receiver {
    let source: ClockSource
    var clock: ClockedLine
  }
  let lines: [Line]
  private let delays: [Double]
  private var receivers: [Receiver?]
  private(set) var states: [State]
  private(set) var frame = 0
  private(set) var present: UInt16 = 0
  private var scratch = [Float](repeating: 0, count: MediaFixture.frames)
  private(set) var block: [Float]

  init(lines: [Line], delays: [Double]) throws {
    try RenderMix.validate(lines)
    guard delays.count == lines.count, delays.allSatisfy({ (0...48).contains($0) }) else {
      throw Fault.payload
    }
    self.lines = lines
    self.delays = delays
    receivers = Array(repeating: nil, count: lines.count)
    states = Array(repeating: .held(.stale), count: lines.count)
    block = Array(repeating: 0, count: lines.count * MediaFixture.frames)
  }
  func clock(at i: Int) -> ClockedLine? {
    receivers.indices.contains(i) ? receivers[i]?.clock : nil
  }

  mutating func begin(at i: Int, expected: Line) throws -> ClockSource {
    guard lines.indices.contains(i), lines[i] == expected else { throw Fault.identity }
    guard states[i] != .playing else { throw Fault.sequence }
    let source = try ClockSource(line: expected, origin: frame)
    receivers[i] = Receiver(
      source: source,
      clock: try ClockedLine(source.codec, fixedDelay: delays[i]))
    states[i] = .checking
    return source
  }
  private mutating func hold(_ i: Int, _ fault: Fault) {
    states[i] = .held(fault)
    receivers[i] = nil
  }
  mutating func accept(_ packet: ClockSource.Packet, at i: Int) throws {
    guard receivers.indices.contains(i), let source = receivers[i]?.source else {
      throw Fault.stale
    }
    try source.verify(packet)
    do {
      try receivers[i]?.clock.append(
        packet.audio, index: packet.index,
        marker: packet.marker.map { $0 - Double(source.origin) })
    } catch {
      if receivers[i]?.clock.held == true { hold(i, error as? Fault ?? .payload) }
      throw error
    }
  }
  mutating func approve(_ token: UUID, at i: Int) throws {
    guard states.indices.contains(i), states[i] == .review(token) else { throw Fault.stale }
    states[i] = .playing
  }

  // Keep consuming qualified data during review so a delayed operator cannot
  // unmute old queued samples. Only the mask passes into the render callback.
  mutating func advance() {
    let n = MediaFixture.frames
    present = 0
    for i in lines.indices {
      for j in 0..<n { block[i * n + j] = 0 }
      guard receivers[i] != nil else { continue }
      do {
        try receivers[i]?.clock.take(into: &scratch)
        if states[i] == .checking, let clock = receivers[i]?.clock,
          clock.markerCount >= 2, clock.buffered >= n
        {
          states[i] = .review(UUID())
        } else if states[i] == .playing {
          present |= 1 << i
          for j in 0..<n { block[i * n + j] = scratch[j] }
        }
      } catch { hold(i, error as? Fault ?? .payload) }
    }
    frame += n
  }

  func render(_ mix: inout RenderMix, left: inout [Float], right: inout [Float]) throws {
    guard mix.strips.map(\.line) == lines, left.count == MediaFixture.frames,
      right.count == left.count
    else { throw Fault.identity }
    block.withUnsafeBufferPointer { input in
      left.withUnsafeMutableBufferPointer { l in
        right.withUnsafeMutableBufferPointer { r in
          mix.render(input: input, present: present, output: l, right: r)
        }
      }
    }
  }
}
