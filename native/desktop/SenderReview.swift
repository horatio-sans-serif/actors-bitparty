import Foundation

extension MacSenders {
  // Offline review uses the real child executable. Only aggregate observations
  // leave this function. A stalled sender receives no request and no end marker.
  static func review(_ player: Player, first: SignedDocument, at file: URL) throws -> LineCheck {
    var check = LineCheck()
    check.begin(for: player)
    guard let trial = check.pending else { throw Fault.identity }
    let replies = try collect(trial)
    let good = try trial.measure(replies)
    check.finish(good, id: trial.id, for: player)
    guard check.ready(for: player) else { throw Fault.identity }
    var rejected = [String]()
    func reject(_ label: String, _ action: () throws -> Void) throws {
      do { try action() } catch {
        rejected.append(label)
        return
      }
      throw Fault.identity
    }
    func refuse(_ label: String, _ changed: [LineCheck.Reply]) throws {
      try reject(label) { _ = try trial.measure(changed) }
    }
    let a = replies[0]
    let b = replies[1]
    try refuse("missing", [a])
    try refuse("duplicate", [a, a])
    try refuse("swapped", [b, a])
    var swapped = replies
    swapped[0].packet = b.packet
    swapped[1].packet = a.packet
    try refuse("crossed-packets", swapped)
    var bad = a
    bad.packet[20] ^= 1
    try refuse("corrupt", [bad, b])
    var samples = [Int32](repeating: 2_097_152, count: MediaFixture.frames)
    samples[53] -= 1
    bad.packet = try trial.requests[0].codec().pack(index: 0, samples: samples)
    try refuse("same-peak", [bad, b])
    func change(_ name: String, _ alter: (inout LineCheck.Request) -> Void) throws {
      var request = trial.requests[0]
      alter(&request)
      let worker = try launch(request, on: "A")
      defer { worker.stop() }
      let reply = try worker.receive(by: .now() + .seconds(4))
      try refuse(name, [reply, b])
    }
    try change("publisher") { $0.pin.signer[0] ^= 1 }
    try change("revision") { $0.pin.revision += 1 }
    try change("epoch") { $0.pin.epoch += 1 }
    try change("manifest") { $0.pin.manifest = String(repeating: "b", count: 64) }
    try change("attempt") { $0.attempt = UUID() }
    let wrong = try launch(trial.requests[0], on: "B")
    defer { wrong.stop() }
    do {
      _ = try wrong.receive(by: .now() + .seconds(4))
      throw Fault.identity
    } catch Fault.payload { rejected.append("wrong-child") }

    var test = player
    func held(_ label: String) throws {
      guard !check.ready(for: test), check.peaks.isEmpty, check.masterPeak == nil else {
        throw Fault.stale
      }
      try reject(label) { try test.arm(first: first, check: check) }
      guard test.mode == .soundcheck, test.last == nil else { throw Fault.stale }
    }
    check.begin(for: player)
    guard let fresh = check.pending else { throw Fault.identity }
    try held("pending")
    try reject("replay") { _ = try fresh.measure(replies) }
    check.finish(good, id: trial.id, for: player)
    guard check.pending?.id == fresh.id else { throw Fault.sequence }
    try held("late")
    check.finish(good, id: fresh.id, for: player)
    try held("wrong-result")
    check.begin(for: player)
    guard let edit = check.pending else { throw Fault.sequence }
    let delayed = try self.check(edit)
    check.assign(.absent, at: 1)
    check.assign(.b, at: 1)
    check.finish(delayed, id: edit.id, for: player)
    try held("reassigned")

    check.begin(for: player)
    guard let stuck = check.pending else { throw Fault.sequence }
    let pipe = Pipe()
    let stalled = try Sender(source: "B", input: pipe)
    defer { stalled.stop() }
    do {
      _ = try stalled.receive(by: .now() + .milliseconds(150))
      throw Fault.identity
    } catch let timeout as LineCheck.Timeout {
      try pipe.fileHandleForWriting.close()
      check.finish(nil, id: stuck.id, for: player, timeout: timeout)
    }
    try held("timeout")
    guard check.failed, check.status(for: player, at: 0) == "Check again",
      check.status(for: player, at: 1) == "Input B timed out"
    else { throw Fault.payload }
    var recovered = check
    recovered.begin(for: player)
    guard let retry = recovered.pending else { throw Fault.sequence }
    recovered.finish(try self.check(retry), id: retry.id, for: player)
    try test.arm(first: first, check: recovered)
    guard test.mode == .armed else { throw Fault.sequence }
    let report: [String: Any] = [
      "mixer": ProcessInfo.processInfo.processIdentifier, "senders": replies.map(\.pid),
      "sources": replies.map(\.source), "bytes": replies.map { $0.packet.count },
      "frames": MediaFixture.frames, "manifest": player.manifest, "revision": player.show.revision,
      "peaks": good.peaks, "master": good.masterPeak, "rejected": rejected,
      "afterRetry": test.mode.rawValue,
    ]
    try JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys])
      .write(to: file)
    return check
  }
}
