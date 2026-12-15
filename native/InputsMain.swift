import Foundation

// Local, generated source buffers only. Accept signed documents from the
// supervisor's private pipe. No input filenames, hardware or network access.
@main enum InputTrial {
  struct Request: Decodable {
    let plan, show: SignedDocument
    let trust: [UInt8]
    let revision: Int
  }
  struct Block: Encodable {
    let absent: [String]
    let meters: [String: Float]
    let left, right: Float
  }
  struct Report: Encodable {
    let manifest: String
    let trials: [String: [Block]]
  }

  static func trial(_ request: Request, losing device: String) throws -> [Block] {
    var desk = try AssignedDesk(
      request.plan, show: request.show, trust: Data(request.trust), gigRevision: request.revision)
    var blocks = [Block]()
    // Warm up, reference, loss, first valid packet, recovery ramp, settled.
    for i in 0..<6 {
      for r in desk.routes.reversed() {
        if i == 2 && r.device == device { continue }
        let offset = r.device == "A" ? 0 : 4
        let inputs = (1...4).map {
          [Int32](repeating: Int32(($0 + offset) * 262144), count: MediaFixture.frames)
        }
        let data = try desk.packet(
          id: r.id, device: r.device, interface: r.interface, index: UInt32(i), inputs: inputs)
        try desk.enqueue(id: r.id, packet: data)
      }
      let result = try desk.take()
      let absent = desk.routes.indices.compactMap { result.missing[$0] ? desk.routes[$0].id : nil }
      blocks.append(
        Block(
          absent: absent, meters: result.meters, left: result.left.last!, right: result.right.last!)
      )
    }
    return blocks
  }
  static func main() {
    do {
      let input = FileHandle.standardInput.readDataToEndOfFile()
      let request = try JSONDecoder().decode(Request.self, from: input)
      let plan = try AssignedInputs.verify(
        request.plan, show: request.show, trust: Data(request.trust), gigRevision: request.revision)
      var trials = [String: [Block]]()
      for d in Set(plan.lines.map(\.device)) { trials[d] = try trial(request, losing: d) }
      let summary = Report(manifest: request.plan.manifest, trials: trials)
      FileHandle.standardOutput.write(try JSONEncoder().encode(summary))
    } catch { exit(1) }
  }
}
