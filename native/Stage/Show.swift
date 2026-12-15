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
struct SignedShow: Codable {
  let body, manifest: String
  let signature, publicKey: [UInt8]

  func verified(trust: Data) throws -> Show {
    let key = try Curve25519.Signing.PublicKey(rawRepresentation: trust)
    let bytes = Data(body.utf8)
    guard bytes.count < 1_048_576, Data(publicKey) == trust,
      key.isValidSignature(Data(signature), for: bytes)
    else { throw Fault.signature }
    guard checksum(bytes) == manifest else { throw Fault.manifest }
    let show = try JSONDecoder().decode(Show.self, from: bytes)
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

struct Player {
  let show: Show
  let manifest: String
  private(set) var last: Cue?
  private(set) var active: Occurrence?
  var nextSequence: Int { (last?.sequence ?? 0) + 1 }

  init(bundle: SignedShow, trust: Data) throws {
    show = try bundle.verified(trust: trust)
    manifest = bundle.manifest
  }
  // Only the local rehearsal imports fixture receipts. A verified device channel is a separate gate.
  @discardableResult mutating func accept(_ cue: Cue) throws -> Bool {
    guard cue.epoch == show.epoch else { throw Fault.stale }
    guard cue.revision == show.revision, cue.manifest == manifest else { throw Fault.manifest }
    if cue == last { return false }
    guard cue.sequence >= nextSequence else { throw Fault.stale }
    guard cue.sequence == nextSequence else { throw Fault.gap }
    guard let row = show.rows.first(where: { $0.id == cue.slot }) else { throw Fault.slot }
    active = row
    last = cue
    return true
  }
}
