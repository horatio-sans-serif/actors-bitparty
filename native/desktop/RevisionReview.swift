import CryptoKit
import Foundation

/// Drive the real file reader from a disposable paired publisher, not the installed key.
struct RevisionFiles {
  let original, next: URL
  let key: Data
  init(folder: URL) throws {
    original = folder.appendingPathComponent("revision-loaded.json")
    next = folder.appendingPathComponent("revision-incoming.json")
    key = Data(
      try JSONDecoder().decode(
        [UInt8].self,
        from: Data(contentsOf: folder.appendingPathComponent("revision-publisher.json"))))
  }
  func review(_ p: Player) throws -> StudioReview {
    try StudioReview.readFile(next, publisher: key, current: p)
  }
  func load(_ p: inout Player) throws {
    let plan = try StudioReview.readFile(original, publisher: key, current: p)
    try p.loadPractice(plan)
  }
  func refusals(base: Player, cue: SignedDocument) throws -> [String] {
    var refused = [String]()
    func reject<T>(_ name: String, _ test: () throws -> T) throws {
      do { _ = try test() } catch Fault.stale {
        refused.append(name)
        return
      } catch Fault.budget {
        refused.append(name)
        return
      }
      throw Fault.identity
    }
    var p = base
    let initial = try StudioReview.readFile(original, publisher: key, current: p)
    try p.soundcheck()
    var lines = LineCheck()
    lines.run(for: p)
    try p.arm(first: cue, check: lines)
    try reject("armed") { try p.loadPractice(initial) }
    try reject("armedReview") { try review(p) }
    try p.accept(cue)
    let active = p.active?.id
    try reject("live") { try p.loadPractice(initial) }
    try reject("liveReview") { try review(p) }
    guard p.mode == .live, p.active?.id == active, p.manifest == base.manifest else {
      throw Fault.stale
    }
    p = base
    try load(&p)
    try reject("same") { try StudioReview.readFile(original, publisher: key, current: p) }
    let old = p.manifest
    let missing = try review(p)
    guard missing.comparison?.losesSelection == true else { throw Fault.slot }
    var removed = p
    try removed.loadPractice(missing)
    guard removed.mode == .practice, removed.active == nil, removed.last == nil else {
      throw Fault.slot
    }
    try p.choose(slot: "slot-glass", inManifest: old)
    try reject("selection") { try p.loadPractice(missing) }
    guard p.manifest == old, p.active?.id == "slot-glass" else { throw Fault.stale }
    let plan = try review(p)
    let doc = try JSONDecoder().decode(SignedDocument.self, from: Data(contentsOf: next))
    let other = Curve25519.Signing.PrivateKey()
    let pub = other.publicKey.rawRepresentation
    let signed = SignedDocument(
      body: doc.body, manifest: doc.manifest,
      signature: Array(try other.signature(for: Data(doc.body.utf8))), publicKey: Array(pub))
    let bytes = try JSONEncoder().encode(signed)
    try reject("publisher") { try StudioReview(bytes, publisher: pub, current: p) }
    try p.loadPractice(plan)
    try reject("replay") { try p.loadPractice(plan) }
    try reject("rollback") { try StudioReview.readFile(original, publisher: key, current: p) }
    guard p.manifest == doc.manifest, p.active?.id == "slot-glass",
      p.active?.bpm == 108, p.active?.notes?.guitar?.capo == 0
    else { throw Fault.slot }
    return refused
  }
}
