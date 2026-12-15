import CryptoKit
import Foundation

private typealias TestKey = Curve25519.Signing.PrivateKey

private func sign(_ json: [String: Any], _ key: TestKey) throws -> SignedDocument {
  let body = try JSONSerialization.data(
    withJSONObject: json, options: [.sortedKeys, .withoutEscapingSlashes])
  return SignedDocument(
    body: String(decoding: body, as: UTF8.self), manifest: checksum(body),
    signature: Array(try key.signature(for: body)),
    publicKey: Array(key.publicKey.rawRepresentation))
}

func checkCues(_ bundle: SignedDocument, _ trust: Data, _ cues: [SignedDocument]) throws {
  var player = try Player(bundle: bundle, trust: trust)
  let rows = player.show.rows
  try check(
    rows.count == 3 && rows.map(\.bpm) == [104, 92, 96] && rows.map(\.guitar) == [15, 50, 15])
  try check(
    rows.map(\.vocal) == [8, 8, 8] && rows[1].pin == rows[2].pin && rows[1].id != rows[2].id)
  try check(cues.count == 100)
  let bad = SignedDocument(
    body: bundle.body.replacingOccurrences(of: "Glass", with: "Stone"),
    manifest: bundle.manifest, signature: bundle.signature, publicKey: bundle.publicKey)
  try reject { try Player(bundle: bad, trust: trust) }
  try reject { try Player(bundle: bundle, trust: Data(repeating: 1, count: 32)) }
  try reject { try player.accept(cues[0]) }
  try reject { try player.arm(first: cues[0]) }
  try player.soundcheck()
  try reject { try player.arm(first: cues[1]) }
  try player.arm(first: cues[0])
  try reject { try player.accept(cues[1]) }
  try reject { try player.accept(bundle) }
  let forged = SignedDocument(
    body: cues[0].body, manifest: cues[0].manifest,
    signature: cues[1].signature, publicKey: cues[0].publicKey)
  try reject { try player.accept(forged) }
  try check(player.active == nil && player.last == nil)
  var players = Array(repeating: player, count: 3)
  for (i, signature) in cues.enumerated() {
    for k in players.indices {
      try check(try players[k].accept(signature))
      try check(try !players[k].accept(signature))
      try check(players[k].active?.id == rows[i % 3].id && players[k].last?.sequence == i + 1)
      if i > 0 { try reject { try players[k].accept(cues[i - 1]) } }
      try check(try players[k].last == player.read(signature))
    }
  }
  try result(
    "cues",
    [
      "transitions": cues.count, "models": players.count, "duplicates": 300,
      "stale": 297, "wrongSlot": 0, "revision": player.show.revision,
    ])
  try result(
    "signedCues",
    [
      "committed": cues.count, "verifiedDeliveries": cues.count * 3,
      "rejectedWrongSigner": true, "rejectedOutOfOrder": true,
    ])
  try player.accept(cues[0])
  try player.local(slot: rows[1].id)
  try reject { try player.accept(cues[1]) }
  try player.review(snapshot: cues[27])
  guard let previous = player.pending else { throw Fault.sequence }
  try player.review(snapshot: cues[80])
  try reject { try player.rejoin(reviewed: previous) }
  try reject { try player.review(snapshot: cues[45]) }
  try player.local(slot: rows[1].id)
  try reject { try player.review(snapshot: cues[45]) }
  try player.review(snapshot: cues[80])
  try check(player.mode == .manual && player.active?.id == rows[1].id && player.last?.sequence == 1)
  guard let approved = player.pending else { throw Fault.gap }
  try player.rejoin(reviewed: approved)
  try check(player.active?.id == rows[2].id && player.mode == .live && player.last?.sequence == 81)
  try reject { try player.accept(cues[79]) }
  try reject { try player.rejoin(reviewed: approved) }
  try player.accept(cues[81])
  try check(player.last?.sequence == 82 && player.active?.id == rows[0].id)
  player.end()
  try reject { try player.accept(cues[82]) }
  try check(player.last?.sequence == 82 && player.mode == .ended)
  try result(
    "reconnect",
    [
      "lastBeforeDrift": 1, "obsoletePreview": 28, "resume": 81,
      "next": 82, "skipped": 79, "localBpm": 92, "rejoinedBpm": 96, "appliedIntermediate": 0,
    ])
  try checkHandoff(bundle)
}

// A test-only authority issues grants using ephemeral keys. No production key material is read.
private func checkHandoff(_ original: SignedDocument) throws {
  let root = TestKey()
  let next = TestKey()
  let stranger = TestKey()
  let fields = try JSONSerialization.jsonObject(with: Data(original.body.utf8)) as! [String: Any]
  let signed = try sign(fields, root)
  var player = try Player(bundle: signed, trust: root.publicKey.rawRepresentation)
  let rows = player.show.rows
  let rev = player.show.revision
  let current = player.epoch
  func cue(_ key: TestKey, _ epoch: Int, _ n: Int, _ row: String, _ revision: Int? = nil) throws
    -> SignedDocument
  {
    try sign(
      [
        "schema": "bandplan.activation/1", "manifest": signed.manifest,
        "epoch": epoch, "revision": revision ?? rev, "sequence": n, "slot": row,
      ], key)
  }
  func grant(_ key: TestKey, _ epoch: Int, _ n: Int) throws -> SignedDocument {
    try sign(
      [
        "schema": "bandplan.controller/1", "manifest": signed.manifest, "epoch": epoch,
        "revision": rev, "sequence": n, "key": Array(next.publicKey.rawRepresentation),
      ], key)
  }
  let first = try cue(root, current, 1, rows[0].id)
  try player.soundcheck()
  try player.arm(first: first)
  try player.accept(first)
  try reject { try player.accept(cue(root, current, 1, rows[1].id)) }
  try reject { try player.accept(cue(root, current, 2, "unknown")) }
  try reject { try player.accept(cue(root, current, 2, rows[1].id, rev - 1)) }
  let valid = try grant(root, current + 1, 1)
  try reject { try player.handoff(valid, tested: false) }
  try reject { try player.handoff(grant(stranger, current + 1, 1), tested: true) }
  try reject { try player.handoff(grant(root, current + 1, 2), tested: true) }
  try reject { try player.handoff(grant(root, current + 2, 1), tested: true) }
  try check(player.epoch == current && player.last?.sequence == 1)
  try player.handoff(valid, tested: true)
  try reject { try player.handoff(valid, tested: true) }
  try reject { try player.accept(cue(root, current, 2, rows[1].id)) }
  try reject { try player.accept(cue(root, current + 1, 2, rows[1].id)) }
  try reject { try player.accept(cue(next, current, 2, rows[1].id)) }
  try check(player.active?.id == rows[0].id && player.last?.sequence == 1)
  try player.accept(cue(next, current + 1, 2, rows[1].id))
  try check(player.active?.id == rows[1].id && player.last?.sequence == 2)
  try result(
    "handoff",
    [
      "epoch": player.epoch, "prior": current, "sequence": 2,
      "rejectedGrantCases": 5, "rejectedPostTransferCues": 3,
    ])
}
