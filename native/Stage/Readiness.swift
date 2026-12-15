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
  struct Pin: Codable, Equatable {
    var signer: Data
    var revision, epoch: Int
    var manifest: String
    init(_ player: Player) {
      signer = player.owner
      revision = player.show.revision
      epoch = player.epoch
      manifest = player.manifest
    }
  }

  // The mixer verifies the signed show before starting. Each disposable sender
  // gets only its own synthetic line, the show pin and a single-use secret.
  struct Request: Codable {
    var pin: Pin
    var attempt: UUID
    var route: InputPlan.Route
    let secret: Data

    func codec() throws -> MediaFixture {
      guard secret.count == 32, pin.signer.count == 32, pin.revision >= 0,
        InputPlan.duo.lines.contains(route)
      else { throw Fault.identity }
      let encoder = JSONEncoder()
      encoder.outputFormatting = .sortedKeys
      let key = HKDF<SHA256>.deriveKey(
        inputKeyMaterial: SymmetricKey(data: secret),
        salt: Data(attempt.uuidString.utf8),
        info: try Data("brunch.synthetic/1".utf8) + encoder.encode(pin) + encoder.encode(route),
        outputByteCount: 32)
      return try MediaFixture(route.line(manifest: pin.manifest, epoch: pin.epoch), key: key)
    }

    func generate(on source: String) throws -> Reply {
      guard source == route.source else { throw Fault.identity }
      let signal = [Int32](
        repeating: source == "A" ? 2_097_152 : 4_194_304, count: MediaFixture.frames)
      return Reply(
        source: source, pid: ProcessInfo.processInfo.processIdentifier,
        packet: try codec().pack(index: 0, samples: signal))
    }
  }

  struct Reply: Codable {
    var source: String
    let pid: Int32
    var packet: Data
  }

  struct Trial {
    let id: UUID
    let pin: Pin
    let requests: [Request]

    init(_ player: Player) {
      let id = UUID()
      let pin = Pin(player)
      self.id = id
      self.pin = pin
      requests = InputPlan.duo.lines.map {
        Request(
          pin: pin, attempt: id, route: $0,
          secret: SymmetricKey(size: .bits256).withUnsafeBytes { Data($0) })
      }
    }

    // The two dedicated return channels are ordered by input, not by arrival.
    // Check the complete contents even when both peaks happen to match.
    func measure(_ replies: [Reply]) throws -> Reading {
      guard replies.map(\.source) == requests.map({ $0.route.source }) else { throw Fault.identity }
      let codecs = try requests.map { try $0.codec() }
      var mix = try RenderMix(lines: codecs.map(\.line))
      try mix.recall(db: [0, 0])
      var bank = try LineBank(codecs, depth: 2)
      for (codec, reply) in zip(codecs, replies).reversed() {
        try bank.enqueue(reply.packet, expecting: codec.line)
      }
      try bank.advance()
      let n = MediaFixture.frames
      guard bank.present == 3, bank.block.count == 2 * n,
        bank.block.prefix(n).allSatisfy({ $0 == 0.25 }),
        bank.block.suffix(n).allSatisfy({ $0 == 0.5 })
      else { throw Fault.payload }
      var output = [Float](repeating: 0, count: n)
      try bank.render(to: &mix, output: &output)
      let peaks = mix.strips.map(\.postPeak)
      guard peaks == [0.25, 0.5], mix.masterMuted, let master = output.map({ abs($0) }).max(),
        master == 0, output.allSatisfy({ $0 == 0 }),
        mix.strips.allSatisfy({ !$0.clip && !$0.missing })
      else { throw Fault.payload }
      return Reading(id: id, peaks: peaks, masterPeak: master)
    }
  }

  struct Reading {
    fileprivate let id: UUID
    let peaks: [Float]
    let masterPeak: Float
  }

  private var verified: Pin?
  private(set) var pending: Trial?
  private(set) var sources = [VirtualInput.a, .b]
  private(set) var peaks: [Float] = []
  private(set) var masterPeak: Float?
  private(set) var failed = false
  struct Timeout: Error { let source: String }
  private var timeout: Timeout?

  mutating func assign(_ source: VirtualInput, at i: Int) {
    guard sources.indices.contains(i), sources[i] != source else { return }
    sources[i] = source
    invalidate()
  }

  mutating func invalidate() {
    pending = nil
    verified = nil
    peaks = []
    masterPeak = nil
    failed = false
    timeout = nil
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
    if pending != nil { return "Checking signal…" }
    if let timeout {
      return timeout.source == route.source ? "Input \(route.source) timed out" : "Check again"
    }
    if failed { return "Signal check failed" }
    if let verified, !ready(for: player) { return "Old check · r\(verified.revision)" }
    return ready(for: player) ? "Signal verified" : "Unchecked"
  }

  mutating func begin(for player: Player) {
    invalidate()
    guard let plan = player.show.inputs, plan == .duo,
      sources.map(\.rawValue) == plan.lines.map(\.source)
    else { return }
    pending = Trial(player)
  }

  mutating func finish(_ result: Reading?, id: UUID, for player: Player, timeout: Timeout? = nil) {
    guard let trial = pending, trial.id == id else { return }
    invalidate()
    guard timeout == nil, trial.pin == Pin(player), let result, result.id == id else {
      failed = true
      self.timeout = timeout
      return
    }
    peaks = result.peaks
    masterPeak = result.masterPeak
    verified = trial.pin
  }

  // iPad and the single-process fixtures use the very same request and mixer.
  mutating func run(for player: Player) {
    begin(for: player)
    guard let trial = pending else { return }
    let result = try? trial.measure(trial.requests.map { try $0.generate(on: $0.route.source) })
    finish(result, id: trial.id, for: player)
  }
}
