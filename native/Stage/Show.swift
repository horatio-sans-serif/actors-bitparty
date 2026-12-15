import CryptoKit
import Foundation

enum Fault: Error {
  case signature, manifest, stale, slot, gap, sequence, identity, payload, budget, checksum
}
struct Word: Codable, Identifiable, Equatable {
  let id: String
  let text: String
}
struct Chart: Codable, Equatable {
  let revision, bpm, year: Int?
  let originalArtist, copyright, provenance: String?
  let title: String
  let key: String
  let words: [Word]
  let arrangement: Arrangement?
  let chords: [String: String]
  struct Anchor: Codable, Equatable {
    let id: String
    let offset: Int
  }
  let chordAnchors: [String: Anchor]?

  func validate(_ raw: Any?) throws {
    func text(_ value: String?, _ limit: Int) -> Bool {
      guard let value else { return true }
      return !value.isEmpty && value.utf8.count <= limit
        && value == value.trimmingCharacters(in: .whitespacesAndNewlines)
        && !value.unicodeScalars.contains { scalar in
          switch scalar.value {
          case 0...31, 127...159, 0x200b...0x200f, 0x2028...0x202e, 0x2060...0x2069, 0xfeff: return true
          default: return false
          }
        }
    }
    guard let fields = raw as? [String: Any],
      Set(fields.keys).isSubset(of: [
        "title", "bpm", "key", "revision", "words", "chords", "originalArtist", "year",
        "copyright", "provenance", "arrangement", "chordAnchors",
      ]), !fields.values.contains(where: { $0 is NSNull }),
      text(title, 120), text(originalArtist, 120), text(copyright, 240), text(provenance, 240),
      text(key, 16), key.range(of: #"^[A-G][#b♯♭]?(m| major| minor)?$"#, options: .regularExpression) != nil,
      year.map({ (1000...9999).contains($0) }) ?? true,
      bpm.map({ (20...400).contains($0) }) ?? true,
      revision.map({ $0 > 0 }) ?? true
    else { throw Fault.manifest }
    try arrangement?.validate(self,raw:fields["arrangement"])
    if let chordAnchors {
      guard (1...256).contains(chordAnchors.count), words.count <= 256,
        let raw = fields["chordAnchors"] as? [String: [String: Any]],
        raw.count == chordAnchors.count, Set(words.map(\.id)).count == words.count,
        words.allSatisfy({ text($0.id,96) && text($0.text,80) }),
        chords.values.allSatisfy({ text($0,16) })
      else { throw Fault.manifest }
      let lyrics = Dictionary(uniqueKeysWithValues: words.map { ($0.id,$0.text) })
      var ids = Set(lyrics.keys)
      guard Set(chords.keys).isSubset(of:ids) else { throw Fault.manifest }
      for (word, anchor) in chordAnchors {
        guard let object = raw[word], Set(object.keys) == ["id","offset"],
          chords[word] != nil, let token = lyrics[word], (0..<token.count).contains(anchor.offset),
          text(anchor.id,96), anchor.id.range(of: #"^[a-zA-Z0-9.-]+$"#,options:.regularExpression) != nil,
          ids.insert(anchor.id).inserted
        else { throw Fault.manifest }
      }
    }
  }
}
struct PerformerNotes: Codable {
  struct Instrument: Codable, Equatable {
    let category, id: String?
    var label: String? {
      switch (category, id) {
      case (let name?, nil) where ["Guitar", "Bass", "Drums", "Keys"].contains(name): return name
      case (nil, "brunch.steel"): return "Steel-string acoustic"
      case (nil, "brunch.nylon"): return "Nylon-string acoustic"
      case (nil, "brunch.electric"): return "Electric guitar"
      default: return nil
      }
    }
  }
  struct Guitar: Codable, Equatable {
    let capo: Int?
    let tuning: String?
    let instrument: Instrument?

    var display: String {
      [
        capo.map { $0 == 0 ? "No capo" : "Capo \($0)" },
        tuning.map { "Tuning · " + $0 },
        instrument?.label,
      ].compactMap { $0 }.joined(separator: "  /  ")
    }
  }
  struct Singer: Codable, Equatable {
    let entrance, phrasing: String?
    var display: String {
      [entrance.map { "Entrance · " + $0 }, phrasing.map { "Phrasing · " + $0 }]
        .compactMap { $0 }.joined(separator: "  /  ")
    }
  }
  let guitar: Guitar?
  let singer: Singer?

  func validate(raw: Any?) throws {
    func valid(_ text: String?, _ limit: Int) -> Bool {
      guard let text else { return true }
      return !text.isEmpty && text.utf8.count <= limit
        && text == text.trimmingCharacters(in: .whitespacesAndNewlines)
        && !text.unicodeScalars.contains { scalar in
          switch scalar.value {
          case 0...31, 127...159, 0x2028...0x202e, 0x2066...0x2069: return true
          default: return false
          }
        }
    }
    guard let raw, guitar != nil || singer != nil else { throw Fault.manifest }
    if let g = guitar {
      guard !g.display.isEmpty, g.capo.map({ (0...24).contains($0) }) ?? true,
        valid(g.tuning, 40), g.instrument == nil || g.instrument?.label != nil
      else { throw Fault.manifest }
    }
    if let s = singer {
      guard !s.display.isEmpty, valid(s.entrance, 96), valid(s.phrasing, 96) else {
        throw Fault.manifest
      }
    }
    // A valid signature still must not smuggle extra fields or null overrides.
    let encoder = JSONEncoder()
    encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
    let canonical = try JSONSerialization.data(
      withJSONObject: raw, options: [.sortedKeys, .withoutEscapingSlashes])
    guard try encoder.encode(self) == canonical else { throw Fault.manifest }
  }
}
struct Occurrence: Codable, Identifiable {
  let id, song, pin: String
  let chart: Chart
  let bpm, guitar, vocal: Int
  let notes: PerformerNotes?
}
struct MixerScenes: Codable {
  struct Patch: Codable, Equatable {
    let gainTenthsDb: Int?
    let mute: Bool?
  }
  typealias Scene = [String: Patch]
  let defaults: Scene
  let slots: [String: Scene]

  func validate(_ ids: Set<String>, raw: Any?) throws {
    let lines = Set(InputPlan.duo.lines.map(\.id))
    func valid(_ scene: Scene) -> Bool {
      scene.allSatisfy { id, patch in
        lines.contains(id) && (patch.gainTenthsDb != nil || patch.mute != nil)
          && (patch.gainTenthsDb.map { (-600...0).contains($0) && $0 % 5 == 0 } ?? true)
      }
    }
    // Codable ignores unknown keys. Compare only this closed part of the wire format
    // to reject extra controls and nulls, while allowing chart metadata to evolve.
    guard let raw, !defaults.isEmpty || !slots.isEmpty, valid(defaults),
      slots.allSatisfy({ ids.contains($0.key) && !$0.value.isEmpty && valid($0.value) })
    else { throw Fault.manifest }
    let encoder = JSONEncoder()
    encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
    let canonical = try JSONSerialization.data(
      withJSONObject: raw, options: [.sortedKeys, .withoutEscapingSlashes])
    guard try encoder.encode(self) == canonical else { throw Fault.manifest }
  }
}
struct Show: Codable {
  let scope, schema, set: String
  let epoch, revision: Int
  let rows: [Occurrence]
  let inputs: InputPlan?
  let mix: MixerScenes?
}
struct SignedDocument: Codable {
  let body, manifest: String
  let signature, publicKey: [UInt8]

  func authenticate(trust: Data) throws -> Data {
    let key = try Curve25519.Signing.PublicKey(rawRepresentation: trust)
    let bytes = Data(body.utf8)
    guard bytes.count < 1_048_576, Data(publicKey) == trust,
      key.isValidSignature(Data(signature), for: bytes)
    else { throw Fault.signature }
    guard checksum(bytes) == manifest else { throw Fault.manifest }
    return bytes
  }

  func verified(trust: Data) throws -> Show {
    let bytes = try authenticate(trust: trust)
    let show = try JSONDecoder().decode(Show.self, from: bytes)
    guard show.scope == "brunch", show.epoch > 0,
      !show.rows.isEmpty, Set(show.rows.map(\.id)).count == show.rows.count,
      show.rows.allSatisfy({
        (20...400).contains($0.bpm) && (0...100).contains($0.guitar)
          && (0...100).contains($0.vocal) && $0.pin.count == 64
      })
    else { throw Fault.manifest }
    let raw = try JSONSerialization.jsonObject(with: bytes) as? [String: Any]
    guard let rows = raw?["rows"] as? [[String: Any]], rows.count == show.rows.count,
      rows.count <= 128,
      show.rows.contains(where: { $0.chart.chordAnchors != nil }) == (show.schema == "bandplan.show/5"),
      show.schema == "bandplan.show/5" ||
        show.rows.contains(where: { $0.chart.arrangement != nil }) == (show.schema == "bandplan.show/4"),
      show.schema == "bandplan.show/5" || show.schema == "bandplan.show/4" || rows.contains(where: { $0["notes"] != nil }) == (show.schema == "bandplan.show/3")
    else { throw Fault.manifest }
    let privateFields = ["studioNotes","studioAnnotations","annotationOrphans","chordSummary","summary"]
    guard privateFields.allSatisfy({ raw?[$0] == nil }) else { throw Fault.manifest }
    var songs: [String: Occurrence] = [:]
    for (row, fields) in zip(show.rows, rows) {
      guard privateFields.allSatisfy({ fields[$0] == nil }) else { throw Fault.manifest }
      try row.chart.validate(fields["chart"])
      if show.schema == "bandplan.show/5" {
        guard let chart = fields["chart"], try chartDigest(chart) == row.pin else { throw Fault.manifest }
      }
      if let prior = songs[row.song], prior.pin != row.pin || prior.chart != row.chart {
        throw Fault.manifest
      }
      songs[row.song] = row
      if fields["notes"] == nil { continue }
      guard let notes = row.notes else { throw Fault.manifest }
      try notes.validate(raw: fields["notes"])
    }
    switch show.schema {
    case "bandplan.show/1":
      guard raw?["mix"] == nil else { throw Fault.manifest }
    case "bandplan.show/2", "bandplan.show/3", "bandplan.show/4", "bandplan.show/5":
      guard show.inputs == .duo else { throw Fault.manifest }
      if show.schema == "bandplan.show/2" || raw?["mix"] != nil {
        guard let mix = show.mix else { throw Fault.manifest }
        try mix.validate(Set(show.rows.map(\.id)), raw: raw?["mix"])
      }
    default: throw Fault.manifest
    }
    return show
  }
}
// Rust hashes JSON with lexicographically sorted keys. Natural sorting would
// reorder ".10" and ".2" in a copied section's word table.
func chartDigest(_ object: Any) throws -> String {
  func canonical(_ v: Any) throws -> String {
    if let map = v as? [String:Any] {
      let items = try map.keys.sorted().map { k in
        try canonical(k) + ":" + canonical(map[k]!)
      }
      return "{" + items.joined(separator:",") + "}"
    }
    if let list = v as? [Any] {
      return "[" + (try list.map(canonical)).joined(separator:",") + "]"
    }
    return String(decoding: try JSONSerialization.data(withJSONObject: v,options:[.fragmentsAllowed,.withoutEscapingSlashes]),as: UTF8.self)
  }
  return checksum(Data(try canonical(object).utf8))
}

func checksum(_ data: Data) -> String {
  SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
}
struct Cue: Codable, Equatable {
  let manifest: String
  let revision, epoch, sequence: Int
  let slot: String
}

private struct Tag: Decodable { let schema: String }
private struct Grant: Decodable {
  let manifest: String
  let revision, epoch, sequence: Int
  let key: [UInt8]
}

enum Playback: String {
  case studio = "Studio"
  case practice = "Studio • local practice"
  case prepared = "Prepared"
  case soundcheck = "Soundcheck"
  case armed = "Armed"
  case live = "Following controller"
  case manual = "Local only"
  case ended = "Ended"
}

struct Player {
  let show: Show
  let manifest: String
  let owner: Data
  private var controller: Data
  private(set) var epoch: Int
  private(set) var mode: Playback = .prepared
  private(set) var session: StudioSession?
  private(set) var last: Cue?
  private(set) var active: Occurrence?
  private(set) var pending: Cue?
  private var newestSnapshot: Cue?
  var nextSequence: Int { (last?.sequence ?? 0) + 1 }

  init(bundle: SignedDocument, trust: Data) throws {
    show = try bundle.verified(trust: trust)
    manifest = bundle.manifest
    epoch = show.epoch
    owner = trust
    controller = trust
  }

  mutating func soundcheck() throws {
    guard mode == .prepared else { throw Fault.sequence }
    mode = .soundcheck
  }
  mutating func arm(first: SignedDocument, check: LineCheck) throws {
    guard mode == .soundcheck, try read(first).sequence == 1 else { throw Fault.sequence }
    guard check.ready(for: self) else { throw Fault.identity }
    mode = .armed
  }
  // The signed set is content only. Practicing it never advances the committed stage sequence.
  mutating func loadPractice(_ review: StudioReview) throws {
    guard manifest == review.basedOn, owner == review.baseOwner else { throw Fault.stale }
    if let comparison = review.comparison {
      guard mode == .practice, comparison.current == active?.id,
        epoch == review.source.epoch, owner == review.source.owner
      else { throw Fault.stale }
      self = review.source
      mode = .practice
      // Missing selections stay unselected until an explicit local choice.
      active = show.rows.first { $0.id == comparison.current }
      return
    }
    guard mode == .prepared else { throw Fault.stale }
    self = review.source
    mode = .practice
    active = show.rows[0]
  }

  mutating func choose(slot: String, inManifest: String) throws {
    guard mode == .practice, inManifest == manifest else { throw Fault.stale }
    guard let row = show.rows.first(where: { $0.id == slot }) else { throw Fault.slot }
    active = row
  }

  mutating func end() {
    mode = .ended
    session = nil
    pending = nil
  }

  func read(_ signed: SignedDocument) throws -> Cue {
    let decoder = JSONDecoder()
    let bytes = try signed.authenticate(trust: controller)
    guard try decoder.decode(Tag.self, from: bytes).schema == "bandplan.activation/1" else {
      throw Fault.payload
    }
    let cue = try decoder.decode(Cue.self, from: bytes)
    guard cue.epoch == epoch else { throw Fault.stale }
    guard cue.revision == show.revision, cue.manifest == manifest else { throw Fault.manifest }
    guard cue.sequence > 0, cue.sequence < Int.max else { throw Fault.sequence }
    guard show.rows.contains(where: { $0.id == cue.slot }) else { throw Fault.slot }
    return cue
  }

  @discardableResult mutating func accept(_ signed: SignedDocument) throws -> Bool {
    guard mode == .armed || mode == .live else { throw Fault.sequence }
    let cue = try read(signed)
    if cue == last { return false }
    guard cue.sequence >= nextSequence else { throw Fault.stale }
    guard cue.sequence == nextSequence else { throw Fault.gap }
    follow(cue)
    return true
  }

  private mutating func follow(_ cue: Cue) {
    active = show.rows.first(where: { $0.id == cue.slot })
    last = cue
    newestSnapshot = nil
    pending = nil
    mode = .live
  }

  // Manual changes are visible here only and never issue a controller command.
  mutating func local(slot: String) throws {
    guard mode == .live || mode == .manual else { throw Fault.sequence }
    guard let selected = show.rows.first(where: { $0.id == slot }) else { throw Fault.slot }
    active = selected
    mode = .manual
    pending = nil
  }

  mutating func review(snapshot: SignedDocument) throws {
    guard mode == .manual, let last else { throw Fault.sequence }
    let latest = try read(snapshot)
    let floor = newestSnapshot ?? last
    guard latest.sequence > floor.sequence || latest == floor else { throw Fault.stale }
    newestSnapshot = latest
    pending = latest
  }

  mutating func rejoin(reviewed: Cue) throws {
    guard mode == .manual, pending == reviewed else { throw Fault.stale }
    follow(reviewed)
  }

  // Rehearsal only. A local operator must explicitly confirm the replacement's check.
  mutating func handoff(_ grant: SignedDocument, tested: Bool) throws {
    guard mode == .live, tested, let last, epoch < Int.max else { throw Fault.identity }
    let bytes = try grant.authenticate(trust: owner)
    let decoder = JSONDecoder()
    guard try decoder.decode(Tag.self, from: bytes).schema == "bandplan.controller/1" else {
      throw Fault.payload
    }
    let g = try decoder.decode(Grant.self, from: bytes)
    guard g.manifest == manifest, g.revision == show.revision, g.sequence == last.sequence,
      g.epoch == epoch + 1, Data(g.key) != controller
    else { throw Fault.stale }
    let key = try Curve25519.Signing.PublicKey(rawRepresentation: Data(g.key))
    controller = key.rawRepresentation
    epoch = g.epoch
  }
}

struct StudioReview {
  let source: Player
  let basedOn: String
  let baseOwner: Data
  let comparison: RevisionComparison?
  static let limit = 2 * 1024 * 1024
  init(_ bytes: Data, publisher: Data, current: Player) throws {
    guard current.mode == .prepared || current.mode == .practice, bytes.count <= Self.limit else { throw Fault.budget }
    let doc = try JSONDecoder().decode(SignedDocument.self, from: bytes)
    let candidate = try Player(bundle: doc, trust: publisher)
    guard candidate.show.set == "Brunch", candidate.show.revision > 0,
      candidate.show.rows.count <= 128,
      candidate.show.rows.allSatisfy({ row in
        let ids = Set(row.chart.words.map(\.id))
        return !row.id.isEmpty && row.chart.words.count <= 256 && ids.count == row.chart.words.count
          && Set(row.chart.chords.keys).isSubset(of: ids)
      })
    else { throw Fault.manifest }
    source = candidate
    basedOn = current.manifest
    baseOwner = current.owner
    comparison = current.mode == .practice ? try RevisionComparison(old: current, next: candidate) : nil
  }

  static func select(_ url: URL, current: Player) throws -> StudioReview {
    guard let trusted = Bundle.main.url(forResource: "publisher", withExtension: "json") else {
      throw Fault.identity
    }
    let key = try JSONDecoder().decode([UInt8].self, from: Data(contentsOf: trusted))
    return try readFile(url, publisher: Data(key), current: current)
  }

  static func readFile(_ url: URL, publisher: Data, current: Player) throws -> StudioReview {
    guard url.isFileURL else { throw Fault.payload }
    let granted = url.startAccessingSecurityScopedResource()
    defer { if granted { url.stopAccessingSecurityScopedResource() } }
    guard try url.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile == true else {
      throw Fault.payload
    }
    let file = try FileHandle(forReadingFrom: url)
    defer { try? file.close() }
    guard let bytes = try file.read(upToCount: limit + 1) else { throw Fault.payload }
    return try StudioReview(bytes, publisher: publisher, current: current)
  }
}

// A connected player has no write capability. Only signed reads can move its shared cursor.
extension Player {
  func recognizes(_ frame: StageFrame) -> Bool {
    guard frame.signer == controller, frame.manifest == manifest,
      frame.revision == show.revision, frame.epoch == epoch
    else { return false }
    if let slot = frame.slot { return show.rows.contains(where: { $0.id == slot }) }
    return true
  }

  mutating func join(
    _ proposal: StudioJoin, confirmed: StageFrame, check: LineCheck, effects: StudioEffects
  ) throws {
    guard mode == .prepared, proposal.review.comparison == nil, owner == proposal.review.baseOwner,
      manifest == proposal.review.basedOn, proposal.frame == confirmed else {
      throw Fault.stale
    }
    guard check.ready(for: proposal.review.source) else { throw Fault.identity }
    var candidate = proposal.review.source
    guard effects.matches(candidate) else { throw Fault.manifest }
    candidate.mode = .studio
    candidate.session = StudioSession(effects: effects, latest: confirmed, applied: confirmed)
    try candidate.applyStudio(confirmed)
    self = candidate
  }

  private mutating func applyStudio(_ frame: StageFrame) throws {
    guard let current = session, recognizes(frame) else { throw Fault.identity }
    if let slot = frame.slot {
      guard let row = show.rows.first(where: { $0.id == slot }) else { throw Fault.slot }
      let cue = Cue(
        manifest: manifest, revision: show.revision, epoch: epoch, sequence: frame.sequence,
        slot: slot)
      let signal = try current.effects.signal(
        for: row, in: self, cue: cue, previous: current.signal)
      active = row
      last = cue
      session?.signal = signal
    }
    session?.state = .following
    session?.applied = frame
  }

  mutating func holdStudio(_ problem: LinkState) {
    guard let previous = session, previous.state != .changed,
      problem == .offline || problem == .invalid
    else { return }
    session?.state = problem
  }
  mutating func chooseLocal(_ slot: String) throws {
    guard mode == .studio, let current = session,
      let row = show.rows.first(where: { $0.id == slot })
    else { throw Fault.slot }
    let signal = try current.effects.signal(for: row, in: self, cue: nil, previous: current.signal)
    active = row
    session?.signal = signal
    if current.state == .following || current.state == .review { session?.state = .manual }
  }

  @discardableResult mutating func observe(_ frame: StageFrame) throws -> Bool {
    guard mode == .studio, let current = session else { throw Fault.sequence }
    guard frame.signer == controller else { throw Fault.identity }
    guard current.state != .changed, frame.manifest == manifest, frame.revision == show.revision
    else {
      session?.state = .changed
      throw Fault.manifest
    }
    let previous = current.latest
    guard recognizes(frame), frame.sequence >= previous.sequence,
      frame.sequence == previous.sequence ? frame == previous : frame.slot != nil
    else { throw Fault.stale }
    if current.state == .following {
      guard frame != previous else { return false }
      if frame.sequence == previous.sequence + 1 {
        try applyStudio(frame)
        session?.latest = frame
        return true
      }
    }
    session?.latest = frame
    if current.state != .manual { session?.state = .review }
    return false
  }

  mutating func rejoinStudio(reviewed: StageFrame, confirmed: StageFrame) throws {
    guard let current = session, current.state == .manual || current.state == .review,
      current.latest == reviewed, reviewed == confirmed, confirmed.slot != nil,
      recognizes(confirmed)
    else { throw Fault.stale }
    try applyStudio(confirmed)
  }
}
