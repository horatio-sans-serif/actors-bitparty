// Disposable native client. Reads test inputs on stdin and returns only public
// pairing data, signed encrypted receipts, synthetic hashes and verdicts.
import AppKit
import CryptoKit
import SwiftUI
import Vision

@main enum PrivateProbe {
  struct Request: Decodable {
    let bundle: SignedDocument
    let trust: [UInt8]
    let slot, role, action, unlock: String
    let port: UInt16
    let screen: String?
  }
  @MainActor static func capture<V: View>(_ view: V, _ path: String) async throws -> [String] {
    let app = NSApplication.shared
    app.setActivationPolicy(.prohibited)
    app.finishLaunching()
    let root = view.font(.system(size: 16)).padding(28)
      .frame(width: 560, height: 444, alignment: .topLeading)
      .background(Color(red: 0.045, green: 0.115, blue: 0.095))
      .tint(.mint).environment(\.colorScheme, .dark)
    let frame = NSRect(x: 0, y: 0, width: 560, height: 444)
    let window = NSWindow(
      contentRect: frame, styleMask: [.borderless], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    defer { window.close() }
    let host = NSHostingView(rootView: root)
    host.frame = frame
    window.contentView = host
    host.layoutSubtreeIfNeeded()
    window.displayIfNeeded()
    guard let rep = host.bitmapImageRepForCachingDisplay(in: host.bounds) else {
      throw Fault.payload
    }
    host.cacheDisplay(in: host.bounds, to: rep)
    guard let data = rep.representation(using: .png, properties: [:]), let image = rep.cgImage
    else { throw Fault.payload }
    try data.write(to: URL(fileURLWithPath: path))
    return try await Task.detached {
      try reviewText(image)
    }.value
  }

  // Inspect our throwaway test archive independently of the app's file reader.
  // Only signed public data may cross this pipe. Never return a credential.
  static func inspect(_ root: URL, _ input: Request) throws -> [String: Any] {
    let names = try FileManager.default.contentsOfDirectory(
      at: root, includingPropertiesForKeys: nil)
    guard names.count == 1, let path = names.first,
      let raw = Data(base64Encoded: input.unlock)
    else { throw Fault.payload }
    let box = try Data(contentsOf: path)
    let owner = input.trust.map { String(format: "%02x", $0) }.joined()
    let context = try JSONSerialization.data(
      withJSONObject: ["brunch.player/1", owner, input.role], options: [.withoutEscapingSlashes])
    let plain = try AES.GCM.open(
      AES.GCM.SealedBox(combined: box), using: SymmetricKey(data: raw), authenticating: context)
    guard let archive = try JSONSerialization.jsonObject(with: plain) as? [String: Any],
      let credentials = archive["credentials"] as? [String: String],
      Set(credentials.keys) == ["signer", "decryption"],
      let copies = archive["copies"] as? [String: [String: Any]],
      let record = copies[input.slot], Set(record.keys) == ["reply", "approval", "nonce"],
      !plain.contains(Data("Sunlit harbor".utf8)),
      !box.contains(raw), !box.contains(Data(input.unlock.utf8))
    else { throw Fault.payload }
    for encoded in credentials.values {
      guard let bytes = Data(base64Encoded: encoded), bytes.count >= 32, !box.contains(bytes),
        !box.contains(Data(encoded.utf8))
      else { throw Fault.payload }
    }
    return record
  }

  @MainActor static func run(_ input: Request) async throws -> [String: Any] {
    let root = URL(fileURLWithPath: FileManager.default.currentDirectoryPath, isDirectory: true)
      .appendingPathComponent("profile")
    let trust = Data(input.trust)
    var p = try Player(bundle: input.bundle, trust: trust)
    try p.loadPractice(
      StudioReview(JSONEncoder().encode(input.bundle), publisher: trust, current: p))
    try p.choose(slot: input.slot, inManifest: p.manifest)
    guard let target = NoteAddress(p, role: input.role) else { throw Fault.identity }
    let store = PrivateNotes(root: root)
    var result: [String: Any] = ["pid": ProcessInfo.processInfo.processIdentifier]
    if input.action == "enroll" || input.action == "pair" {
      let pairing = try await store.pair(
        target, code: input.unlock, create: input.action == "enroll")
      result["code"] = pairing.code
      result["fingerprint"] = pairing.fingerprint
      if let path = input.screen {
        result["visible"] = try await capture(
          PublicCodeView(pairing: pairing, role: target.role), path)
      }
    } else {
      let note: PlayerLetter
      switch input.action {
      case "live":
        note = try await store.fetch(
          target, code: input.unlock, link: StudioLink(port: input.port, publisher: trust))
      case "offline", "expired":
        let now = input.action == "expired" ? Date().addingTimeInterval(14401) : Date()
        note = try await store.offline(target, code: input.unlock, now: now)
      default: throw Fault.payload
      }
      result["digest"] = note.line.map { checksum(Data($0.utf8)) } ?? "empty"
      result["copy"] = try inspect(root, input)
      result["offline"] = note.offline
      if let path = input.screen {
        result["visible"] = try await capture(PlayerNoteView(letter: note), path)
      }
    }
    return result
  }
  @MainActor static func main() async {
    let result: [String: Any]
    do {
      let input = try JSONDecoder().decode(
        Request.self, from: FileHandle.standardInput.readDataToEndOfFile())
      result = try await run(input)
    } catch let error as Fault {
      result = ["denied": String(describing: error)]
    } catch is CryptoKitError { result = ["denied": "encrypted profile"] } catch let error
      as CocoaError
    { result = ["fileError": error.code.rawValue] } catch let error as URLError {
      result = ["networkError": error.code.rawValue]
    } catch { exit(2) }
    guard let data = try? JSONSerialization.data(withJSONObject: result) else { exit(3) }
    FileHandle.standardOutput.write(data)
    exit(0)
  }
}
