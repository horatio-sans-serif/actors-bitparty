import CryptoKit
import Foundation

private struct MetadataExport: Decodable {
  struct Stage: Decodable {
    let show, plan, cue: SignedDocument
  }
  let trusted: [UInt8]
  let copy: String
  let before, after: Stage
  let candidate: SignedDocument
}

func checkMetadataExport(_ url: URL) throws {
  let sample = try JSONDecoder().decode(MetadataExport.self, from: Data(contentsOf: url))
  let key = Data(sample.trusted)
  for state in [sample.before, sample.after] {
    let cue =
      try JSONSerialization.jsonObject(with: state.cue.authenticate(trust: key)) as? [String: Any]
    try check(cue?["slot"] as? String == "slot-glass")
    try check(cue?["manifest"] as? String == sample.before.show.manifest)
    _ = try AssignedInputs.verify(state.plan, show: state.show, trust: key, gigRevision: 3)
    try reject {
      try AssignedInputs.verify(state.plan, show: sample.candidate, trust: key, gigRevision: 3)
    }
  }
  let show = sample.before.show
  var player = try Player(bundle: show, trust: key)
  try player.loadPractice(StudioReview(JSONEncoder().encode(show), publisher: key, current: player))
  try player.choose(slot: sample.copy, inManifest: show.manifest)
  let proposed = try StudioReview(
    JSONEncoder().encode(sample.candidate), publisher: key, current: player)
  guard let diff = proposed.comparison else { throw Fault.manifest }
  try check(diff.changes.map(\.id) == ["slot-glass", sample.copy])
  for change in diff.changes {
    for line in [
      "Title Sea Glass → Sea Glass Suite", "Original artist — → Écho Trio", "Key G → B♭ minor",
      "Chart BPM 96 → 108", "Year — → 2026", "Source — → Studio sketch 4",
      "Copyright — → © Demo Ensemble",
    ] {
      try check(change.fields.contains(line))
    }
    try check(change.fields.contains("Tempo 96 → 108 BPM") == (change.id == "slot-glass"))
  }
  try check(player.active?.chart.title == "Sea Glass" && player.manifest == show.manifest)
  try player.loadPractice(proposed)
  try check(
    player.active?.id == sample.copy && player.active?.bpm == 92 && player.active?.guitar == 50)
  try check(player.active?.chart.title == "Sea Glass Suite" && player.active?.chart.bpm == 108)
  try reject { try player.loadPractice(proposed) }

  // Change both shared rows to isolate field validation from cross-row consistency.
  let signer = Curve25519.Signing.PrivateKey()
  let trust = signer.publicKey.rawRepresentation
  func sign(_ raw: [String: Any]) throws -> SignedDocument {
    let bytes = try JSONSerialization.data(withJSONObject: raw, options: [.sortedKeys])
    return SignedDocument(
      body: String(decoding: bytes, as: UTF8.self), manifest: checksum(bytes),
      signature: Array(try signer.signature(for: bytes)), publicKey: Array(trust))
  }
  guard
    let sampleBody = try JSONSerialization.jsonObject(with: Data(sample.candidate.body.utf8))
      as? [String: Any], let original = sampleBody["rows"] as? [[String: Any]]
  else { throw Fault.manifest }
  _ = try sign(sampleBody).verified(trust: trust)
  let mutations: [(String, Any)] = [
    ("title", ""), ("originalArtist", "x\ny"), ("year", 999), ("bpm", 401),
    ("provenance", NSNull()), ("copyright", String(repeating: "é", count: 121)), ("key", "Z"),
    ("notes", "private"), ("studioNotes", "private"), ("revision", 0),
  ]
  for (k, value) in mutations {
    var raw = sampleBody
    var rows = original
    for i in [1, 2] {
      guard var chart = rows[i]["chart"] as? [String: Any] else { throw Fault.manifest }
      chart[k] = value
      rows[i]["chart"] = chart
    }
    raw["rows"] = rows
    let bad = try sign(raw)
    _ = try bad.authenticate(trust: trust)
    try reject { try bad.verified(trust: trust) }
  }
  var inconsistent = sampleBody
  var rows = original
  rows[2]["pin"] = String(repeating: "0", count: 64)
  inconsistent["rows"] = rows
  let different = try sign(inconsistent)
  try reject { try different.verified(trust: trust) }
  try result(
    "metadata_native",
    [
      "loaded": show.manifest, "next": player.manifest, "invalid": mutations.count,
      "overridden": sample.copy, "changes": diff.changes.map(\.fields),
    ])
}
