import CryptoKit
import Foundation

// One private stereo recording per rehearsal directory. The receiver uses
// fixed object names derived from the supplied gig and sequence, never paths
// taken from the decoded index. Only the local fixture owns these files.
struct FinalArchive {
  private struct Manifest: Codable {
    let schema, gig: String
    let frames: Int
    let ranges: [Segment]
  }
  private static let schema = "brunch.archive/1"
  private let folder: URL
  private let key: SymmetricKey
  private(set) var ranges: [Segment]
  let frames: Int
  let digest: String
  var complete: Bool { !ranges.contains { $0.gap != nil } }

  static func path(_ folder: URL, _ gig: String) -> URL {
    folder.appendingPathComponent(gig + "-archive.sealed")
  }

  private static func validate(_ entries: [Segment], gig: String, frames: Int) throws {
    guard gig.utf8.count == 64, gig.allSatisfy(\.isHexDigit) else { throw Fault.identity }
    guard !entries.isEmpty, frames > 0, frames % Spool.frames == 0,
      frames / Spool.frames == entries.count
    else { throw Fault.gap }
    for (i, item) in entries.enumerated() {
      guard item.sequence == i, item.startFrame == i * Spool.frames,
        item.frames == Spool.frames, item.identifier == "\(gig)-stereo-\(i)"
      else { throw Fault.gap }
      if let gap = item.gap {
        guard !gap.isEmpty, !item.confirmed, item.bytes == 0,
          item.cipherDigest.isEmpty, item.pcmDigest.isEmpty
        else { throw Fault.gap }
      } else {
        guard item.confirmed, item.bytes == Spool.sealedBytes,
          item.cipherDigest.count == 64, item.pcmDigest.count == 64
        else { throw Fault.checksum }
      }
    }
  }

  private static func checkObjects(_ entries: [Segment], gig: String, folder: URL) throws {
    let expected = Set(entries.filter { $0.gap == nil }.map(\.identifier))
    let actual = try FileManager.default.contentsOfDirectory(atPath: folder.path)
      .filter { $0.hasPrefix(gig + "-stereo-") }
    guard Set(actual) == expected else { throw Fault.gap }
  }

  private static func regular(_ file: URL) throws -> Data {
    let type = try file.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey])
    guard type.isRegularFile == true, type.isSymbolicLink == false else { throw Fault.identity }
    return try Data(contentsOf: file)
  }

  private static func pcm(_ item: Segment, folder: URL, key: SymmetricKey) throws -> Data {
    let sealed = try regular(folder.appendingPathComponent(item.identifier))
    guard sealed.count == item.bytes, checksum(sealed) == item.cipherDigest else {
      throw Fault.checksum
    }
    let audio = try AES.GCM.open(
      AES.GCM.SealedBox(combined: sealed), using: key,
      authenticating: Data(item.identifier.utf8))
    guard audio.count == Spool.bytes, checksum(audio) == item.pcmDigest else {
      throw Fault.checksum
    }
    return audio
  }

  // Require a frame count supplied independently by the capture owner. A
  // perfectly contiguous prefix is insufficient. Verify even the last object
  // before a caller can advertise an intact recording.
  init(
    folder: URL, gig: String, key: SymmetricKey, expectedFrames: Int,
    expectedDigest: String? = nil
  ) throws {
    guard gig.utf8.count == 64, gig.allSatisfy(\.isHexDigit) else { throw Fault.identity }
    let sealed = try Self.regular(Self.path(folder, gig))
    let hash = checksum(sealed)
    if let expectedDigest, expectedDigest != hash { throw Fault.checksum }
    let bytes = try AES.GCM.open(
      AES.GCM.SealedBox(combined: sealed), using: key,
      authenticating: Data((Self.schema + "/" + gig).utf8))
    let decoded = try JSONDecoder().decode(Manifest.self, from: bytes)
    guard decoded.schema == Self.schema, decoded.gig == gig,
      decoded.frames == expectedFrames
    else { throw Fault.manifest }
    try Self.validate(decoded.ranges, gig: gig, frames: expectedFrames)
    try Self.checkObjects(decoded.ranges, gig: gig, folder: folder)
    for item in decoded.ranges where item.gap == nil {
      _ = try Self.pcm(item, folder: folder, key: key)
    }
    self.folder = folder
    self.key = key
    digest = hash
    frames = expectedFrames
    ranges = decoded.ranges
  }

  // Publish a finished index with a no-replace link, exactly like the segment
  // sink. Retrying compares the decoded index, not a fresh random nonce.
  static func publish(
    _ entries: [Segment], folder: URL, gig: String,
    key: SymmetricKey, expectedFrames: Int
  ) throws -> FinalArchive {
    try validate(entries, gig: gig, frames: expectedFrames)
    try checkObjects(entries, gig: gig, folder: folder)
    let target = path(folder, gig)
    let fs = FileManager.default
    if !fs.fileExists(atPath: target.path) {
      for item in entries where item.gap == nil { _ = try pcm(item, folder: folder, key: key) }
      let index = Manifest(schema: schema, gig: gig, frames: expectedFrames, ranges: entries)
      guard
        let data = try AES.GCM.seal(
          JSONEncoder().encode(index), using: key,
          authenticating: Data((schema + "/" + gig).utf8)
        ).combined
      else { throw Fault.payload }
      let staging = folder.appendingPathComponent("." + UUID().uuidString + ".incoming")
      try data.write(to: staging, options: .withoutOverwriting)
      defer { try? fs.removeItem(at: staging) }
      do { try fs.linkItem(at: staging, to: target) } catch {
        if !fs.fileExists(atPath: target.path) { throw error }
      }
    }
    let saved = try FinalArchive(folder: folder, gig: gig, key: key, expectedFrames: expectedFrames)
    guard saved.ranges == entries else { throw Fault.manifest }
    return saved
  }

  // Strict playback never starts on a known gap. Timeline visitors can
  // display the interruption and retain later ranges at their original times.
  func visit(_ block: (Segment, Data?) throws -> Void) throws {
    for item in ranges {
      let bytes = try item.gap == nil ? Self.pcm(item, folder: folder, key: key) : nil
      try block(item, bytes)
    }
  }
  func rebuild(_ consume: (Data) throws -> Void) throws {
    guard complete else { throw Fault.gap }
    try visit { _, bytes in
      guard let bytes else { throw Fault.gap }
      try consume(bytes)
    }
  }
}
