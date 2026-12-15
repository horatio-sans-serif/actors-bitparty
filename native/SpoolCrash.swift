import CryptoKit
import Foundation

// Compiled into the disposable verifier only. Stop after the real file operation.
// The parent sends SIGKILL to its own child and retains the temporary key in memory.
func spoolBoundary(_ phase: String, _ sequence: Int) throws {
  guard sequence == 2 && CommandLine.arguments.last == phase else { return }
  try FileHandle.standardOutput.write(contentsOf: Data((phase + "\n").utf8))
  while true { pause() }
}

@main enum CrashProbe {
  static func main() {
    do {
      let args = CommandLine.arguments
      guard args.count == 4 else { throw Fault.payload }
      let input = FileHandle.standardInput
      func readBytes(_ count: Int) throws -> Data {
        var bytes = Data()
        while bytes.count < count {
          guard let part = try input.read(upToCount: count - bytes.count), !part.isEmpty else {
            throw Fault.payload
          }
          bytes.append(part)
        }
        return bytes
      }
      let key = SymmetricKey(data: try readBytes(32))
      let dir = URL(fileURLWithPath: args[1], isDirectory: true)
      let mode = args[3]
      var spool = try Spool(root: dir, gig: args[2], key: key, limit: 3 * (Spool.bytes + 28))
      if mode != "resume" {
        for i in 0..<3 { try spool.append(readBytes(Spool.bytes), sequence: i) }
        for i in [0, 2, 1] { try spool.upload(i) }
        _ = try spool.finish(expectedFrames: 3 * Spool.frames)
        throw Fault.sequence
      }
      let ids = spool.entries.map(\.sequence)
      guard ids == [0, 1, 2] else { throw Fault.gap }
      let pending = spool.entries.filter { !$0.confirmed }.map(\.sequence)
      for i in pending { try spool.upload(i) }
      var digest = SHA256()
      var length = 0
      let archive = try spool.finish(expectedFrames: 3 * Spool.frames)
      try archive.rebuild { bytes in
        digest.update(data: bytes)
        length += bytes.count
      }
      let result: [String: Any] = [
        "finalSHA256": archive.digest,
        "sequence": ids, "pendingOnOpen": pending, "remaining": spool.pendingBytes,
        "startFrames": spool.entries.map(\.startFrame), "bytes": length,
        "sha256": digest.finalize().map { String(format: "%02x", $0) }.joined(),
      ]
      try FileHandle.standardOutput.write(
        contentsOf: JSONSerialization.data(withJSONObject: result))
    } catch {
      FileHandle.standardError.write(Data("Recovery refused \(error)\n".utf8))
      exit(1)
    }
  }
}
