import CryptoKit
import Foundation
import Security

// Only a verified set supplies routing. The view picker never grants access.
struct NoteAddress: Hashable, Identifiable {
  let publisher: Data
  let manifest, role, slot, title: String
  let occurrence: Int
  var id: Self { self }

  init?(_ player: Player, role: String) {
    guard ["Guitar", "Vocal"].contains(role), [.practice, .studio].contains(player.mode),
      let row = player.active, let i = player.show.rows.firstIndex(where: { $0.id == row.id })
    else { return nil }
    publisher = player.owner
    manifest = player.manifest
    self.role = role
    slot = row.id
    title = row.chart.title
    occurrence = i + 1
  }
}

private func hexNote(_ data: Data) -> String {
  data.map { String(format: "%02x", $0) }.joined()
}
private func noteBytes(_ value: String, _ n: Int) throws -> Data {
  guard value.utf8.count == 2 * n,
    value.utf8.allSatisfy({ (48...57).contains($0) || (97...102).contains($0) })
  else { throw Fault.payload }
  var bytes = Data()
  var i = value.startIndex
  while i < value.endIndex {
    let next = value.index(i, offsetBy: 2)
    guard let byte = UInt8(value[i..<next], radix: 16) else { throw Fault.payload }
    bytes.append(byte)
    i = next
  }
  return bytes
}
private func noteJSON(_ fields: [Any]) throws -> Data {
  try JSONSerialization.data(withJSONObject: fields, options: [.withoutEscapingSlashes])
}
private let nativeFormat = "brunch.sealed/2"
private struct Credentials: Codable {
  let signer, decryption: Data
  static func create() throws -> Self {
    let attrs =
      [
        kSecAttrKeyType: kSecAttrKeyTypeRSA, kSecAttrKeySizeInBits: 3072,
        kSecAttrIsPermanent: false,
      ] as CFDictionary
    guard let privateKey = SecKeyCreateRandomKey(attrs, nil),
      let raw = SecKeyCopyExternalRepresentation(privateKey, nil) as Data?
    else { throw Fault.identity }
    return Self(signer: Curve25519.Signing.PrivateKey().rawRepresentation, decryption: raw)
  }
}
private struct Reader {
  let signer: Curve25519.Signing.PrivateKey
  let opener: SecKey
  let profile: [String]
  init(_ material: Credentials, role: String) throws {
    signer = try Curve25519.Signing.PrivateKey(rawRepresentation: material.signer)
    let attrs =
      [
        kSecAttrKeyType: kSecAttrKeyTypeRSA, kSecAttrKeyClass: kSecAttrKeyClassPrivate,
        kSecAttrIsPermanent: false,
      ] as CFDictionary
    guard let key = SecKeyCreateWithData(material.decryption as CFData, attrs, nil),
      SecKeyGetBlockSize(key) == 384,
      let publicKey = SecKeyCopyPublicKey(key),
      let der = SecKeyCopyExternalRepresentation(publicKey, nil) as Data?, der.count == 398
    else { throw Fault.identity }
    opener = key
    // SubjectPublicKeyInfo wrapper for this exact 398-byte RSA public key.
    let spki = "308201a2300d06092a864886f70d01010105000382018f00" + hexNote(der)
    profile = [role, hexNote(signer.publicKey.rawRepresentation), spki, nativeFormat]
  }
}

struct PairingCode {
  let code, fingerprint: String
  fileprivate init(_ reader: Reader) throws {
    let data = try noteJSON(reader.profile)
    code = String(decoding: data, as: UTF8.self)
    let digest = checksum(data)
    fingerprint = stride(from: 0, to: 24, by: 4).map { String(digest.dropFirst($0).prefix(4)) }
      .joined(separator: " ")
  }
}

struct PlayerLetter {
  let address: NoteAddress
  let line: String?
  let expiry: Date
  let offline: Bool
}

private struct Approval: Decodable {
  struct Grant: Decodable {
    let schema, publisher, manifest, owner: String
    let players: [[String]]
    let issued: Int64
  }
  let schema, pin: String
  let revision: Int
  let grant: Grant
  var expiry: Date { Date(timeIntervalSince1970: Double(grant.issued) / 1000 + 14400) }

  static func verify(_ doc: SignedDocument, _ target: NoteAddress, _ reader: Reader, at now: Date)
    throws -> Self
  {
    let data = try doc.authenticate(trust: target.publisher)
    let info = try JSONDecoder().decode(Self.self, from: data)
    let g = info.grant
    guard let fields = try JSONSerialization.jsonObject(with: data) as? [String: Any],
      let raw = fields["grant"], try chartDigest(raw) == info.pin,
      info.schema == "brunch.catalog/1", g.schema == "brunch.grants/2", info.revision >= 0,
      g.publisher == hexNote(target.publisher), g.manifest == target.manifest,
      (1...2).contains(g.players.count),
      g.players.allSatisfy({
        ($0.count == 3 || ($0.count == 4 && $0[3] == nativeFormat))
          && ["Vocal", "Guitar"].contains($0[0])
      }),
      Set(g.players.map { $0[0] }).count == g.players.count,
      Set(g.players.map { $0[1] } + [g.owner, g.publisher]).count == g.players.count + 2,
      Set(g.players.map { $0[2] }).count == g.players.count,
      g.players.contains(reader.profile), g.issued > 0,
      Double(g.issued) <= now.timeIntervalSince1970 * 1000, now < info.expiry
    else { throw Fault.identity }
    return info
  }
  func challenge(_ a: NoteAddress, nonce: String) -> [Any] {
    ["brunch.read/1", pin, a.role, a.slot, nonce, revision]
  }
}

private struct CopyOfNote: Codable {
  let approval, reply: SignedDocument
  let nonce: String
  private struct Inbox: Decodable {
    struct Letter: Decodable {
      struct Packet: Decodable {
        let format, grant, role, slot, cipher, signature: String
      }
      let packet: Packet
      let id: String
      let expected: Int
    }
    let schema: String
    let revision: Int
    let letter: Letter?
  }
  func read(_ address: NoteAddress, reader: Reader, at now: Date, offline: Bool) throws
    -> PlayerLetter
  {
    let auth = try Approval.verify(approval, address, reader, at: now)
    let data = try reply.authenticate(trust: address.publisher)
    let body = try JSONDecoder().decode(Inbox.self, from: data)
    guard let object = try JSONSerialization.jsonObject(with: data) as? [String: Any],
      let message = object["message"] as? [Any],
      try noteJSON(message) == noteJSON(auth.challenge(address, nonce: nonce)),
      body.schema == "brunch.inbox/1", body.revision == auth.revision, object["letter"] != nil
    else { throw Fault.stale }
    var line: String?
    if let item = body.letter {
      let p = item.packet
      guard p.format == nativeFormat, p.grant == auth.pin, p.role == address.role,
        p.slot == address.slot,
        UUID(uuidString: item.id)?.uuidString.lowercased() == item.id, item.expected >= 0,
        item.expected < auth.revision
      else { throw Fault.slot }
      let header: [Any] = [
        nativeFormat, auth.pin, address.role, address.slot, item.id, item.expected,
      ]
      let owner = try Curve25519.Signing.PublicKey(
        rawRepresentation: noteBytes(auth.grant.owner, 32))
      guard
        owner.isValidSignature(
          try noteBytes(p.signature, 64), for: try noteJSON(header + [p.cipher])),
        var raw = SecKeyCreateDecryptedData(
          reader.opener, .rsaEncryptionOAEPSHA256, try noteBytes(p.cipher, 384) as CFData, nil)
          as Data?
      else { throw Fault.signature }
      defer { raw.resetBytes(in: 0..<raw.count) }
      guard raw.count == 288, raw.prefix(32) == Data(SHA256.hash(data: try noteJSON(header))) else {
        throw Fault.identity
      }
      let bytes = raw.dropFirst(32)
      let text = bytes.prefix(while: { $0 != 0 })
      guard !text.isEmpty, bytes.dropFirst(text.count).allSatisfy({ $0 == 0 }),
        let value = String(data: text, encoding: .utf8),
        value == value.trimmingCharacters(in: .whitespacesAndNewlines),
        !value.unicodeScalars.contains(where: { scalar in
          switch scalar.value {
          case 0...31, 127...159, 0x200b...0x200f, 0x2028...0x202e, 0x2060...0x2069, 0xfeff:
            return true
          default: return false
          }
        })
      else { throw Fault.payload }
      line = value
    }
    return PlayerLetter(address: address, line: line, expiry: auth.expiry, offline: offline)
  }
}

// The generated unlock code is kept separately by the player. No private key
// is stored in the clear, in the show, or in the enrollment file.
actor PrivateNotes {
  static let shared = PrivateNotes()
  private let root: URL?
  private var busy = Set<URL>()
  init(root: URL? = nil) {
    self.root =
      root
      ?? FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first?
      .appendingPathComponent("local.goatwand.brunch/Players", isDirectory: true)
  }

  private struct Saved: Codable {
    let credentials: Credentials
    var pin: String?
    var revision: Int = -1
    var copies: [String: CopyOfNote] = [:]
  }
  private struct File {
    let url: URL, key: SymmetricKey, context: Data
    init(root: URL?, address: NoteAddress, code: String) throws {
      guard let root, let raw = Data(base64Encoded: code), raw.count == 32,
        raw.base64EncodedString() == code
      else { throw Fault.identity }
      key = SymmetricKey(data: raw)
      context = try noteJSON(["brunch.player/1", hexNote(address.publisher), address.role])
      url = root.appendingPathComponent(checksum(context) + ".sealed")
    }
    func load() throws -> Saved {
      let info = try url.resourceValues(forKeys: [
        .isRegularFileKey, .fileSizeKey, .isSymbolicLinkKey,
      ])
      guard info.isRegularFile == true, info.isSymbolicLink != true, let length = info.fileSize,
        length < 4 * 1024 * 1024
      else { throw Fault.budget }
      let box = try AES.GCM.SealedBox(combined: Data(contentsOf: url))
      var clear = try AES.GCM.open(box, using: key, authenticating: context)
      defer { clear.resetBytes(in: 0..<clear.count) }
      return try JSONDecoder().decode(Saved.self, from: clear)
    }
    func save(_ state: Saved, create: Bool = false) throws {
      var clear = try JSONEncoder().encode(state)
      defer { clear.resetBytes(in: 0..<clear.count) }
      guard let sealed = try AES.GCM.seal(clear, using: key, authenticating: context).combined,
        sealed.count < 4 * 1024 * 1024
      else { throw Fault.budget }
      if create {
        var folder = url.deletingLastPathComponent()
        try FileManager.default.createDirectory(
          at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try folder.setResourceValues(values)
      }
      try sealed.write(to: url, options: create ? .withoutOverwriting : .atomic)
      try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
    }
  }
  static func newCode() -> String {
    SymmetricKey(size: .bits256).withUnsafeBytes { Data($0).base64EncodedString() }
  }
  func exists(_ target: NoteAddress) throws -> Bool {
    let file = try File(root: root, address: target, code: Self.newCode())
    return FileManager.default.fileExists(atPath: file.url.path)
  }
  func pair(_ target: NoteAddress, code: String, create: Bool) throws -> PairingCode {
    let file = try File(root: root, address: target, code: code)
    let saved = try create ? Saved(credentials: Credentials.create()) : file.load()
    let profile = try PairingCode(Reader(saved.credentials, role: target.role))
    try Task.checkCancellation()
    if create { try file.save(saved, create: true) }
    return profile
  }
  func offline(_ target: NoteAddress, code: String, now: Date = Date()) throws -> PlayerLetter {
    let file = try File(root: root, address: target, code: code)
    guard !busy.contains(file.url) else { throw Fault.stale }
    let saved = try file.load()
    let reader = try Reader(saved.credentials, role: target.role)
    guard let copy = saved.copies[target.slot] else { throw Fault.slot }
    let grant = try Approval.verify(copy.approval, target, reader, at: now)
    guard grant.pin == saved.pin, grant.revision <= saved.revision else { throw Fault.stale }
    return try copy.read(target, reader: reader, at: now, offline: true)
  }
  func fetch(_ target: NoteAddress, code: String, link: StudioLink) async throws -> PlayerLetter {
    let file = try File(root: root, address: target, code: code)
    guard target.publisher == link.publisher, busy.insert(file.url).inserted else {
      throw Fault.identity
    }
    defer { busy.remove(file.url) }
    var saved = try file.load()
    let reader = try Reader(saved.credentials, role: target.role)
    do {
      let doc = try await link.noteGrant()
      let auth = try Approval.verify(doc, target, reader, at: Date())
      guard auth.revision >= saved.revision else { throw Fault.stale }
      let nonce = UUID().uuidString.lowercased()
      let challenge = auth.challenge(target, nonce: nonce)
      let signed = hexNote(try reader.signer.signature(for: noteJSON(challenge)))
      let reply = try await link.inbox(message: challenge, signature: signed)
      let copy = CopyOfNote(approval: doc, reply: reply, nonce: nonce)
      let result = try copy.read(target, reader: reader, at: Date(), offline: false)
      try Task.checkCancellation()
      if saved.pin != auth.pin { saved.copies.removeAll() }
      saved.pin = auth.pin
      saved.revision = auth.revision
      saved.copies[target.slot] = copy
      try file.save(saved)
      return result
    } catch Fault.identity {
      // A denied identity must not continue to offer a previous offline copy.
      saved.copies.removeAll()
      saved.pin = nil
      try file.save(saved)
      throw Fault.identity
    }
  }
}
