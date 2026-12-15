import CryptoKit
import Foundation

// A closed, versioned rehearsal profile. Reject different published wiring instead of
// silently substituting the built-in pair. Chart-only publications remain readable.
struct InputPlan: Codable, Equatable {
  struct Route: Codable, Equatable {
    let id, role, source: String
    let channel, strip: Int

    func line(manifest: String, epoch: Int) -> Line {
      Line(
        gig: manifest, player: strip, epoch: epoch,
        ssrc: UInt32(strip), channels: 1, label: role)
    }
  }
  let profile, mixer: String
  let rate: Int
  let format: String
  let frames: Int
  let lines: [Route]
  static let duo = InputPlan(
    profile: "brunch.synthetic/1", mixer: "desk",
    rate: MediaFixture.rate, format: "pcm24", frames: MediaFixture.frames,
    lines: [
      Route(id: "brunch.guitar", role: "Guitar", source: "A", channel: 1, strip: 1),
      Route(id: "brunch.vocal", role: "Vocal", source: "B", channel: 1, strip: 2),
    ])
}

enum VirtualInput: String, CaseIterable {
  case a = "A"
  case b = "B"
  case absent = "Missing"
}

struct LineCheck {
  private struct Pin: Equatable {
    let signer: Data
    let revision, epoch: Int
    let manifest: String
    init(_ player: Player) {
      signer = player.owner
      revision = player.show.revision
      epoch = player.epoch
      manifest = player.manifest
    }
  }

  private var verified: Pin?
  private(set) var sources = [VirtualInput.a, .b]
  private(set) var peaks: [Float] = []
  private(set) var masterPeak: Float?
  private(set) var failed = false

  mutating func assign(_ source: VirtualInput, at i: Int) {
    guard sources.indices.contains(i), sources[i] != source else { return }
    sources[i] = source
    invalidate()
  }

  mutating func invalidate() {
    verified = nil
    peaks = []
    masterPeak = nil
    failed = false
  }

  func ready(for player: Player) -> Bool {
    verified == Pin(player)
  }

  func status(for player: Player, at i: Int) -> String {
    guard player.show.inputs == .duo else { return "Republish in Studio" }
    let route = InputPlan.duo.lines[i]
    if sources[i] == .absent { return "Missing · select \(route.source)" }
    if sources[i].rawValue != route.source { return "Wrong input · select \(route.source)" }
    if sources[1 - i] == sources[i] { return "Input already in use" }
    if failed { return "Signal check failed" }
    if let verified, !ready(for: player) { return "Old check · r\(verified.revision)" }
    return ready(for: player) ? "Signal verified" : "Unchecked"
  }

  // The test runs on demand outside the audio callback. Two independent sources
  // send distinct PCM24 blocks to a muted desk. Nothing is played or transmitted.
  mutating func run(for player: Player) {
    invalidate()
    guard let plan = player.show.inputs, plan == .duo,
      sources.map(\.rawValue) == plan.lines.map(\.source)
    else { return }
    do {
      var mix = try RenderMix(
        lines: plan.lines.map { $0.line(manifest: player.manifest, epoch: player.epoch) })
      try mix.recall(db: [0, 0])
      let n = plan.frames
      var expected = [Float]()
      var packets = [Data]()
      var codecs = [MediaFixture]()
      for (i, route) in plan.lines.enumerated() {
        let endpoint = InputPlan.duo.lines.first { $0.source == sources[i].rawValue }
        guard let endpoint else { throw Fault.identity }
        let key = SymmetricKey(size: .bits256)
        let sender = try MediaFixture(
          endpoint.line(manifest: player.manifest, epoch: player.epoch), key: key)
        let receiver = try MediaFixture(
          route.line(manifest: player.manifest, epoch: player.epoch), key: key)
        let samples = [Int32](repeating: sources[i] == .a ? 2_097_152 : 4_194_304, count: n)
        codecs.append(receiver)
        packets.append(try sender.pack(index: 0, samples: samples))
        expected.append(contentsOf: samples.map { Float($0) / 8_388_608 })
      }
      var bank = try LineBank(codecs, depth: 2)
      for packet in packets.reversed() { try bank.enqueue(packet) }
      try bank.advance()
      guard bank.block == expected else { throw Fault.payload }
      var output = [Float](repeating: 0, count: n)
      try bank.render(to: &mix, output: &output)
      peaks = mix.strips.map(\.postPeak)
      masterPeak = output.map { abs($0) }.max()
      guard peaks == [0.25, 0.5], masterPeak == 0,
        mix.strips.allSatisfy({ !$0.clip && !$0.missing })
      else { throw Fault.payload }
      verified = Pin(player)
    } catch { failed = true }
  }
}
