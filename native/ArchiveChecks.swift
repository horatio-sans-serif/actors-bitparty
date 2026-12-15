import CryptoKit
import Foundation

// Bridge only the disposable test output to the separate rig checker. No
// decoded PCM or key goes to Python. Hard links keep the sealed objects intact.
private func exportForAudit(_ archive: FinalArchive, from spool: Spool, label: String) throws {
  guard CommandLine.arguments.count == 3 else { return }
  let dir = URL(fileURLWithPath: CommandLine.arguments[2]).appendingPathComponent(label)
  let fs = FileManager.default
  try fs.createDirectory(
    at: dir, withIntermediateDirectories: false,
    attributes: [.posixPermissions: 0o700])
  var ranges = [[String: Any]]()
  for item in archive.ranges {
    var row: [String: Any] = [
      "sequence": item.sequence, "start_frame": item.startFrame,
      "frames": item.frames,
    ]
    if let reason = item.gap {
      row["gap"] = reason
    } else {
      row["sha256"] = item.cipherDigest
      row["bytes"] = item.bytes
      row["confirmed"] = item.confirmed
      try fs.linkItem(
        at: spool.sink.appendingPathComponent(item.identifier),
        to: dir.appendingPathComponent(String(format: "%08d.sealed", item.sequence)))
    }
    ranges.append(row)
  }
  let report: [String: Any] = [
    "manifest": spool.gig, "expected_frames": archive.frames,
    "segments": ranges,
  ]
  try JSONSerialization.data(withJSONObject: report).write(
    to: dir.appendingPathComponent("index.json"), options: .withoutOverwriting)
}

func checkFinalArchive(
  _ spool: inout Spool, limited: inout Spool, originalDigest: String,
  later: Data
) throws {
  let fs = FileManager.default
  let expected = 1200 * 48_000
  let archive = try spool.finish(expectedFrames: expected)
  try check(archive.complete && spool.finalDigest == archive.digest)
  let receipt = archive.digest
  let off = spool.local.deletingLastPathComponent().appendingPathComponent("unavailable")
  try fs.moveItem(at: spool.local, to: off)
  let independent = try FinalArchive(
    folder: spool.sink, gig: spool.gig, key: spool.key,
    expectedFrames: expected, expectedDigest: receipt)
  var digest = SHA256()
  var count = 0
  try independent.rebuild { bytes in
    digest.update(data: bytes)
    count += 1
  }
  let actual = digest.finalize().map { String(format: "%02x", $0) }.joined()
  try check(count == 240 && actual == originalDigest && !fs.fileExists(atPath: spool.local.path))
  try exportForAudit(independent, from: spool, label: "complete")
  try fs.moveItem(at: off, to: spool.local)
  try result(
    "finalRead",
    [
      "frames": independent.frames, "segments": count,
      "sha256": actual, "workingDirectoryAbsent": true,
    ])

  let frames = 3 * Spool.frames
  let partial = try limited.finish(expectedFrames: frames)
  try check(!partial.complete)
  var emitted = 0
  try reject { try partial.rebuild { _ in emitted += 1 } }
  try check(emitted == 0)
  var gaps = [[Int]]()
  var delivered = [Int]()
  try partial.visit { segment, audio in
    if let audio {
      if segment.sequence == 2 { try check(audio == later) }
      delivered.append(segment.startFrame)
    } else {
      try check(segment.gap == "spool capacity")
      gaps.append([segment.startFrame, segment.startFrame + segment.frames])
    }
  }
  try check(gaps == [[240_000, 480_000]] && delivered == [0, 480_000])
  try exportForAudit(partial, from: limited, label: "gap")
  try result("finalGap", ["gaps": gaps, "starts": delivered, "strictOutput": emitted])

  let folder = limited.sink
  let gig = limited.gig
  let key = limited.key
  let final = FinalArchive.path(folder, gig)
  let sealed = try Data(contentsOf: final)
  var competing = limited.entries
  competing[1].gap = "different interval reason"
  try reject {
    try FinalArchive.publish(competing, folder: folder, gig: gig, key: key, expectedFrames: frames)
  }
  try check(try Data(contentsOf: final) == sealed)
  try check(!sealed.contains(Data("spool capacity".utf8)))
  func read() throws -> FinalArchive {
    try FinalArchive(folder: folder, gig: gig, key: key, expectedFrames: frames)
  }
  try reject { try limited.append(later, sequence: 3) }
  try reject { try limited.finish(expectedFrames: frames - Spool.frames) }
  try reject { try FinalArchive(folder: folder, gig: gig, key: key, expectedFrames: frames + 1) }
  try reject {
    try FinalArchive(
      folder: folder, gig: gig, key: key, expectedFrames: frames, expectedDigest: receipt)
  }
  try reject {
    try FinalArchive(
      folder: folder, gig: gig, key: SymmetricKey(size: .bits256), expectedFrames: frames)
  }
  var altered = sealed
  altered[13] ^= 1
  try altered.write(to: final, options: .atomic)
  try reject { try read() }
  try reject { try limited.finish(expectedFrames: frames) }
  try check(try Data(contentsOf: final) == altered)
  try sealed.write(to: final, options: .atomic)
  let tail = folder.appendingPathComponent(limited.entries[2].identifier)
  let good = try Data(contentsOf: tail)
  try fs.moveItem(at: tail, to: off)
  try reject { try read() }
  try Data(good.dropLast()).write(to: tail)
  try reject { try read() }
  var wrong = good
  wrong[42] ^= 1
  try wrong.write(to: tail, options: .atomic)
  try reject { try read() }
  try reject { try partial.visit { _, _ in } }
  try fs.removeItem(at: tail)
  try fs.moveItem(at: off, to: tail)
  try check(try read().digest == partial.digest)
  let root = folder.deletingLastPathComponent().appendingPathComponent("pending")
  var unfinished = try Spool(root: root, gig: gig, key: key, limit: 3 * Spool.bytes)
  try unfinished.append(later, sequence: 0)
  try reject { try unfinished.finish(expectedFrames: Spool.frames) }
  try unfinished.upload(0)
  try reject { try unfinished.finish(expectedFrames: Spool.frames * 2) }
  try reject { try unfinished.append(later, sequence: 1, interrupt: true) }
  try reject { try unfinished.finish(expectedFrames: Spool.frames) }
  try check(!fs.fileExists(atPath: FinalArchive.path(unfinished.sink, gig).path))
  try result(
    "finalGuard",
    [
      "badIndexPreserved": true, "truncationRejected": true,
      "orphanBlocked": true, "postCloseAppendRejected": true, "wrongKeyDenied": true,
    ])
}
