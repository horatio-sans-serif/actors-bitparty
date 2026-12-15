import CryptoKit
import Foundation

enum Fault: Error {
  case signature, manifest, stale, slot, gap, sequence, identity, payload, budget, checksum
}
struct Word: Codable, Identifiable {
  let id: String
  let text: String
}
struct Chart: Codable {
  let title: String
  let key: String
  let words: [Word]
  let chords: [String: String]
}
struct Occurrence: Codable, Identifiable {
  let id, song, pin: String
  let chart: Chart
  let bpm, guitar, vocal: Int
}
struct Show: Codable {
  let scope, schema, set: String
  let epoch, revision: Int
  let rows: [Occurrence]
}
struct SignedDocument: Codable {
  let body, manifest: String
  let signature, publicKey: [UInt8]

  func authenticate(trust: Data) throws -> Data {
    let key = try Curve25519.Signing.PublicKey(rawRepresentation: trust)
    let bytes = Data(body.utf8)
    guard bytes.count < 1_048_576, Data(publicKey) == trust,
      key.isValidSignature(Data(signature), for: bytes)
    else { throw Fault.signature }
    guard checksum(bytes) == manifest else { throw Fault.manifest }
    return bytes
  }

  func verified(trust: Data) throws -> Show {
    let show = try JSONDecoder().decode(Show.self, from: authenticate(trust: trust))
    guard show.schema == "bandplan.show/1", show.scope == "brunch", show.epoch > 0,
      !show.rows.isEmpty, Set(show.rows.map(\.id)).count == show.rows.count,
      show.rows.allSatisfy({
        (20...400).contains($0.bpm) && (0...100).contains($0.guitar)
          && (0...100).contains($0.vocal) && $0.pin.count == 64
      })
    else { throw Fault.manifest }
    return show
  }
}
func checksum(_ data: Data) -> String {
  SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
}
struct Cue: Codable, Equatable {
  let manifest: String
  let revision, epoch, sequence: Int
  let slot: String
}

private struct Tag: Decodable { let schema: String }
private struct Grant: Decodable {
  let manifest: String
  let revision, epoch, sequence: Int
  let key: [UInt8]
}

enum Playback: String {
  case prepared = "Prepared"
  case soundcheck = "Soundcheck"
  case armed = "Armed"
  case live = "Following controller"
  case manual = "Local only"
  case ended = "Ended"
}

struct Player {
  let show: Show
  let manifest: String
  private let owner: Data
  private var controller: Data
  private(set) var epoch: Int
  private(set) var mode: Playback = .prepared
  private(set) var last: Cue?
  private(set) var active: Occurrence?
  private(set) var pending: Cue?
  private var newestSnapshot: Cue?
  var nextSequence: Int { (last?.sequence ?? 0) + 1 }

  init(bundle: SignedDocument, trust: Data) throws {
    show = try bundle.verified(trust: trust)
    manifest = bundle.manifest
    epoch = show.epoch
    owner = trust
    controller = trust
  }

  mutating func soundcheck() throws {
    guard mode == .prepared else { throw Fault.sequence }
    mode = .soundcheck
  }
  mutating func arm(first: SignedDocument) throws {
    guard mode == .soundcheck, try read(first).sequence == 1 else { throw Fault.sequence }
    mode = .armed
  }
  mutating func end() {
    mode = .ended
    pending = nil
  }

  func read(_ signed: SignedDocument) throws -> Cue {
    let decoder = JSONDecoder()
    let bytes = try signed.authenticate(trust: controller)
    guard try decoder.decode(Tag.self, from: bytes).schema == "bandplan.activation/1" else {
      throw Fault.payload
    }
    let cue = try decoder.decode(Cue.self, from: bytes)
    guard cue.epoch == epoch else { throw Fault.stale }
    guard cue.revision == show.revision, cue.manifest == manifest else { throw Fault.manifest }
    guard cue.sequence > 0, cue.sequence < Int.max else { throw Fault.sequence }
    guard show.rows.contains(where: { $0.id == cue.slot }) else { throw Fault.slot }
    return cue
  }

  @discardableResult mutating func accept(_ signed: SignedDocument) throws -> Bool {
    guard mode == .armed || mode == .live else { throw Fault.sequence }
    let cue = try read(signed)
    if cue == last { return false }
    guard cue.sequence >= nextSequence else { throw Fault.stale }
    guard cue.sequence == nextSequence else { throw Fault.gap }
    follow(cue)
    return true
  }

  private mutating func follow(_ cue: Cue) {
    active = show.rows.first(where: { $0.id == cue.slot })
    last = cue
    newestSnapshot = nil
    pending = nil
    mode = .live
  }

  // Manual changes are visible here only and never issue a controller command.
  mutating func local(slot: String) throws {
    guard mode == .live || mode == .manual else { throw Fault.sequence }
    guard let selected = show.rows.first(where: { $0.id == slot }) else { throw Fault.slot }
    active = selected
    mode = .manual
    pending = nil
  }

  mutating func review(snapshot: SignedDocument) throws {
    guard mode == .manual, let last else { throw Fault.sequence }
    let latest = try read(snapshot)
    let floor = newestSnapshot ?? last
    guard latest.sequence > floor.sequence || latest == floor else { throw Fault.stale }
    newestSnapshot = latest
    pending = latest
  }

  mutating func rejoin(reviewed: Cue) throws {
    guard mode == .manual, pending == reviewed else { throw Fault.stale }
    follow(reviewed)
  }

  // Rehearsal only. A local operator must explicitly confirm the replacement's check.
  mutating func handoff(_ grant: SignedDocument, tested: Bool) throws {
    guard mode == .live, tested, let last, epoch < Int.max else { throw Fault.identity }
    let bytes = try grant.authenticate(trust: owner)
    let decoder = JSONDecoder()
    guard try decoder.decode(Tag.self, from: bytes).schema == "bandplan.controller/1" else {
      throw Fault.payload
    }
    let g = try decoder.decode(Grant.self, from: bytes)
    guard g.manifest == manifest, g.revision == show.revision, g.sequence == last.sequence,
      g.epoch == epoch + 1, Data(g.key) != controller
    else { throw Fault.stale }
    let key = try Curve25519.Signing.PublicKey(rawRepresentation: Data(g.key))
    controller = key.rawRepresentation
    epoch = g.epoch
  }
}
