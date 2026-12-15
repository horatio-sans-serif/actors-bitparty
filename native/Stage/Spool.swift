import CryptoKit
import Foundation

// A single recorder owns this index. All file I/O runs away from audio processing.
// The simulated receiver is a second local folder. No keys, URLs or live audio are persisted.
struct Segment: Codable, Equatable {
  let sequence: Int
  let startFrame: Int
  let frames: Int
  let identifier: String
  let bytes: Int
  let cipherDigest: String
  let pcmDigest: String
  var confirmed: Bool
  var gap: String?
}

enum Cut: Error { case beforeCommit, beforeAck }

struct Spool {
  static let frames = 5 * 48000
  static let bytes = frames * 2 * 3
  // Combined AES-GCM uses a 12-byte nonce and a 16-byte tag.
  static let sealedBytes = bytes + 12 + 16
  static let seconds = frames / MediaFixture.rate
  let local, sink: URL
  let gig: String
  let key: SymmetricKey
  let limit: Int
  private(set) var entries: [Segment] = []
  var pendingBytes: Int { entries.reduce(0) { $0 + ($1.confirmed ? 0 : $1.bytes) } }
  private var index: URL { local.appendingPathComponent("index.sealed") }
  private var closed: URL { local.appendingPathComponent("closed.sealed") }
  private var final: URL { FinalArchive.path(sink, gig) }
  private(set) var finalDigest: String?
  private func name(_ i: Int) -> String { "\(gig)-stereo-\(i)" }
  private func seal(_ bytes: Data, id: String) throws -> Data {
    guard let result = try AES.GCM.seal(bytes, using: key, authenticating: Data(id.utf8)).combined
    else {
      throw Fault.payload
    }
    return result
  }
  private func open(_ bytes: Data, id: String) throws -> Data {
    try AES.GCM.open(AES.GCM.SealedBox(combined: bytes), using: key, authenticating: Data(id.utf8))
  }
  init(root: URL, gig: String, key: SymmetricKey, limit: Int) throws {
    guard limit > 0, gig.utf8.count == 64, gig.allSatisfy(\.isHexDigit) else {
      throw Fault.identity
    }
    self.gig = gig
    self.key = key
    self.limit = limit
    local = root.appendingPathComponent("spool")
    sink = root.appendingPathComponent("private-test-sink")
    let fs = FileManager.default
    for folder in [local, sink] {
      try fs.createDirectory(
        at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
    }
    if fs.fileExists(atPath: index.path) {
      let bytes = try open(Data(contentsOf: index), id: gig + "-index")
      entries = try JSONDecoder().decode([Segment].self, from: bytes)
      for (i, entry) in entries.enumerated() {
        guard entry.sequence == i, entry.identifier == name(i),
          entry.startFrame == i * Self.frames, entry.frames == Self.frames
        else { throw Fault.gap }
        if entry.gap != nil { continue }
        let dir = entry.confirmed ? sink : local
        _ = try checked(entry, at: dir)
      }
    }
    if fs.fileExists(atPath: closed.path) || fs.fileExists(atPath: final.path) {
      let receipt =
        fs.fileExists(atPath: closed.path) ? try checksum(Data(contentsOf: closed)) : nil
      let archive = try FinalArchive(
        folder: sink, gig: gig, key: key,
        expectedFrames: entries.count * Self.frames, expectedDigest: receipt)
      guard archive.ranges == entries else { throw Fault.manifest }
      try remember(archive)
    }
    // One writer can leave at most one complete unindexed segment. Authenticate it
    // against this gig and exact sequence before admitting it. Never infer a gap.
    let allowed = Set(entries.map(\.identifier))
    let next = name(entries.count)
    for folder in [local, sink] {
      let files = try fs.contentsOfDirectory(atPath: folder.path)
      for file in files where file.hasPrefix(gig + "-stereo-") && !allowed.contains(file) {
        guard finalDigest == nil && folder == local && file == next else { throw Fault.gap }
      }
    }
    let orphan = local.appendingPathComponent(next)
    if fs.fileExists(atPath: orphan.path) {
      let sealed = try Data(contentsOf: orphan)
      guard sealed.count == Self.sealedBytes else { throw Fault.checksum }
      let pcm = try open(sealed, id: next)
      try record(sealed, pcm: pcm)
    }
    // A confirmed copy can remain if the recorder stopped after committing the
    // acknowledgement. Verify both copies before reclaiming that local file.
    for entry in entries where entry.confirmed {
      let source = local.appendingPathComponent(entry.identifier)
      if fs.fileExists(atPath: source.path) {
        _ = try checked(entry, at: local)
        try fs.removeItem(at: source)
      }
    }
  }

  private mutating func commit(_ next: [Segment]) throws {
    let bytes = try seal(JSONEncoder().encode(next), id: gig + "-index")
    try bytes.write(to: index, options: .atomic)
    entries = next
  }
  private func checked(_ item: Segment, at folder: URL) throws -> Data {
    let blob = try Data(contentsOf: folder.appendingPathComponent(item.identifier))
    guard blob.count == item.bytes, checksum(blob) == item.cipherDigest else {
      throw Fault.checksum
    }
    return blob
  }
  mutating func append(_ pcm: Data, sequence: Int, interrupt: Bool = false) throws {
    guard finalDigest == nil, !FileManager.default.fileExists(atPath: final.path),
      !FileManager.default.fileExists(atPath: closed.path)
    else { throw Fault.sequence }
    guard sequence == entries.count, pcm.count == Self.bytes else { throw Fault.sequence }
    let id = name(sequence)
    guard !FileManager.default.fileExists(atPath: local.appendingPathComponent(id).path) else {
      throw Fault.sequence
    }
    let start = sequence * Self.frames
    guard pendingBytes <= limit - Self.sealedBytes else {
      try commit(
        entries + [
          Segment(
            sequence: sequence, startFrame: start, frames: Self.frames,
            identifier: id, bytes: 0, cipherDigest: "", pcmDigest: "", confirmed: false,
            gap: "spool capacity")
        ])
      throw Fault.budget
    }
    let bytes = try seal(pcm, id: id)
    guard bytes.count == Self.sealedBytes else { throw Fault.checksum }
    try bytes.write(to: local.appendingPathComponent(id), options: .atomic)
    #if SPOOL_CRASH_TESTS
      try spoolBoundary("save", sequence)
    #endif
    if interrupt { throw Cut.beforeCommit }
    try record(bytes, pcm: pcm)
  }

  private mutating func record(_ bytes: Data, pcm: Data) throws {
    let sequence = entries.count
    let id = name(sequence)
    let start = sequence * Self.frames
    try commit(
      entries + [
        Segment(
          sequence: sequence, startFrame: start, frames: Self.frames,
          identifier: id, bytes: bytes.count, cipherDigest: checksum(bytes),
          pcmDigest: checksum(pcm), confirmed: false, gap: nil)
      ])
  }

  mutating func upload(_ sequence: Int, interrupt: Bool = false) throws {
    guard entries.indices.contains(sequence) else { throw Fault.sequence }
    let entry = entries[sequence]
    guard entry.gap == nil else { throw Fault.gap }
    let destination = sink.appendingPathComponent(entry.identifier)
    if !entry.confirmed {
      let bytes = try checked(entry, at: local)
      let fs = FileManager.default
      // The synthetic sink publishes a completed file atomically. Linking cannot
      // replace a previous object. Compare an existing object below before ACK.
      let incoming = sink.appendingPathComponent("." + entry.identifier + ".incoming")
      if !fs.fileExists(atPath: destination.path) {
        try bytes.write(to: incoming, options: .atomic)
        #if SPOOL_CRASH_TESTS
          try spoolBoundary("staged", sequence)
        #endif
        do { try fs.linkItem(at: incoming, to: destination) } catch {
          if !fs.fileExists(atPath: destination.path) { throw error }
        }
      }
      if fs.fileExists(atPath: incoming.path) { try fs.removeItem(at: incoming) }
    }
    _ = try checked(entry, at: sink)
    #if SPOOL_CRASH_TESTS
      try spoolBoundary("published", sequence)
    #endif
    if interrupt { throw Cut.beforeAck }
    if !entry.confirmed {
      var next = entries
      next[sequence].confirmed = true
      try commit(next)
      #if SPOOL_CRASH_TESTS
        try spoolBoundary("confirmed", sequence)
      #endif
    }
    let source = local.appendingPathComponent(entry.identifier)
    if FileManager.default.fileExists(atPath: source.path) {
      _ = try checked(entry, at: local)
      try FileManager.default.removeItem(at: source)
    }
  }

  private mutating func remember(_ archive: FinalArchive) throws {
    if !FileManager.default.fileExists(atPath: closed.path) {
      let data = try Data(contentsOf: final)
      guard checksum(data) == archive.digest else { throw Fault.checksum }
      try data.write(to: closed, options: .atomic)
    }
    guard try checksum(Data(contentsOf: closed)) == archive.digest else { throw Fault.checksum }
    finalDigest = archive.digest
  }

  mutating func finish(expectedFrames: Int) throws -> FinalArchive {
    // A segment may already have reached disk while its index commit failed.
    // Reopen and reconcile that interruption before closing the recording.
    let remaining = try FileManager.default.contentsOfDirectory(atPath: local.path)
    guard !remaining.contains(where: { $0.hasPrefix(gig + "-stereo-") }) else { throw Fault.gap }
    if finalDigest != nil || FileManager.default.fileExists(atPath: closed.path) {
      guard FileManager.default.fileExists(atPath: final.path) else { throw Fault.manifest }
    }
    let archive = try FinalArchive.publish(
      entries, folder: sink, gig: gig,
      key: key, expectedFrames: expectedFrames)
    #if SPOOL_CRASH_TESTS
      try spoolBoundary("finalized", entries.count - 1)
    #endif
    try remember(archive)
    return archive
  }

  func rebuild(_ consume: (Data) throws -> Void) throws {
    guard entries.allSatisfy({ $0.gap == nil && $0.confirmed }) else { throw Fault.gap }
    for item in entries {
      let pcm = try open(checked(item, at: sink), id: item.identifier)
      guard pcm.count == Self.bytes, checksum(pcm) == item.pcmDigest else { throw Fault.checksum }
      try consume(pcm)
    }
  }
}
