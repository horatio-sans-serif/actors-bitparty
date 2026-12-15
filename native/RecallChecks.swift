import Foundation

// Save and load are separate processes. Only temporary files contain the
// built-in unit's opaque state. The report records sizes and digests.
func recallRun(
  save: Bool, folder: URL, bundle: SignedDocument, trust: Data, cues: [SignedDocument]
) throws {
  var player = try Player(bundle: bundle, trust: trust)
  let presets = Set(player.show.rows.flatMap { [$0.guitar, $0.vocal] }).sorted()
  try check(presets == [8, 15, 50])
  var observed = [[String: Any]]()
  for wet in presets {
    let file = folder.appendingPathComponent("hall-\(wet).json")
    let snapshot: HallPreset
    let response: Impulse
    if save {
      snapshot = try HallPreset(wet: wet)
      try JSONEncoder().encode(snapshot).write(to: file, options: .withoutOverwriting)
      // Direct reference does not use the restored instance.
      response = try Impulse.measure(HallPreset.reference(wet))
    } else {
      let handle = try FileHandle(forReadingFrom: file)
      defer { try? handle.close() }
      let data = try handle.read(upToCount: 98_305) ?? Data()
      guard data.count <= 98_304 else { throw Fault.budget }
      snapshot = try JSONDecoder().decode(HallPreset.self, from: data)
      response = try Impulse.render(wet: wet, saved: snapshot)
    }
    let component = snapshot.component
    observed.append([
      "label": snapshot.label, "wet": snapshot.wet, "bytes": snapshot.state.count,
      "state": checksum(snapshot.state), "rate": snapshot.rate, "channels": snapshot.channels,
      "component": [component.type, component.subtype, component.manufacturer],
      "version": component.version, "reportedDelayFrames": response.delayFrames,
      "frames": response.frames,
      "left": response.mono.withUnsafeBytes { checksum(Data($0)) },
      "right": response.right.withUnsafeBytes { checksum(Data($0)) },
    ])
  }
  try result(
    save ? "direct" : "reopened",
    [
      "process": ProcessInfo.processInfo.processIdentifier, "manifest": player.manifest,
      "presets": observed,
    ])
  if save { return }

  let valid = try HallPreset(wet: 50)
  let other = try HallPreset(wet: 8)
  var refused = [String]()
  func invalid(_ name: String, _ change: (inout HallPreset) -> Void) throws {
    var modified = valid
    change(&modified)
    try reject { try modified.restore(expected: 50) }
    refused.append(name)
  }
  try invalid("type") { $0.component.type ^= 1 }
  try invalid("subtype") { $0.component.subtype ^= 1 }
  try invalid("manufacturer") { $0.component.manufacturer ^= 1 }
  try invalid("version") { $0.component.version ^= 1 }
  try invalid("label") { $0.label = "Large Hall" }
  try invalid("wet") { $0.wet = 15 }
  try invalid("rate") { $0.rate = 44100 }
  try invalid("channels") { $0.channels = 1 }
  try invalid("size") {
    $0.state = Data(repeating: 0, count: 65537)
    $0.digest = checksum($0.state)
  }
  try invalid("digest") { $0.state[0] ^= 1 }
  try invalid("malformed") {
    $0.state = Data([0, 1, 2])
    $0.digest = checksum($0.state)
  }
  try invalid("other-preset") {
    $0.state = other.state
    $0.digest = other.digest
  }
  try check(try HallPreset.validateDelay(0.002) == 96)
  for delay in [-1, 97.0 / 48000, .nan, .infinity] {
    try reject { try HallPreset.validateDelay(delay) }
  }
  try player.soundcheck()
  var lines = LineCheck()
  lines.run(for: player)
  try player.arm(first: cues[0], check: lines)
  try player.accept(cues[0])
  let slot = player.active?.id
  let selected = try player.read(cues[1])
  var rejectedWet = [Int]()
  try reject {
    try EffectCheck(player: player, signed: cues[1], selection: selected) { wet in
      if wet != 50 { return try Impulse.render(wet: wet).mono }
      rejectedWet.append(wet)
      return try Impulse.render(wet: wet, saved: other).mono
    }
  }
  try check(rejectedWet == [50] && player.last?.sequence == 1 && player.active?.id == slot)
  try check(player.active?.guitar == 15 && player.active?.vocal == 8)
  try result("guard", ["refused": refused, "delayRejected": 4, "heldWet": [15, 8], "cue": 1])
}
