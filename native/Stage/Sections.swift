import Foundation

/// One position per visit, one definition per section. Tokens stay in the
/// chart dictionary. No edited or flattened second copy travels in a show.
struct Arrangement: Codable, Equatable {
  struct Visit: Codable, Equatable { let id, section: String }
  struct Section: Codable, Equatable {
    let id, kind, name: String
    let parts: [Part]
    var title: String { kind.capitalized + (name.isEmpty ? "" : " · " + name) }
  }
  struct Part: Codable, Equatable {
    let id, tag: String
    let lines: [Line]
    let cues: [Beat]
  }
  struct Line: Codable, Equatable {
    let id: String
    let words, gaps: [String]
  }
  struct Beat: Codable, Equatable {
    let id, text, chord: String
    let bar, beat: Int
  }
  let order: [Visit]
  let sections: [Section]
  var summary: String {
    order.compactMap { v in sections.first { $0.id == v.section }?.title }.joined(separator: " → ")
  }

  func validate(_ chart: Chart, raw: Any?) throws {
    guard let raw else { throw Fault.manifest }
    let encoder = JSONEncoder()
    encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
    let bytes = try encoder.encode(self)
    guard bytes.count <= 65536,
      try JSONSerialization.data(
        withJSONObject: raw, options: [.sortedKeys, .withoutEscapingSlashes]) == bytes,
      (1...32).contains(order.count), (1...32).contains(sections.count),
      Set(order.map(\.section)) == Set(sections.map(\.id)), chart.words.count <= 256
    else { throw Fault.manifest }
    var ids = Set<String>()
    var used = Set<String>()
    func unique(_ id: String) throws {
      guard (1...96).contains(id.utf8.count),
        id.utf8.allSatisfy({
          (48...57).contains($0) || (65...90).contains($0) || (97...122).contains($0) || $0 == 45
            || $0 == 46
        }), ids.insert(id).inserted
      else { throw Fault.manifest }
    }
    func clean(_ value: String, _ n: Int) -> Bool {
      value.utf8.count <= n
        && !value.unicodeScalars.contains { scalar in
          switch scalar.value {
          case 0...31, 127...159, 0x200b...0x200f, 0x2028...0x202e, 0x2060...0x2069, 0xfeff:
            return true
          default: return false
          }
        }
    }
    func trimmed(_ s: String) -> Bool { s == s.trimmingCharacters(in: .whitespacesAndNewlines) }
    for w in chart.words {
      try unique(w.id)
      guard clean(w.text, 80), !w.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
      else { throw Fault.manifest }
    }
    for v in order { try unique(v.id) }
    for s in sections {
      try unique(s.id)
      guard ["intro", "verse", "chorus", "bridge", "solo", "outro", "custom"].contains(s.kind),
        clean(s.name, 48), trimmed(s.name), s.kind != "custom" || !s.name.isEmpty,
        (1...16).contains(s.parts.count)
      else { throw Fault.manifest }
      for p in s.parts {
        try unique(p.id)
        switch p.tag {
        case "lyrics":
          guard (1...32).contains(p.lines.count), p.cues.isEmpty else { throw Fault.manifest }
          for l in p.lines {
            try unique(l.id)
            guard !l.words.isEmpty, l.gaps.count == l.words.count + 1,
              l.gaps.allSatisfy({
                clean($0, 80)
                  && $0.unicodeScalars.allSatisfy {
                    !$0.properties.isAlphabetic && $0.properties.numericType == nil
                      && !(0x300...0x36f).contains($0.value)
                  }
              })
            else { throw Fault.manifest }
            for w in l.words where !used.insert(w).inserted { throw Fault.manifest }
          }
        case "instrumental":
          guard (1...32).contains(p.cues.count), p.lines.isEmpty else { throw Fault.manifest }
          var previous = 0
          for q in p.cues {
            try unique(q.id)
            guard (1...999).contains(q.bar), (1...32).contains(q.beat),
              q.bar * 32 + q.beat > previous,
              clean(q.text, 96), clean(q.chord, 16), trimmed(q.text), trimmed(q.chord),
              !q.text.isEmpty || !q.chord.isEmpty
            else { throw Fault.manifest }
            previous = q.bar * 32 + q.beat
          }
        default: throw Fault.manifest
        }
      }
    }
    guard used == Set(chart.words.map(\.id)), Set(chart.chords.keys).isSubset(of: used),
      chart.chords.values.allSatisfy({ !$0.isEmpty && clean($0, 16) })
    else { throw Fault.manifest }
  }
}

struct ScoreVisit: Identifiable {
  struct Piece: Identifiable {
    let id, text: String
    let chord: String?
    let leading: String
    var rest: String { String(text.dropFirst(leading.count)) }
  }
  struct Row: Identifiable {
    let id: String
    let prefix: String
    let pieces: [Piece]
    let cue: Bool
    var text: String { prefix + pieces.map(\.text).joined() }
  }
  let id, title: String
  let rows: [Row]
}
extension Chart {
  var progression: String {
    let sequence: [String]
    if let a = arrangement {
      sequence = a.order.flatMap { v -> [String] in
        guard let s = a.sections.first(where:{ $0.id == v.section }) else { return [] }
        return s.parts.flatMap { p in
          p.lines.flatMap { line in line.words.compactMap { chords[$0] } }
            + p.cues.map(\.chord).filter { !$0.isEmpty }
        }
      }
    } else {
      sequence = words.compactMap { chords[$0.id] }
    }
    return "Chords in " + key + " · " + (sequence.isEmpty ? "None" : sequence.joined(separator:" → "))
  }

  func leading(_ id:String, _ text:String) -> String {
    String(text.prefix(chordAnchors?[id]?.offset ?? 0))
  }

  /// Used only after SignedDocument has validated IDs, gaps and cue bounds.
  func score(guitar: Bool) -> [ScoreVisit] {
    guard let a = arrangement else { return [] }
    let words = Dictionary(uniqueKeysWithValues: self.words.map { ($0.id, $0.text) })
    return a.order.enumerated().compactMap { i, v in
      guard let s = a.sections.first(where: { $0.id == v.section }) else { return nil }
      var rows: [ScoreVisit.Row] = []
      for p in s.parts {
        for l in p.lines {
          var pieces: [ScoreVisit.Piece] = []
          for (j, id) in l.words.enumerated() {
            pieces.append(
              .init(
                id: id, text: (words[id] ?? "") + l.gaps[j + 1], chord: guitar ? chords[id] : nil,
                leading: guitar ? leading(id,words[id] ?? "") : ""))
          }
          rows.append(.init(id: l.id, prefix: l.gaps[0], pieces: pieces, cue: false))
        }
        for q in p.cues {
          let text = ["Bar \(q.bar)", "Beat \(q.beat)", guitar ? q.chord : "", q.text].filter {
            !$0.isEmpty
          }.joined(separator: " · ")
          rows.append(.init(id: q.id, prefix: text, pieces: [], cue: true))
        }
      }
      return ScoreVisit(id: v.id, title: "\(i+1) · \(s.title)", rows: rows)
    }
  }
}
