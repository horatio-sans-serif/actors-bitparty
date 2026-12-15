import SwiftUI

@main struct RehearsalApp: App {
  var body: some Scene { WindowGroup { LocalRehearsal() } }
}

enum Role: String, CaseIterable {
  case guitar = "Guitar"
  case vocal = "Vocal"
  case mixer = "Mixer"
}

struct LocalRehearsal: View {
  @State private var role: Role = .guitar
  @State private var player: Player?
  @State private var cues: [Cue] = []
  @State private var preview: Cue?
  @State private var failure: String?
  @State private var muted = true
  @State private var gain: [Double] = [-12, -12]
  @State private var applied: [Double] = [-12, -12]
  @State private var measurements: [Impulse] = []
  @State private var analysisError = false
  @State private var confirmMute = false
  var body: some View {
    NavigationStack {
      VStack(alignment: .leading, spacing: 28) {
        HStack {
          Picker("View", selection: $role) {
            ForEach(Role.allCases, id: \.self) { role in Text(role.rawValue).tag(role) }
          }.pickerStyle(.segmented).frame(maxWidth: 440)
          Spacer()
          Label("Rehearsal only / no audio", systemImage: "speaker.slash")
        }
        if let failure {
          ContentUnavailableView(
            "Show unavailable", systemImage: "exclamationmark.triangle", description: Text(failure))
        } else if let p = player {
          Text(
            "Brunch    /    r\(p.show.revision)    /    \(p.last?.sequence ?? 0) of \(cues.count)"
          ).foregroundStyle(.secondary)
          if let slot = p.active {
            Text(slot.chart.title).font(.system(size: 58, weight: .bold))
            Text("\(slot.bpm) BPM    /    \(slot.chart.key)").font(.title)
            if role == .mixer {
              ForEach(0..<2, id: \.self) { i in
                HStack {
                  Text(i == 0 ? "Guitar" : "Vocal").frame(width: 110, alignment: .leading)
                  Text("Reverb \(i == 0 ? slot.guitar : slot.vocal)%").frame(width: 150)
                  Slider(value: $gain[i], in: -60...0)
                  Text(String(format: "%.1f dB", gain[i])).monospacedDigit().frame(width: 92)
                }
              }
              HStack(spacing: 24) {
                Button("Apply levels") { applied = gain }.disabled(applied == gain)
                Button("Undo changes") { gain = applied }.disabled(applied == gain)
                Button(muted ? "Master muted" : "Master active") { confirmMute = true }
                  .confirmationDialog("Change simulated master mute?", isPresented: $confirmMute) {
                    Button(muted ? "Unmute simulation" : "Mute simulation") { muted.toggle() }
                  }
              }.buttonStyle(.bordered)
              if analysisError {
                Text("Offline soundcheck unavailable").foregroundStyle(.orange)
              } else if measurements.count == 2 {
                HStack(spacing: 32) {
                  ForEach(0..<2, id: \.self) { i in
                    let peak = 20 * log10(Double(measurements[i].peak)) + applied[i]
                    Text(
                      (i == 0 ? "Guitar" : "Vocal") + String(format: " test peak %.1f dBFS", peak))
                  }
                }.monospacedDigit().foregroundStyle(.secondary)
              } else {
                Text("Analyzing test signal…")
              }
            } else if role == .guitar {
              HStack(alignment: .bottom, spacing: 10) {
                ForEach(slot.chart.words) { word in
                  VStack(alignment: .leading) {
                    Text(slot.chart.chords[word.id] ?? "").foregroundStyle(.orange)
                    Text(word.text)
                  }
                }
              }.font(.title)
            } else {
              Text(slot.chart.words.map(\.text).joined(separator: " ")).font(.largeTitle)
            }
          } else {
            Text("Choose the first cue").font(.largeTitle)
          }
          Spacer()
          if let cue = preview, let row = p.show.rows.first(where: { $0.id == cue.slot }) {
            Text("Next   /   \(row.chart.title)   /   \(row.bpm) BPM   /   Guitar \(row.guitar)%")
          }
          HStack {
            Button("Preview next") { preview = cues[p.nextSequence - 1] }
              .disabled(p.nextSequence > cues.count)
            Button("Advance") { advance() }.disabled(preview == nil).buttonStyle(.borderedProminent)
          }.controlSize(.large).buttonStyle(.bordered)
        }
      }.padding(36).task { if player == nil { load() } }
        .task(id: player?.last?.sequence) {
          measurements = []
          analysisError = false
          guard let slot = player?.active else { return }
          let values = [slot.guitar, slot.vocal]
          do {
            let result = try await Task.detached(priority: .utility) {
              try values.map { try Impulse.render(wet: $0) }
            }.value
            guard !Task.isCancelled else { return }
            measurements = result
          } catch { if !Task.isCancelled { analysisError = true } }
        }
    }
  }
  private func load() {
    do {
      func file(_ id: String) throws -> Data {
        guard let url = Bundle.main.url(forResource: id, withExtension: "json") else {
          throw Fault.manifest
        }
        return try Data(contentsOf: url)
      }
      let signed = try JSONDecoder().decode(SignedShow.self, from: file("show"))
      let trusted = try JSONDecoder().decode([UInt8].self, from: file("trusted"))
      cues = try JSONDecoder().decode([Cue].self, from: file("cues"))
      player = try Player(bundle: signed, trust: Data(trusted))
    } catch { failure = "The local fixture could not be verified." }
  }
  private func advance() {
    guard let cue = preview else { return }
    do {
      try player?.accept(cue)
      preview = nil
    } catch { failure = "This cue does not match the signed show or controller sequence." }
  }
}
