import Foundation

func checkEffects(_ bundle: SignedDocument, trust: Data, receipts: [SignedDocument]) throws {
  var player = try Player(bundle: bundle, trust: trust)
  try player.soundcheck()
  var inputs = LineCheck()
  inputs.run(for: player)
  try player.arm(first: receipts[0], check: inputs)
  var desk = RehearsalDesk()
  desk.draft.level = [-9, -12]
  desk.draft.mute[1] = true
  desk.apply()
  var clipped = TestMeters()
  clipped.clip[0] = true
  desk.observe(clipped)
  let oldSettings = desk.saved

  var signals = [Int: [Float]]()
  for wet in [8, 15, 50] { signals[wet] = try Impulse.render(wet: wet).mono }
  func prepare(_ i: Int) throws -> EffectCheck {
    let selected = try player.read(receipts[i])
    var loaded = [Int]()
    let plan = try EffectCheck(player: player, signed: receipts[i], selection: selected) { wet in
      loaded.append(wet)
      guard let response = signals[wet] else { throw Fault.payload }
      return response
    }
    try check(loaded.count == Set(loaded).count)
    return plan
  }
  let first = try prepare(0)
  try check(first.changed == [false, false] && player.active == nil)
  try desk.advance(&player, signed: receipts[0], preview: .ready(first))
  let prior = desk.prepared
  let selected = try player.read(receipts[1])
  let plan = try prepare(1)
  let request = UUID()
  var pending = CuePreparation.testing(selected, request)
  pending.finish(plan, request: UUID())
  try check(pending.request == request && pending.check == nil)
  try reject { try desk.advance(&player, signed: receipts[1], preview: pending) }
  pending.finish(first, request: request)
  try check(pending.check == nil && pending.request == nil)
  try reject { try desk.advance(&player, signed: receipts[1], preview: pending) }
  try reject { try desk.advance(&player, signed: receipts[2], preview: .ready(plan)) }
  var changed = receipts[1].signature
  changed[0] ^= 1
  let wrong = SignedDocument(
    body: receipts[1].body, manifest: receipts[1].manifest,
    signature: changed, publicKey: receipts[1].publicKey)
  try reject { try desk.advance(&player, signed: wrong, preview: .ready(plan)) }
  var local = player
  try local.local(slot: local.show.rows[0].id)
  try reject { try desk.advance(&local, signed: receipts[1], preview: .ready(plan)) }
  try reject { try prepare(2) }
  try reject { try Impulse.render(wet: 101) }

  var bad = Array(repeating: Float(0), count: MediaFixture.rate)
  for kind in 0..<5 {
    switch kind {
    case 0: bad[0] = .nan
    case 1: bad[0] = .infinity
    case 2: bad[0] = 1
    case 3: bad[0] = 0
    default: bad.removeLast()
    }
    try reject {
      try EffectCheck(player: player, signed: receipts[1], selection: selected) { wet in
        if wet == 50 { return bad }
        guard let signal = signals[wet] else { throw Fault.payload }
        return signal
      }
    }
  }
  try reject {
    try EffectCheck(player: player, signed: receipts[1], selection: selected) { _ in
      throw Fault.budget
    }
  }
  try check(player.active?.guitar == 15 && player.nextSequence == 2 && desk.prepared == prior)
  try check(
    desk.request(player.show.rows[1], manifest: bundle.manifest, epoch: player.epoch).signal == nil)
  try check(
    desk.request(player.show.rows[0], manifest: bundle.manifest, epoch: player.epoch + 1).signal
      == nil)
  try check(desk.request(player.show.rows[0], manifest: "other", epoch: player.epoch).signal == nil)

  var maxError = 0.0
  var count = 0
  var different = 0
  var peak: Float = 0
  for i in 1...2 {
    let oldWet = i == 1 ? 15 : 50
    let newWet = i == 1 ? 50 : 15
    let retry = UUID()
    let checked = try prepare(i)
    let cue = try player.read(receipts[i])
    var preview = CuePreparation.testing(cue, retry)
    preview.finish(checked, request: retry)
    try check(checked.changed == [true, false] && player.active?.guitar == oldWet)
    guard let old = signals[oldWet], let new = signals[newWet], let voice = signals[8] else {
      throw Fault.payload
    }
    try check(checked.transition[1] == voice && checked.prepared.samples[1] == voice)
    for frame in 0..<48000 {
      let weight = min(1, max(0, Double(frame + 1 - 2400) / 480))
      let expected = Double(old[frame]) + weight * (Double(new[frame]) - Double(old[frame]))
      let x = checked.transition[0][frame]
      try check(x.isFinite && abs(x) < 1)
      maxError = max(maxError, abs(Double(x) - expected))
      peak = max(peak, abs(x))
      if weight > 0 && weight < 1 && x != old[frame] && x != new[frame] { different += 1 }
      count += 1
    }
    try desk.advance(&player, signed: receipts[i], preview: preview)
    try reject { try desk.advance(&player, signed: receipts[i], preview: preview) }
    guard let slot = player.active else { throw Fault.slot }
    try check(slot.guitar == newWet && slot.vocal == 8 && player.last == cue)
    let meter = desk.request(slot, manifest: player.manifest, epoch: player.epoch)
    try check(meter.signal == checked.prepared && meter.signal?.samples[0] == new)
    let output = try meter.render()
    try check(output.input[0] == new.map(abs).max() && output.input[1] == voice.map(abs).max())
    try check(desk.saved == oldSettings && desk.clip == [true, false] && desk.masterMuted)
    try check(output.post[0] > 0 && output.post[1] == 0 && output.program == 0)
  }
  try check(maxError < 0.0000001 && count == 96000 && different > 0)
  try result(
    "previewBinding",
    [
      "duplicateDenied": 2, "lateCompletionIgnored": true,
      "wrongSignerDenied": true, "manualModeHeld": true,
    ])
  try result(
    "previewHold",
    [
      "malformedResponses": 5, "renderFailureHeld": true,
      "priorWet": 15, "retryWet": 50,
    ])
  try result(
    "previewFade",
    [
      "maxError": maxError, "compared": count, "peak": peak,
      "mixedSamples": different, "boundary": 2400, "overlap": 480,
    ])
  try result(
    "previewSteady",
    [
      "unchangedVocalSamples": count, "meterReuses": 2,
      "controlsHeld": true, "masterMuted": desk.masterMuted,
    ])
}
