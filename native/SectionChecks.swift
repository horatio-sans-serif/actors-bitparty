import CryptoKit
import Foundation

struct SectionExport: Decodable {
  let trusted: [UInt8]
  let loaded, incoming: SignedDocument
  let copy: String
}

func checkSections(_ url: URL) throws {
  let sample = try JSONDecoder().decode(SectionExport.self, from: Data(contentsOf: url))
  let trust = Data(sample.trusted)
  var player = try Player(bundle: sample.loaded, trust: trust)
  try player.loadPractice(
    StudioReview(JSONEncoder().encode(sample.loaded), publisher: trust, current: player))
  try player.choose(slot: "slot-glass", inManifest: player.manifest)
  let update = try StudioReview(
    JSONEncoder().encode(sample.incoming), publisher: trust, current: player)
  try check(
    player.active?.chart.arrangement == nil && player.active?.chart.chords["glass.w1"] == "G")
  guard let changes = update.comparison?.changes else { throw Fault.manifest }
  try check(changes.map(\.id) == ["slot-glass", sample.copy])
  try check(
    changes.allSatisfy { $0.fields.contains("Arrangement · Verse → Chorus → Chorus → Chorus") })
  try player.loadPractice(update)
  guard let old = player.active, let a = old.chart.arrangement else { throw Fault.slot }
  try check(
    old.id == "slot-glass" && old.bpm == 96 && old.guitar == 15 && old.notes?.guitar?.capo == 3)
  let guitar = old.chart.score(guitar: true)
  let vocal = old.chart.score(guitar: false)
  let lines = [
    "Pale blue at the pier", "Bright,  come home!", "Bright,  come home!", "Light,  come home!",
  ]
  try check(guitar.count == 4 && vocal.count == 4 && Set(guitar.map(\.id)).count == 4)
  try check(a.order[1].section == a.order[2].section && a.order[2].section != a.order[3].section)
  for role in [guitar, vocal] {
    try check(role.flatMap(\.rows).filter { !$0.cue }.map(\.text) == lines)
    try check(role[1].rows[0].id == role[2].rows[0].id && role[1].rows[0].id != role[3].rows[0].id)
  }
  try check(
    guitar[0].rows[0].pieces[2].chord == "G" && guitar[0].rows[0].pieces[2].id == "glass.w2")
  try check(vocal.flatMap(\.rows).flatMap(\.pieces).allSatisfy { $0.chord == nil })
  try check(guitar[0].rows[1].text == "Bar 3 · Beat 2 · Dm · Hold")
  try check(vocal[0].rows[1].text == "Bar 3 · Beat 2 · Hold")
  try player.choose(slot: sample.copy, inManifest: player.manifest)
  try check(
    player.active?.bpm == 92 && player.active?.guitar == 50 && player.active?.pin == old.pin)
  try check(player.show.mix?.slots[sample.copy]?["brunch.vocal"]?.mute == true)
  let signer = Curve25519.Signing.PrivateKey()
  let key = signer.publicKey.rawRepresentation
  typealias Object = [String: Any]
  func sign(_ object: Object) throws -> SignedDocument {
    let bytes = try JSONSerialization.data(
      withJSONObject: object, options: [.sortedKeys, .withoutEscapingSlashes])
    return SignedDocument(
      body: String(decoding: bytes, as: UTF8.self), manifest: checksum(bytes),
      signature: Array(try signer.signature(for: bytes)), publicKey: Array(key))
  }
  let base = try JSONSerialization.jsonObject(with: Data(sample.incoming.body.utf8)) as! Object
  _ = try sign(base).verified(trust: key)
  let bad = [
    "downgrade", "dangling", "double", "gaps", "notes", "cue", "unused", "kind", "duplicate",
    "wrongPart", "missingWord", "overflow",
  ]
  for variant in bad {
    var doc = base
    if variant == "downgrade" { doc["schema"] = "bandplan.show/3" }
    var rows = doc["rows"] as! [Object]
    for i in [1, 2] {
      var chart = rows[i]["chart"] as! Object
      var graph = chart["arrangement"] as! Object
      var order = graph["order"] as! [Object]
      var sections = graph["sections"] as! [Object]
      var parts = sections[0]["parts"] as! [Object]
      var line = (parts[0]["lines"] as! [Object])[0]
      var words = line["words"] as! [String]
      var cue = (parts[1]["cues"] as! [Object])[0]
      switch variant {
      case "dangling": order[0]["section"] = "absent"
      case "double": words[0] = words[1]
      case "gaps": line["gaps"] = [""]
      case "notes": line["notes"] = "private"
      case "cue": cue["beat"] = 0
      case "unused": order.removeLast()
      case "kind": sections[0]["kind"] = "unknown"
      case "duplicate": order[1]["id"] = order[0]["id"]
      case "wrongPart": parts[0]["tag"] = "instrumental"
      case "missingWord": words[0] = "absent"
      case "overflow": cue["bar"] = Int.max
      default: break
      }
      line["words"] = words
      parts[0]["lines"] = [line]
      parts[1]["cues"] = [cue]
      sections[0]["parts"] = parts
      graph["order"] = order
      graph["sections"] = sections
      chart["arrangement"] = graph
      rows[i]["chart"] = chart
      rows[i]["pin"] = checksum(
        try JSONSerialization.data(
          withJSONObject: chart, options: [.sortedKeys, .withoutEscapingSlashes]))
    }
    doc["rows"] = rows
    let signed = try sign(doc)
    _ = try signed.authenticate(trust: key)
    try reject { try signed.verified(trust: key) }
  }
  try result(
    "section_native",
    ["manifest": player.manifest, "lines": lines, "visits": guitar.map(\.id), "invalid": bad])
}

func checkChords(_ url: URL) throws {
  let sample = try JSONDecoder().decode(SectionExport.self, from: Data(contentsOf: url))
  let trust = Data(sample.trusted)
  var player = try Player(bundle: sample.loaded, trust: trust)
  try player.loadPractice(StudioReview(JSONEncoder().encode(sample.loaded), publisher:trust, current:player))
  try player.choose(slot:"slot-glass",inManifest:player.manifest)
  let update = try StudioReview(JSONEncoder().encode(sample.incoming),publisher:trust,current:player)
  guard let old = player.active?.chart, let first = old.chordAnchors?["glass.w1"],
    let changes = update.comparison?.changes else { throw Fault.manifest }
  let expected = "Chords in Dm · Am → Dm → Am → Dm → F → Dm"
  try check(old.progression == "Chords in Dm · G" && old.leading("glass.w1","morning") == "mor")
  try check(changes.map(\.id) == ["slot-glass",sample.copy] && changes.allSatisfy {
    $0.fields.contains(expected) && $0.fields.contains("Am · morning · character 3")
      && $0.fields.contains("F · pier · character 2")
  })
  try player.loadPractice(update)
  guard let row = player.active, let markers = row.chart.chordAnchors else { throw Fault.slot }
  let chart = row.chart
  try check(markers.count == 2 && markers["glass.w1"]?.id == first.id && chart.progression == expected)
  try check(row.bpm == 96 && row.guitar == 15 && row.vocal == 8)
  let guitar = chart.score(guitar:true)
  let vocal = chart.score(guitar:false)
  let lines = ["Pale morning at the pier","Pale morning at the pier","Pale at the pier"]
  for score in [guitar,vocal] {
    try check(score.flatMap(\.rows).filter { !$0.cue }.map(\.text) == lines)
  }
  let marked = guitar.flatMap(\.rows).flatMap(\.pieces).filter { $0.chord != nil }
  let split = marked.map { [$0.leading, $0.chord!, $0.rest.trimmingCharacters(in:.whitespaces)] }
  try check(split == [["mo","Am","rning"],["mo","Am","rning"],["p","F","ier"]])
  try check(marked[0].id == marked[1].id && marked[0].id != marked[2].id)
  try check(guitar.flatMap(\.rows).filter(\.cue).map(\.text) == Array(repeating:"Bar 3 · Beat 2 · Dm · Hold",count:3))
  try check(vocal.flatMap(\.rows).filter(\.cue).map(\.text) == Array(repeating:"Bar 3 · Beat 2 · Hold",count:3))
  try check(vocal.flatMap(\.rows).flatMap(\.pieces).allSatisfy { $0.chord == nil && $0.leading.isEmpty })
  try player.choose(slot: sample.copy, inManifest: player.manifest)
  try check(player.active?.pin == row.pin && player.active?.bpm == 92 && player.active?.guitar == 50)
  let signer = Curve25519.Signing.PrivateKey()
  let key = signer.publicKey.rawRepresentation
  typealias Object = [String: Any]
  func sign(_ object:Object) throws -> SignedDocument {
    let bytes = try JSONSerialization.data(withJSONObject:object,options:[.sortedKeys,.withoutEscapingSlashes])
    return SignedDocument(body:String(decoding:bytes,as:UTF8.self),manifest:checksum(bytes),
      signature:Array(try signer.signature(for:bytes)),publicKey:Array(key))
  }
  let base = try JSONSerialization.jsonObject(with:Data(sample.incoming.body.utf8)) as! Object
  _ = try sign(base).verified(trust:key)
  let bad = ["downgrade","old","absent","dangling","fraction","negative","overflow","duplicate",
    "extra","summary","tamper","outside","empty"]
  for variant in bad {
    var doc = base
    if variant == "downgrade" { doc["schema"] = "bandplan.show/4" }
    if variant == "old" { doc["schema"] = "bandplan.show/3" }
    var rows = doc["rows"] as! [Object]
    for i in [1,2] {
      var c = rows[i]["chart"] as! Object
      var table = c["chordAnchors"] as! [String:Object]
      let word = "glass.w1"
      switch variant {
      case "outside": table["gone"] = ["id":"unused","offset":0]
      case "dangling": table["glass.w0"] = ["id":"unbound","offset":1]
      case "fraction": table[word]?["offset"] = 1.5
      case "negative": table[word]?["offset"] = -1
      case "overflow": table[word]?["offset"] = 7
      case "duplicate": table[word]?["id"] = markers[marked[2].id]!.id
      case "extra": table[word]?["text"] = "invalid"
      case "summary": c["chordSummary"] = "stale"
      case "tamper": table[word]?["offset"] = 1
      case "empty": table = [:]
      default: break
      }
      if variant == "absent" { c.removeValue(forKey:"chordAnchors") } else { c["chordAnchors"] = table }
      rows[i]["chart"] = c
      if variant != "tamper" { rows[i]["pin"] = try chartDigest(c) }
    }
    doc["rows"] = rows
    let signed = try sign(doc)
    _ = try signed.authenticate(trust:key)
    try reject { try signed.verified(trust:key) }
  }
  try result("chord_native",["manifest":player.manifest,"lines":lines,"split":split,
    "summary":chart.progression,"invalid":bad])
}
