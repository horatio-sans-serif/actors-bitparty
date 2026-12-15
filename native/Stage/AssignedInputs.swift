import CryptoKit
import Foundation

// A signed, independent dry soundcheck for the two Brunch mixer strips.
// The legacy player continues to require its closed show profile. A plan
// never changes a player, loads a scene or opens an audio device.
struct AssignedInputs: Codable {
  struct Route: Codable {
    let id, label, source, device, interface, chain, route, monitor: String
    let strip: Int
    let channels: [Int]

    // Four planar input buffers, one packet per line. Stereo is interleaved
    // inside the packet. Every sample comes from the specified channel.
    func select(device sender: String, interface port: String, inputs: [[Int32]]) throws -> [Int32]
    {
      guard sender == device, port == interface, inputs.count == 4,
        inputs.allSatisfy({ $0.count == MediaFixture.frames })
      else { throw Fault.identity }
      var samples = [Int32]()
      samples.reserveCapacity(MediaFixture.frames * channels.count)
      for frame in 0..<MediaFixture.frames {
        for channel in channels { samples.append(inputs[channel - 1][frame]) }
      }
      return samples
    }
  }

  let schema, setManifest: String
  let setRevision, gigRevision, epoch, rate, frames: Int
  let lines: [Route]

  static func verify(
    _ document: SignedDocument, show: SignedDocument, trust: Data, gigRevision: Int
  ) throws -> AssignedInputs {
    let pinned = try show.verified(trust: trust)
    let data = try document.authenticate(trust: trust)
    let plan = try JSONDecoder().decode(Self.self, from: data)
    // Studio signs sorted, compact JSON. Require exactly that closed schema.
    let encoder = JSONEncoder()
    encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
    guard try encoder.encode(plan) == data, plan.schema == "bandplan.soundcheck/1",
      pinned.inputs == .duo, pinned.set == "Brunch",
      plan.setManifest == show.manifest, plan.setRevision == pinned.revision,
      plan.gigRevision == gigRevision, gigRevision > 0, plan.epoch == pinned.epoch,
      plan.frames == MediaFixture.frames, plan.rate == MediaFixture.rate,
      plan.lines.count == InputPlan.duo.lines.count
    else { throw Fault.manifest }

    var reserved = Set<String>()
    for (line, expected) in zip(plan.lines, InputPlan.duo.lines) {
      let guitar = expected.id == "brunch.guitar"
      let labels =
        guitar ? ["Guitar", "Acoustic", "Electric"] : ["Vocal", "Lead vocal", "Backing vocal"]
      guard line.id == expected.id, line.strip == expected.strip, labels.contains(line.label),
        line.source == (guitar ? "Instrument" : "Microphone"),
        ["A", "B"].contains(line.device), line.interface == "sim-" + line.device + "-4",
        line.route == "desk", line.chain == "dry/1", ["off", "meter"].contains(line.monitor),
        (1...2).contains(line.channels.count), let first = line.channels.first,
        (1...4).contains(first), line.channels == Array(first..<(first + line.channels.count))
      else { throw Fault.identity }
      for n in line.channels {
        guard (1...4).contains(n), reserved.insert(line.interface + "/" + String(n)).inserted
        else { throw Fault.identity }
      }
    }
    return plan
  }
}

// Offline receiver. Keep one receiver and one loss decision per strip.
// Two synchronized mono renderers use the same levels and presence mask.
// All unpacking, lane selection and allocation happens outside render().
struct AssignedDesk {
  struct Reading {
    let left, right: [Float]
    let missing: [Bool]
    let meters: [String: Float]
  }
  let routes: [AssignedInputs.Route]
  private let senders: [MediaFixture]
  private var receivers: [Playout]
  private var left, right: RenderMix
  private var missing: UInt16 = 0
  private var firstGood: UInt16 = 0

  init(_ document: SignedDocument, show: SignedDocument, trust: Data, gigRevision: Int) throws {
    let plan = try AssignedInputs.verify(
      document, show: show, trust: trust, gigRevision: gigRevision)
    routes = plan.lines
    // Each virtual device gets a player number. The authenticated line context
    // also pins the complete plan so a packet cannot move to another revision.
    func line(_ r: AssignedInputs.Route, _ count: Int) -> Line {
      Line(
        gig: document.manifest, player: r.device == "A" ? 1 : 2, epoch: plan.epoch,
        ssrc: UInt32(r.strip), channels: count, label: r.label)
    }
    senders = try plan.lines.map {
      try MediaFixture(line($0, $0.channels.count), key: SymmetricKey(size: .bits256))
    }
    receivers = try senders.map { try Playout(codec: $0, depth: 3) }
    let lanes = plan.lines.map { line($0, 1) }
    left = try RenderMix(lines: lanes)
    right = try RenderMix(lines: lanes)
    try left.recall(db: Array(repeating: 0, count: lanes.count))
    try right.recall(db: Array(repeating: 0, count: lanes.count))
    // Only memory buses. No connection to the live master mute.
    left.masterMuted = false
    right.masterMuted = false
  }

  func packet(id: String, device: String, interface: String, index: UInt32, inputs: [[Int32]])
    throws -> Data
  {
    guard let i = routes.firstIndex(where: { $0.id == id }) else { throw Fault.identity }
    let samples = try routes[i].select(device: device, interface: interface, inputs: inputs)
    return try senders[i].pack(index: index, samples: samples)
  }

  mutating func enqueue(id: String, packet: Data) throws {
    guard let i = routes.firstIndex(where: { $0.id == id }) else { throw Fault.identity }
    try receivers[i].enqueue(packet)
  }

  var labels: [String: String] {
    Dictionary(uniqueKeysWithValues: zip(routes, left.strips).map { ($0.id, $1.line.label) })
  }
  var losses: [Int] { receivers.map(\.lost) }

  mutating func take() throws -> Reading {
    let n = MediaFixture.frames
    var a = [Float](repeating: 0, count: routes.count * n)
    var b = a
    var present: UInt16 = 0
    for i in routes.indices {
      let bit = UInt16(1) << i
      guard let pcm = try receivers[i].take() else {
        missing |= bit
        firstGood &= ~bit
        continue
      }
      if missing & bit != 0 && firstGood & bit == 0 {
        firstGood |= bit
        continue
      }
      missing &= ~bit
      firstGood &= ~bit
      present |= bit
      let width = routes[i].channels.count
      for f in 0..<n {
        a[i * n + f] = Float(pcm[f * width]) / 8_388_608
        b[i * n + f] = Float(pcm[f * width + width - 1]) / 8_388_608
      }
    }
    func bus(_ mix: inout RenderMix, _ samples: [Float]) -> [Float] {
      var out = [Float](repeating: 0, count: n)
      samples.withUnsafeBufferPointer { input in
        out.withUnsafeMutableBufferPointer {
          mix.render(input: input, present: present, output: $0)
        }
      }
      return out
    }
    let l = bus(&left, a)
    let r = bus(&right, b)
    var meters = [String: Float]()
    for i in routes.indices where routes[i].monitor == "meter" {
      meters[routes[i].id] = max(left.strips[i].peak, right.strips[i].peak)
    }
    return Reading(left: l, right: r, missing: left.strips.map(\.missing), meters: meters)
  }
}
