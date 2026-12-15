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
  var inputs = LineCheck()
  inputs.run(for: player)
  try reject { try player.arm(first: cues[0], check: inputs) }
  try player.soundcheck()
  try checkReadiness(bundle, player, cues[0])
  try reject { try player.arm(first: cues[1], check: inputs) }
  try player.arm(first: cues[0], check: inputs)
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
  var inputs = LineCheck()
  inputs.run(for: player)
  try player.arm(first: first, check: inputs)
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

private func checkReadiness(_ bundle: SignedDocument, _ base: Player, _ first: SignedDocument)
  throws
{
  let root = TestKey()
  let fields = try JSONSerialization.jsonObject(with: Data(bundle.body.utf8)) as! [String: Any]
  func publication(_ delta: [String: Any], key: TestKey? = nil) throws -> Player {
    let signer = key ?? root
    let body = fields.merging(delta) { _, value in value }
    return try Player(bundle: sign(body, signer), trust: signer.publicKey.rawRepresentation)
  }
  var player = base
  var inputs = LineCheck()
  guard let plan = player.show.inputs, plan == .duo else { throw Fault.identity }
  let original = fields["inputs"] as! [String: Any]
  var lines = original["lines"] as! [[String: Any]]
  lines[1]["strip"] = 1
  let badPlans: [Any] = [
    NSNull(), original.merging(["lines": lines]) { _, value in value },
    original.merging(["rate": 44100]) { _, value in value },
    original.merging(["mixer": "elsewhere"]) { _, value in value },
  ]
  for bad in badPlans {
    let changed = try publication(["inputs": bad])
    inputs.run(for: changed)
    try check(!inputs.ready(for: changed) && inputs.peaks.isEmpty)
  }
  var chartOnly = fields
  chartOnly.removeValue(forKey: "inputs")
  let legacy = try sign(chartOnly, root)
  var practice = try Player(bundle: legacy, trust: root.publicKey.rawRepresentation)
  let review = try StudioReview(
    JSONEncoder().encode(legacy), publisher: root.publicKey.rawRepresentation, current: practice)
  inputs.run(for: practice)
  try check(!inputs.ready(for: practice))
  try practice.loadPractice(review)
  try check(practice.mode == .practice && practice.last == nil)
  try result(
    "signedInputs",
    [
      "ids": plan.lines.map(\.id), "rate": plan.rate, "legacyPractice": true,
      "refused": badPlans.count + 1,
    ])

  try reject { try player.arm(first: first, check: inputs) }
  inputs.run(for: player)
  try check(inputs.ready(for: player) && inputs.peaks == [0.25, 0.5] && inputs.masterPeak == 0)
  try result(
    "inputProbe", ["frames": plan.frames, "peaks": inputs.peaks, "master": inputs.masterPeak!])

  let invalid: [[VirtualInput]] = [[.absent, .b], [.a, .absent], [.b, .a], [.a, .a], [.b, .b]]
  for pair in invalid {
    inputs.assign(pair[0], at: 0)
    inputs.assign(pair[1], at: 1)
    try check(!inputs.ready(for: player))
    inputs.run(for: player)
    try reject { try player.arm(first: first, check: inputs) }
    try check(player.mode == .soundcheck && player.active == nil && player.last == nil)
  }
  inputs.assign(.a, at: 0)
  inputs.assign(.b, at: 1)
  try reject { try player.arm(first: first, check: inputs) }
  inputs.run(for: player)
  inputs.assign(.absent, at: 1)
  inputs.assign(.b, at: 1)
  try reject { try player.arm(first: first, check: inputs) }
  inputs.run(for: player)
  try player.arm(first: first, check: inputs)
  try check(player.mode == .armed && player.active == nil)
  try result(
    "inputGuard", ["blocked": invalid.map { $0.map(\.rawValue) }, "recheckRequired": true])

  let checked = try publication([:])
  inputs.run(for: checked)
  try check(inputs.ready(for: checked))
  let replacements = try [
    publication(["revision": checked.show.revision + 1]),
    publication(["epoch": checked.epoch + 1]),
    publication(["set": "Other"]),
    publication([:], key: TestKey()),
  ]
  for other in replacements {
    try check(!inputs.ready(for: other))
    var fresh = other
    try fresh.soundcheck()
    let activation = try sign(
      [
        "schema": "bandplan.activation/1", "manifest": fresh.manifest,
        "revision": fresh.show.revision, "epoch": fresh.epoch, "sequence": 1,
        "slot": fresh.show.rows[0].id,
      ], root)
    if fresh.owner == root.publicKey.rawRepresentation {
      try check(try fresh.read(activation).sequence == 1)
      try reject { try fresh.arm(first: activation, check: inputs) }
      try check(fresh.mode == .soundcheck)
    }
  }
  try check(replacements.last?.manifest == checked.manifest)
  try result(
    "checkBinding", ["foreignPinsRejected": replacements.count, "sameBytesNewSigner": true])
  try verifyStudioEffects(checked, replacements)
}

private func verifyStudioEffects(_ source: Player, _ replacements: [Player]) throws {
  var review = StudioEffectReview()
  review.start()
  guard let initial = review.request else { throw Fault.sequence }
  let reference = try Impulse.render(wet: 15).mono
  let broken: [[Float]] = [
    [], [0], Array(repeating: 0, count: 48000),
    Array(repeating: .nan, count: 48000), Array(repeating: 1, count: 48000),
  ]
  for invalid in broken {
    do {
      _ = try StudioEffects(source) { $0 == 50 ? invalid : reference }
      throw Fault.sequence
    } catch let reason as StudioEffects.Failure {
      try check(reason.role == "Guitar" && reason.wet == 50)
    }
  }
  do {
    _ = try StudioEffects(source) { wet in
      if wet == 8 { throw Fault.budget }
      return reference
    }
    throw Fault.sequence
  } catch let reason as StudioEffects.Failure {
    try check(reason.role == "Vocal" && reason.wet == 8)
    review.finish(.failure(reason), id: initial, source: source)
  }
  try check(!review.ready(for: source) && review.failure != nil && review.effects == nil)
  var presets = [Int]()
  let bank = try StudioEffects(source) { wet in
    presets.append(wet)
    return try Impulse.render(wet: wet).mono
  }
  try check(presets == [15, 8, 50] && bank.count == 3)
  review.start()
  guard let current = review.request else { throw Fault.sequence }
  review.finish(.success(bank), id: initial, source: source)
  try check(review.request == current && review.effects == nil)
  review.finish(.success(bank), id: current, source: source)
  try check(review.ready(for: source) && review.failure == nil)
  try result(
    "studioPreflight",
    [
      "presets": presets, "invalidSignals": broken.count,
      "renderFailure": true, "retry": true,
    ])

  for other in replacements {
    try check(!bank.matches(other))
    try reject { try bank.signal(for: other.show.rows[0], in: other, cue: nil, previous: nil) }
    review.start()
    guard let id = review.request else { throw Fault.sequence }
    review.finish(.success(bank), id: id, source: other)
    try check(review.effects == nil)
  }
  review.start()
  guard let canceled = review.request else { throw Fault.sequence }
  review = StudioEffectReview()
  review.finish(.success(bank), id: canceled, source: source)
  try check(!review.ready(for: source))
  try result(
    "studioBinding",
    [
      "foreignChecksRejected": replacements.count,
      "lateIgnored": true, "canceledIgnored": true,
    ])
}

func checkScenes(_ bundle: SignedDocument, trust: Data) throws {
  let legacy = try Player(bundle: bundle, trust: trust)
  let rows = legacy.show.rows
  try check(legacy.show.mix == nil && legacy.selectedScene == nil)
  let key = TestKey()
  let publisher = key.publicKey.rawRepresentation
  var doc = try JSONSerialization.jsonObject(with: Data(bundle.body.utf8)) as! [String: Any]
  doc["schema"] = "bandplan.show/2"
  typealias Object = [String: Any]
  let guitar = "brunch.guitar"
  let vocal = "brunch.vocal"
  let base: Object = [guitar: ["gainTenthsDb": -180, "mute": true] as Object]
  let copy: Object = [guitar: ["gainTenthsDb": 0, "mute": false] as Object]
  let slots: Object = [
    rows[1].id: copy,
    rows[0].id: [guitar: ["mute": false], vocal: ["gainTenthsDb": -125]] as Object,
  ]
  let valid: Object = ["defaults": base, "slots": slots]
  doc["mix"] = valid
  var refused = 0
  func refuse(_ field: String, _ value: Any?) throws {
    var bad = doc
    bad[field] = value
    let signed = try sign(bad, key)
    _ = try signed.authenticate(trust: publisher)
    try reject { try Player(bundle: signed, trust: publisher) }
    refused += 1
  }
  try refuse("schema", "bandplan.show/1")
  try refuse("schema", "bandplan.show/3")
  try refuse("inputs", nil)
  try refuse("mix", nil)
  try refuse("mix", ["defaults": base, "slots": ["missing": copy]])
  try refuse("mix", ["defaults": ["other": ["mute": true]], "slots": slots] as Object)
  try refuse("mix", ["defaults": base, "slots": slots, "masterMuted": false] as Object)
  try refuse("mix", ["defaults": Object(), "slots": Object()])
  for patch: Object in [
    [:], ["gainTenthsDb": 5], ["gainTenthsDb": -605], ["gainTenthsDb": -127],
    ["gainTenthsDb": false], ["gainTenthsDb": 0, "mute": NSNull()], ["mute": 0],
    ["mute": false, "route": "B"], ["mute": true, "label": "vocal"],
  ] {
    try refuse("mix", ["defaults": [guitar: patch], "slots": slots] as Object)
  }
  try result("sceneGuard", ["signedInvalid": refused, "legacy": legacy.show.schema])
  let signed = try sign(doc, key)
  let review = try StudioReview(JSONEncoder().encode(signed), publisher: publisher, current: legacy)
  var player = legacy
  try player.loadPractice(review)
  var desk = RehearsalDesk()
  func recall(_ index: Int) throws -> TestMeters {
    let row = rows[index]
    try player.choose(slot: row.id, inManifest: player.manifest)
    desk.bind(player.selectedScene)
    try check(player.show.inputs == .duo && player.active?.id == row.id)
    try check(!desk.pending && desk.masterMuted && desk.scene?.slot == row.id)
    let plan = desk.request(row, manifest: player.manifest, epoch: player.epoch)
    try check(plan.wet == [row.guitar, row.vocal])
    let meters = try plan.render()
    try check(meters.program == 0 && meters.input.allSatisfy { $0 > 0 })
    return meters
  }
  let partial = try recall(0)
  try check(desk.saved.level == [-18, -12.5] && desk.saved.mute == [false, false])
  try check(
    desk.scene?.lines[0].gainSource == "Show" && desk.scene?.lines[0].muteSource == "Occurrence")
  for i in 0...1 {
    try check(
      abs(20 * log10(Double(partial.post[i] / partial.input[i])) - desk.saved.level[i]) < 0.001)
  }
  let first = try recall(2)
  try check(desk.saved.level == [-18, -12] && desk.saved.mute == [true, false])
  try check(first.post[0] == 0 && first.post[1] > 0 && desk.scene?.lines[1].gainSource == "Safe")
  desk.draft.level[1] = -24
  desk.apply()
  desk.bind(player.selectedScene)
  try check(desk.saved.level[1] == -24 && desk.hasLocalLevels)
  desk.stageRecall()
  try check(desk.pending && desk.draft.level[1] == -12 && desk.saved.level[1] == -24)
  desk.undo()
  desk.draft.feed = .overload
  desk.draft.mute[1] = true
  let other = try recall(1)
  try check(
    desk.saved.level == [0, -12] && desk.saved.mute == [false, false] && desk.saved.feed == .both)
  try check(other.post[0] == other.input[0] && other.post[1] > 0)
  let back = try recall(2)
  try check(
    back.post == first.post && desk.saved.level == [-18, -12] && desk.saved.mute == [true, false])
  desk.masterMuted = false
  try player.choose(slot: rows[1].id, inManifest: player.manifest)
  desk.bind(player.selectedScene)
  try check(!desk.masterMuted)
  try result(
    "sceneLevels",
    [
      "guitarPost": [first.post[0], other.post[0], back.post[0]],
      "partialDb": [-18, -12.5], "masterPeak": [first.program, other.program, back.program],
      "lineIDs": InputPlan.duo.lines.map(\.id), "operatorSwitchPreserved": true,
    ])
}
