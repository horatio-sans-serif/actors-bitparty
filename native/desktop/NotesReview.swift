import CryptoKit
import Foundation

// Test the same verified decoder as a Studio import. Sign each mutation afresh
// so rejection cannot be explained by damaged bytes or an untrusted publisher.
func checkNoteImports(_ file: URL) throws -> [String] {
  let original = try JSONDecoder().decode(SignedDocument.self, from: Data(contentsOf: file))
  typealias Object = [String: Any]
  guard let source = try JSONSerialization.jsonObject(with: Data(original.body.utf8)) as? Object,
    let rows = source["rows"] as? [Object], rows.count == 3
  else { throw Fault.payload }
  let key = Curve25519.Signing.PrivateKey()
  let trust = key.publicKey.rawRepresentation
  func checked(_ candidate: Object) throws -> Show {
    let bytes = try JSONSerialization.data(withJSONObject: candidate, options: [.sortedKeys])
    let signed = SignedDocument(
      body: String(decoding: bytes, as: UTF8.self), manifest: checksum(bytes),
      signature: Array(try key.signature(for: bytes)), publicKey: Array(trust))
    return try signed.verified(trust: trust)
  }
  let scene: Object = ["defaults": ["brunch.guitar": ["mute": true]], "slots": Object()]
  var mixed = source
  mixed["mix"] = scene
  guard try checked(mixed).mix?.defaults["brunch.guitar"]?.mute == true else {
    throw Fault.manifest
  }
  var refused = [String]()
  func reject(_ name: String, _ candidate: Object) throws {
    do {
      _ = try checked(candidate)
    } catch Fault.manifest {
      refused.append(name)
      return
    } catch is DecodingError {
      refused.append(name)
      return
    }
    throw Fault.identity
  }
  for (name, patch) in [
    ("downgrade", ["schema": "bandplan.show/1"] as Object),
    ("legacyScene", ["schema": "bandplan.show/2", "mix": scene]),
    ("emptyShow", ["rows": rows.map { $0.filter { $0.key != "notes" } }]),
    ("noProfile", ["inputs": NSNull()]), ("nullScene", ["mix": NSNull()]),
  ] {
    try reject(name, source.merging(patch) { _, new in new })
  }
  let invalid: [(String, Any)] = [
    ("emptyRecord", Object()), ("nullRecord", NSNull()),
    ("emptyRole", ["guitar": Object()]),
    ("unknownRole", ["mixer": ["capo": 1]]),
    ("nullField", ["guitar": ["capo": NSNull(), "tuning": "Standard"]]),
    ("capo", ["guitar": ["capo": 25]]),
    ("capoType", ["guitar": ["capo": false]]),
    ("tuning", ["guitar": ["tuning": "A\nB"]]),
    ("instrument", ["guitar": ["instrument": ["id": "unknown"]]]),
    ("ambiguous", ["guitar": ["instrument": ["id": "brunch.steel", "category": "Guitar"]]]),
    ("length", ["singer": ["entrance": String(repeating: "é", count: 49)]]),
    ("control", ["singer": ["phrasing": "Hold \u{202e}here"]]),
    ("extra", ["singer": ["entrance": "After two bars", "email": "absent"]]),
  ]
  for (name, notes) in invalid {
    var changed = rows
    changed[1]["notes"] = notes
    var candidate = source
    candidate["rows"] = changed
    try reject(name, candidate)
  }
  return refused
}
