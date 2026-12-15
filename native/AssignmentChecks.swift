import CryptoKit
import Foundation

struct AssignmentExport: Decodable {
  let show, cue, shared, split: SignedDocument
  let trusted: [UInt8]
}

func checkAssignmentExport(_ url: URL) throws {
  let sample = try JSONDecoder().decode(AssignmentExport.self, from: Data(contentsOf: url))
  let trust = Data(sample.trusted)
  let cue =
    try JSONSerialization.jsonObject(with: sample.cue.authenticate(trust: trust)) as? [String: Any]
  try check(cue?["manifest"] as? String == sample.show.manifest)
  try check(cue?["slot"] as? String == "slot-glass")
  let shared = try AssignedInputs.verify(
    sample.shared, show: sample.show, trust: trust, gigRevision: 4)
  let split = try AssignedInputs.verify(
    sample.split, show: sample.show, trust: trust, gigRevision: 7)
  try check(shared.lines.map(\.channels) == [[1, 2], [3]])
  try check(split.lines.map(\.channels) == [[1, 2], [1]])
  try check(shared.lines.map(\.device) == ["A", "A"] && split.lines.map(\.device) == ["A", "B"])
  try reject {
    try AssignedInputs.verify(sample.shared, show: sample.show, trust: trust, gigRevision: 7)
  }
  let bad = SignedDocument(
    body: sample.shared.body, manifest: sample.shared.manifest,
    signature: sample.split.signature, publicKey: sample.shared.publicKey)
  try reject { try AssignedInputs.verify(bad, show: sample.show, trust: trust, gigRevision: 4) }

  // Sign malformed plans with a new fixture key. Failures here must exercise
  // plan validation, independently of the wrong-signature checks above.
  let signer = Curve25519.Signing.PrivateKey()
  func sign(_ bytes: Data) throws -> SignedDocument {
    SignedDocument(
      body: String(decoding: bytes, as: UTF8.self), manifest: checksum(bytes),
      signature: Array(try signer.signature(for: bytes)),
      publicKey: Array(signer.publicKey.rawRepresentation))
  }
  let fixture = try sign(Data(sample.show.body.utf8))
  let good = try sign(Data(sample.shared.body.utf8))
  func verify(_ doc: SignedDocument) throws -> AssignedInputs {
    try AssignedInputs.verify(
      doc, show: fixture, trust: signer.publicKey.rawRepresentation, gigRevision: 4)
  }
  _ = try verify(good)
  let mutations: [(String, Any)] = [
    ("person", "private"), ("channels", [2]), ("channels", [4, 5]), ("channels", [3, 1]),
    ("device", "C"), ("interface", "sim-B-4"), ("id", "brunch.guitar"), ("label", "Acoustic"),
    ("strip", 1), ("chain", "unavailable"), ("route", "live"), ("monitor", "live"),
    ("source", "Instrument"),
  ]
  for (field, value) in mutations {
    var raw = try JSONSerialization.jsonObject(with: Data(good.body.utf8)) as! [String: Any]
    var lines = raw["lines"] as! [[String: Any]]
    lines[1][field] = value
    raw["lines"] = lines
    let corrupt = try sign(
      JSONSerialization.data(withJSONObject: raw, options: [.sortedKeys, .withoutEscapingSlashes]))
    try reject { try verify(corrupt) }
  }
  for (field, value) in [
    ("setManifest", String(repeating: "0", count: 64) as Any), ("setRevision", 2), ("epoch", 2),
    ("rate", 44100), ("frames", 48),
  ] {
    var raw = try JSONSerialization.jsonObject(with: Data(good.body.utf8)) as! [String: Any]
    raw[field] = value
    let corrupt = try sign(
      JSONSerialization.data(withJSONObject: raw, options: [.sortedKeys, .withoutEscapingSlashes]))
    try reject { try verify(corrupt) }
  }
  try result(
    "assignment_native",
    [
      "shared": sample.shared.manifest, "split": sample.split.manifest,
      "set": sample.show.manifest, "invalidSignedPlans": mutations.count + 5, "rejectedStale": true,
      "rejectedSignature": true,
    ])
  let both = try exerciseInputDesk(sample.shared, show: sample.show, trust: trust, shared: true)
  let independent = try exerciseInputDesk(
    sample.split, show: sample.show, trust: trust, shared: false)
  try result("assignment_rejoin", ["shared": both, "split": independent])
}

private func exerciseInputDesk(
  _ doc: SignedDocument, show: SignedDocument, trust: Data, shared: Bool
) throws -> [String: Any] {
  var desk = try AssignedDesk(doc, show: show, trust: trust, gigRevision: shared ? 4 : 7)
  let labels = [
    "brunch.guitar": "Acoustic", "brunch.vocal": shared ? "Lead vocal" : "Backing vocal",
  ]
  try check(desk.labels == labels)
  let n = 96
  // Each source, input, packet and sample has a distinct integer amplitude.
  func pcm(_ channel: Int, _ index: Int, _ frame: Int) -> Int32 {
    Int32(channel * 262144 + index * 128 + frame)
  }
  func bank(_ device: String, _ block: Int) -> [[Int32]] {
    (1...4).map { ch in (0..<n).map { f in pcm(device == "A" ? ch : ch + 4, block, f) } }
  }
  try reject {
    try desk.packet(
      id: "brunch.guitar", device: "B", interface: "sim-B-4", index: 0, inputs: bank("B", 0))
  }
  let first = try desk.packet(
    id: "brunch.guitar", device: "A", interface: "sim-A-4", index: 0, inputs: bank("A", 0))
  try reject { try desk.enqueue(id: "brunch.vocal", packet: first) }
  var peak = 0.0
  var rows = [[String: Any]]()
  var old: Data?
  for i in 0..<8 {
    // Gap, one valid block, a second gap, then a complete two-block rejoin.
    // Reverse sender order each tick to detect routing by arrival position.
    for route in (i % 2 == 0 ? Array(desk.routes.reversed()) : desk.routes) {
      let packet = try desk.packet(
        id: route.id, device: route.device, interface: route.interface, index: UInt32(i),
        inputs: bank(route.device, i))
      if route.device == "A" && (i == 2 || i == 4) {
        if route.strip == 1 && i == 2 { old = packet }
        continue
      }
      if i == 5 && route.strip == 1 {
        try reject { try desk.enqueue(id: route.id, packet: old!) }
        var damaged = packet
        damaged[damaged.count - 1] ^= 1
        try reject { try desk.enqueue(id: route.id, packet: damaged) }
      }
      try desk.enqueue(id: route.id, packet: packet)
    }
    let reading = try desk.take()
    let absent = (2...5).contains(i)
    try check(reading.missing == [absent, shared && absent])
    try check(desk.labels == labels)
    try check(
      Set(reading.meters.keys)
        == Set(shared ? ["brunch.guitar"] : ["brunch.guitar", "brunch.vocal"]))
    for f in 0..<n {
      let t = Double(f + 1) / Double(n)
      func expected(_ channel: Int) -> Double {
        let x = Double(pcm(channel, i, f)) / 8_388_608
        if i == 0 { return x * t * t }
        if channel == 5 { return x }
        switch i {
        case 2: return Double(pcm(channel, 1, n - 1)) / 8_388_608 * (1 - t)
        case 3...5: return 0
        case 6: return x * t
        default: return x
        }
      }
      let vocal = expected(shared ? 3 : 5)
      peak = max(
        peak, abs(Double(reading.left[f]) - expected(1) - vocal),
        abs(Double(reading.right[f]) - expected(2) - vocal))
    }
    rows.append([
      "index": i, "missing": reading.missing, "left": reading.left, "right": reading.right,
      "meters": reading.meters, "labels": desk.labels,
    ])
  }
  try check(peak < 0.000001)
  try check(desk.losses == [2, shared ? 2 : 0])
  return ["blocks": rows, "maxError": peak, "losses": desk.losses, "samples": rows.count * n * 2]
}
