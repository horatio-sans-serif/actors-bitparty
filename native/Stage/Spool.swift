import CryptoKit
import Foundation

// A single recorder owns this index. All file I/O runs away from audio processing.
// The simulated receiver is a second local folder. No keys, URLs or live audio are persisted.
struct Segment: Codable {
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
  let local, sink: URL
  let gig: String
  let key: SymmetricKey
  let limit: Int
  private(set) var entries: [Segment] = []
  var pendingBytes: Int { entries.reduce(0) { $0 + ($1.confirmed ? 0 : $1.bytes) } }
  private var index: URL { local.appendingPathComponent("index.sealed") }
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
    // One writer can leave at most one complete unindexed segment. Authenticate it
    // against this gig and exact sequence before admitting it. Never infer a gap.
    let allowed = Set(entries.map(\.identifier))
    let next = name(entries.count)
    for folder in [local, sink] {
      let files = try fs.contentsOfDirectory(atPath: folder.path)
      for file in files where file.hasPrefix(gig + "-stereo-") && !allowed.contains(file) {
        guard folder == local && file == next else { throw Fault.gap }
      }
    }
    let orphan = local.appendingPathComponent(next)
    if fs.fileExists(atPath: orphan.path) {
      let sealed = try Data(contentsOf: orphan)
      guard sealed.count == Self.bytes + 28 else { throw Fault.checksum }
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
    guard sequence == entries.count, pcm.count == Self.bytes else { throw Fault.sequence }
    let id = name(sequence)
    guard !FileManager.default.fileExists(atPath: local.appendingPathComponent(id).path) else {
      throw Fault.sequence
    }
    let start = sequence * Self.frames
    guard pendingBytes + pcm.count + 28 <= limit else {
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
      try FileManager.default.removeItem(at: source)
    }
  }

  func rebuild(_ consume: (Data) throws -> Void) throws {
    for item in entries {
      guard item.gap == nil, item.confirmed else { throw Fault.gap }
      let pcm = try open(checked(item, at: sink), id: item.identifier)
      guard pcm.count == Self.bytes, checksum(pcm) == item.pcmDigest else { throw Fault.checksum }
      try consume(pcm)
    }
  }
}
