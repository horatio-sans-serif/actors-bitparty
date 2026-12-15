import Foundation

// Local Studio transport. The only POST is a signed read of a private inbox.
private final class NoRedirect: NSObject, URLSessionTaskDelegate {
  func urlSession(
    _ session: URLSession, task: URLSessionTask,
    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
    completionHandler: @escaping @Sendable (URLRequest?) -> Void
  ) {
    completionHandler(nil)
  }
}

struct StageFrame: Equatable {
  private struct Wire: Decodable {
    let schema, challenge, manifest: String
    let revision, epoch, sequence: Int
    let slot: String?
  }
  let signer: Data
  let manifest: String
  let revision, epoch, sequence: Int
  let slot: String?

  init(document: SignedDocument, key: Data, challenge: String) throws {
    let bytes = try document.authenticate(trust: key)
    let wire = try JSONDecoder().decode(Wire.self, from: bytes)
    guard wire.challenge == challenge, wire.schema == "bandplan.stage/1",
      wire.sequence >= 0, wire.sequence < Int.max - 1, wire.slot == nil || wire.sequence > 0,
      wire.revision > 0, wire.epoch > 0
    else { throw Fault.identity }
    signer = key
    manifest = wire.manifest
    revision = wire.revision
    epoch = wire.epoch
    sequence = wire.sequence
    slot = wire.slot
  }
}
struct StageReply {
  let frame: StageFrame
  let ticket: String
}
struct StudioLink: Sendable {
  private struct Response: Decodable {
    let ticket: String
    let snapshot: SignedDocument
  }
  private let port: UInt16
  let publisher: Data
  private let session: URLSession
  init(port: UInt16, publisher: Data) throws {
    guard port > 0, publisher.count == 32 else { throw Fault.identity }
    self.port = port
    self.publisher = publisher
    let config = URLSessionConfiguration.ephemeral
    config.httpShouldSetCookies = false
    config.httpCookieStorage = nil
    config.urlCredentialStorage = nil
    config.urlCache = nil
    config.connectionProxyDictionary = [:]
    config.timeoutIntervalForRequest = 2
    config.timeoutIntervalForResource = 3
    session = URLSession(configuration: config)
  }
  static func paired() throws -> Self {
    guard let file = Bundle.main.url(forResource: "publisher", withExtension: "json"),
      let port = Bundle.main.object(forInfoDictionaryKey: "StudioPort") as? NSNumber,
      let number = UInt16(exactly: port.intValue)
    else { throw Fault.identity }
    let bytes = try JSONDecoder().decode([UInt8].self, from: Data(contentsOf: file))
    return try Self(port: number, publisher: Data(bytes))
  }
  private func fetch(_ resource: String, limit: Int, inbox: Data? = nil) async throws -> Data {
    let origin = "http://127.0.0.1:\(port)"
    let path = inbox == nil ? "/v1/gigs/brunch/" + resource : "/v1/workspaces/brunch/commands"
    guard let url = URL(string: origin + path) else {
      throw Fault.identity
    }
    var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData)
    request.setValue("1", forHTTPHeaderField: "X-Studio")
    if let inbox {
      request.httpMethod = "POST"
      request.httpBody = inbox
      request.setValue(origin, forHTTPHeaderField: "Origin")
      request.setValue("application/json", forHTTPHeaderField: "Content-Type")
    }
    let (bytes, response) = try await session.bytes(for: request, delegate: NoRedirect())
    guard let http = response as? HTTPURLResponse, http.url == url else { throw Fault.identity }
    if http.statusCode == 403 { throw Fault.identity }
    guard http.statusCode != 404 else { throw Fault.manifest }
    guard http.statusCode == 200, http.mimeType == "application/json",
      http.expectedContentLength > 0, http.expectedContentLength <= limit
    else { throw Fault.payload }
    var result = Data(capacity: Int(http.expectedContentLength))
    for try await byte in bytes {
      guard result.count < limit else { throw Fault.budget }
      result.append(byte)
    }
    try Task.checkCancellation()
    guard result.count == http.expectedContentLength else { throw Fault.payload }
    return result
  }
  func noteGrant() async throws -> SignedDocument {
    try JSONDecoder().decode(SignedDocument.self, from: await fetch("note-grant", limit: 16384))
  }
  func inbox(message: [Any], signature: String) async throws -> SignedDocument {
    let command: [String:Any] = ["message":message, "signature":signature]
    let payload = try JSONSerialization.data(withJSONObject: ["op":"inbox","target":"mail","command":command] as [String:Any])
    return try JSONDecoder().decode(SignedDocument.self, from: await fetch("", limit: 16384, inbox:payload))
  }
  func current(after ticket: String? = nil) async throws -> StageReply {
    let challenge = UUID().uuidString.lowercased()
    let tail = ticket.map { "&after=" + $0 } ?? ""
    let data = try await fetch("stage?challenge=" + challenge + tail, limit: 4096)
    let response = try JSONDecoder().decode(Response.self, from: data)
    guard response.ticket.count == 32,
      response.ticket.utf8.allSatisfy({
        (48...57).contains($0) || (97...102).contains($0)
      })
    else { throw Fault.payload }
    let frame = try StageFrame(document: response.snapshot, key: publisher, challenge: challenge)
    return StageReply(frame: frame, ticket: response.ticket)
  }
  func preview(from base: Player) async throws -> StudioJoin {
    let data = try await fetch("bundle", limit: StudioReview.limit)
    let review = try StudioReview(data, publisher: publisher, current: base)
    let reply = try await current()
    return try StudioJoin(review: review, frame: reply.frame)
  }
}

struct StudioJoin {
  let review: StudioReview
  let frame: StageFrame
  init(review: StudioReview, frame: StageFrame) throws {
    guard review.source.recognizes(frame) else { throw Fault.manifest }
    self.review = review
    self.frame = frame
  }
}

enum LinkState: String {
  case following = "Following Studio"
  case manual = "Local only"
  case offline = "Studio offline"
  case review = "Review to rejoin"
  case changed = "New show available"
  case invalid = "Unverified response"
}

struct StudioSession {
  let id = UUID()
  let effects: StudioEffects
  var signal: PresetSignal?
  var state: LinkState = .following
  var latest: StageFrame
  var applied: StageFrame
}
