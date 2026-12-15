import Dispatch
import Foundation

// Console transport for the process-boundary test. No UI-only method changes the report.
@main enum Probe {
  static func main() async {
    do {
      let args = CommandLine.arguments
      guard args.count == 4, let port = UInt16(args[1]) else { throw Fault.payload }
      let role = args[2]
      let dir = URL(fileURLWithPath: args[3])
      func load<T: Decodable>(_ name: String) throws -> T {
        try JSONDecoder().decode(
          T.self, from: Data(contentsOf: dir.appendingPathComponent(name + ".json")))
      }
      let bytes: [UInt8] = try load("publisher")
      let trust = Data(bytes)
      let client = try StudioLink(port: port, publisher: trust)
      var player = try Player(bundle: load("show"), trust: trust)
      let proposal = try await client.preview(from: player)
      func hashSamples(_ signal: [Float]) -> String {
        signal.withUnsafeBytes { checksum(Data($0)) }
      }
      let source = proposal.review.source
      var loads = [Int]()
      let effects = try StudioEffects(source) { wet in
        loads.append(wet)
        return try Impulse.render(wet: wet).mono
      }
      var reference = [String: String]()
      for wet in [8, 15, 50] {
        reference[String(wet)] = hashSamples(try Impulse.render(wet: wet).mono)
      }
      let fresh = try await client.current()
      var ticket = fresh.ticket
      var inputs = LineCheck()
      inputs.run(for: proposal.review.source)
      try player.join(proposal, confirmed: fresh.frame, check: inputs, effects: effects)
      var desk = RehearsalDesk()
      func emit(_ action: String, selection: (begin: UInt64, end: UInt64)? = nil) throws {
        guard let session = player.session else { throw Fault.sequence }
        desk.bind(player.selectedScene)
        // End the interval before hashing samples, rendering meters or writing a report.
        let bound = DispatchTime.now().uptimeNanoseconds
        var report: [String: Any] = [
          "pid": ProcessInfo.processInfo.processIdentifier,
          "epoch": session.applied.epoch, "revision": session.applied.revision,
          "renders": loads, "effectCue": session.signal?.cue?.sequence ?? 0,
          "responses": session.signal?.samples.map(hashSamples) ?? [],
          "role": role, "action": action, "manifest": player.manifest,
          "state": session.state.rawValue,
          "applied": session.applied.sequence, "latest": session.latest.sequence,
          "slot": player.active?.id ?? "", "bpm": player.active?.bpm ?? 0,
          "wet": role == "vocal" ? player.active?.vocal ?? 0 : player.active?.guitar ?? 0,
        ]
        if action == "clock" { report["uptime_ns"] = bound }
        if let selection {
          report["begin_ns"] = selection.begin
          report["selected_ns"] = selection.end
          report["bound_ns"] = bound
        }
        if action == "ready" { report["reference"] = reference }
        if let row = player.active {
          let meter = desk.request(
            row, manifest: player.manifest,
            epoch: player.epoch, studio: session.signal)
          guard let checked = meter.signal, checked == session.signal,
            checked.wet == [row.guitar, row.vocal]
          else { throw Fault.identity }
          if let scene = desk.scene {
            guard scene.slot == row.id, scene.manifest == player.manifest,
              scene.epoch == player.epoch
            else { throw Fault.identity }
            report["gain"] = meter.controls.level
            report["mute"] = meter.controls.mute
            report["pending"] = desk.pending
            report["masterMuted"] = meter.masterMuted
            if role == "mixer" {
              let peaks = try meter.render()
              report["input"] = peaks.input
              report["post"] = peaks.post
              report["program"] = peaks.program
              if let slot = session.latest.slot, let next = player.scene(for: slot) {
                report["rejoinChanges"] = desk.changes(on: next)
              }
            }
          }
        }
        let data = try JSONSerialization.data(withJSONObject: report, options: [.sortedKeys])
        try FileHandle.standardOutput.write(contentsOf: data + Data([10]))
      }
      func shouldReject<T>(_ test: () throws -> T) throws {
        do { _ = try test() } catch { return }
        throw Fault.identity
      }
      try emit("ready")
      while let action = readLine() {
        switch action {
        case "clock":
          break
        case "trim":
          guard role == "mixer", desk.scene != nil else { throw Fault.identity }
          desk.draft.level[1] = -24
          desk.apply()
          desk.draft.mute[1] = true
        case "stream":
          while player.session!.applied.sequence < 100 {
            let update = try await client.current(after: ticket)
            ticket = update.ticket
            let begin = DispatchTime.now().uptimeNanoseconds
            let changed = try player.observe(update.frame)
            let end = DispatchTime.now().uptimeNanoseconds
            guard player.session?.state == .following else { throw Fault.gap }
            if changed { try emit("cue", selection: (begin, end)) }
          }
          continue
        case "refresh":
          let update = try await client.current()
          try player.observe(update.frame)
        case "local":
          try player.chooseLocal(player.show.rows[0].id)
        case "disconnect":
          do {
            _ = try await client.current()
            throw Fault.identity
          } catch is URLError { player.holdStudio(.offline) }
        case "stale":
          let reviewed = player.session!.latest
          let changed = try await client.current()
          try shouldReject { try player.rejoinStudio(reviewed: reviewed, confirmed: changed.frame) }
        case "rejoin":
          let latest = player.session!.latest
          let update = try await client.current()
          try player.rejoinStudio(reviewed: latest, confirmed: update.frame)
        case "newShow":
          let update = try await client.current()
          try shouldReject { try player.observe(update.frame) }
          guard player.session?.state == .changed else { throw Fault.manifest }
        case "guard":
          let doc: SignedDocument = try load("snapshot")
          let challenge: String = try load("challenge")
          _ = try StageFrame(document: doc, key: trust, challenge: challenge)
          try shouldReject {
            try StageFrame(document: doc, key: trust, challenge: UUID().uuidString.lowercased())
          }
          try shouldReject {
            try StageFrame(document: doc, key: Data(repeating: 1, count: 32), challenge: challenge)
          }
          let invalid = SignedDocument(
            body: doc.body + " ", manifest: doc.manifest, signature: doc.signature,
            publicKey: doc.publicKey)
          try shouldReject { try StageFrame(document: invalid, key: trust, challenge: challenge) }
          var other = try Player(bundle: load("show"), trust: trust)
          let current = try await client.current()
          try shouldReject {
            try other.join(proposal, confirmed: current.frame, check: inputs, effects: effects)
          }
        default: throw Fault.payload
        }
        try emit(action)
      }
    } catch {
      FileHandle.standardError.write(Data("Follower failed \(error)\n".utf8))
      exit(1)
    }
  }
}
