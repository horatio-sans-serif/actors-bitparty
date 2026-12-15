import Foundation

/// Compares only verified show documents. Names and list positions are display data.
struct RevisionComparison {
  struct Change: Identifiable {
    let id, heading: String
    let fields: [String]
    let orphan: Bool
  }
  let from, to: Int
  let current: String?
  let changes: [Change]
  let removed, added: Int
  let defaultsChanged: Bool
  let losesSelection: Bool

  private static func mixer(_ show: Show, slot: String, line: String) -> String {
    let patch = show.mix?.slots[slot]?[line]
    let defaults = show.mix?.defaults[line]
    let value = patch?.gainTenthsDb ?? defaults?.gainTenthsDb ?? -120
    let muted = patch?.mute ?? defaults?.mute ?? false
    let gainSource =
      patch?.gainTenthsDb != nil ? "slot" : defaults?.gainTenthsDb != nil ? "show" : "safe"
    let muteSource = patch?.mute != nil ? "slot" : defaults?.mute != nil ? "show" : "safe"
    return String(format: "%.1f dB", Double(value) / 10) + " (\(gainSource)), "
      + (muted ? "muted" : "on") + " (\(muteSource))"
  }

  init(old: Player, next: Player) throws {
    let a = old.show
    let b = next.show
    guard old.mode == .practice, old.owner == next.owner, old.epoch == next.epoch,
      a.set == b.set, a.scope == b.scope, b.revision > a.revision,
      b.inputs == .duo, a.inputs == b.inputs, old.manifest != next.manifest
    else { throw Fault.stale }
    from = a.revision
    to = b.revision
    let selected = old.active?.id
    current = selected
    defaultsChanged = (a.mix?.defaults ?? [:]) != (b.mix?.defaults ?? [:])
    var results: [Change] = []
    let incoming = Dictionary(uniqueKeysWithValues: b.rows.enumerated().map { ($1.id, $0) })
    let known = Set(a.rows.map(\.id))
    let missing = a.rows.filter { incoming[$0.id] == nil }
    removed = missing.count
    added = b.rows.filter { !known.contains($0.id) }.count
    losesSelection = missing.contains { $0.id == selected }
    for (i, x) in a.rows.enumerated() {
      let id = x.id
      guard let j = incoming[id] else {
        var lost = ["chart"]
        if x.notes != nil { lost.append("performer notes") }
        if a.mix?.slots[id] != nil { lost.append("mixer override") }
        if id == selected { lost.append("current selection") }
        results.append(
          Change(
            id: id, heading: "Removed · \(i + 1) · \(x.chart.title)",
            fields: ["Orphaned · " + lost.joined(separator: ", ")], orphan: true))
        continue
      }
      let y = b.rows[j]
      guard x.song == y.song else { throw Fault.slot }
      var fields: [String] = []
      if i != j { fields.append("Position \(i + 1) → \(j + 1)") }
      if x.pin != y.pin {
        if let left = x.chart.revision, let right = y.chart.revision, left != right {
          fields.append("Chart r\(left) → r\(right)")
        } else {
          fields.append("Chart \(x.pin.prefix(10)) → \(y.pin.prefix(10))")
        }
      } else if x.chart != y.chart {
        throw Fault.manifest
      }
      func field(_ name: String, _ left: String?, _ right: String?) {
        if left != right { fields.append("\(name) \(left ?? "—") → \(right ?? "—")") }
      }
      if x.chart.arrangement != y.chart.arrangement || (y.chart.arrangement != nil && x.chart.words != y.chart.words) {
        fields.append("Arrangement · " + (y.chart.arrangement?.summary ?? "Single line"))
      }
      if x.chart.chordAnchors != nil || y.chart.chordAnchors != nil {
        if x.chart.progression != y.chart.progression {
          fields.append(y.chart.progression)
        }
        if x.chart.chordAnchors != y.chart.chordAnchors {
          for w in y.chart.words {
            if let mark = y.chart.chordAnchors?[w.id],
               x.chart.chordAnchors?[w.id] != mark, let label = y.chart.chords[w.id] {
              fields.append("\(label) · \(w.text) · character \(mark.offset + 1)")
            }
          }
        }
      }
      field("Title", x.chart.title, y.chart.title)
      field("Original artist", x.chart.originalArtist, y.chart.originalArtist)
      field("Key", x.chart.key, y.chart.key)
      field("Chart BPM", x.chart.bpm.map(String.init), y.chart.bpm.map(String.init))
      field("Year", x.chart.year.map(String.init), y.chart.year.map(String.init))
      field("Copyright", x.chart.copyright, y.chart.copyright)
      field("Source", x.chart.provenance, y.chart.provenance)
      if x.bpm != y.bpm { fields.append("Tempo \(x.bpm) → \(y.bpm) BPM") }
      if x.guitar != y.guitar { fields.append("Guitar reverb \(x.guitar)% → \(y.guitar)%") }
      if x.vocal != y.vocal { fields.append("Vocal reverb \(x.vocal)% → \(y.vocal)%") }
      if x.notes?.guitar != y.notes?.guitar { fields.append("Guitar settings changed") }
      if x.notes?.singer != y.notes?.singer { fields.append("Singer cues changed") }
      for line in InputPlan.duo.lines {
        let left = Self.mixer(a, slot: id, line: line.id)
        let right = Self.mixer(b, slot: id, line: line.id)
        if left != right { fields.append("\(line.role) mixer · \(left) → \(right)") }
      }
      if !fields.isEmpty {
        results.append(
          Change(
            id: id, heading: "Slot \(i + 1) · \(x.chart.title)",
            fields: fields, orphan: false))
      }
    }
    for (i, y) in b.rows.enumerated() where !known.contains(y.id) {
      results.append(
        Change(
          id: y.id, heading: "Added · \(i + 1) · \(y.chart.title)",
          fields: ["\(y.bpm) BPM"], orphan: false))
    }
    changes = results
  }
}
