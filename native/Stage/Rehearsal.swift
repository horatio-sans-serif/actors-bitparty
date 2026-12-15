import SwiftUI
import UniformTypeIdentifiers

#if !os(macOS)
  @main
#endif
struct RehearsalApp: App {
  var body: some Scene {
    WindowGroup {
      LocalRehearsal()
        #if os(macOS)
          .frame(minWidth: 800, idealWidth: 960, minHeight: 690, idealHeight: 740)
        #endif
    }
  }
}

enum Role: String, CaseIterable {
  case guitar = "Guitar"
  case vocal = "Vocal"
  case mixer = "Mixer"
}

private struct PrimaryAction: ButtonStyle {
  @Environment(\.isEnabled) private var enabled
  func makeBody(configuration: Configuration) -> some View {
    configuration.label.font(.system(size: 16, weight: .semibold)).foregroundStyle(.black)
      .padding(.horizontal, 19).padding(.vertical, 11)
      .background(Color(red: 0.52, green: 0.92, blue: 0.73), in: Capsule())
      .opacity(!enabled ? 0.42 : configuration.isPressed ? 0.76 : 1)
  }
}

struct LocalRehearsal: View {
  @State private var role: Role = .guitar
  @State private var player: Player?
  @State private var cues: [SignedDocument] = []
  @State private var localChoice = ""
  @State private var notice: String?
  @State private var picking = false
  @State private var proposal: StudioReview?
  @State private var endConfirmation = false
  @State private var preview: Cue?
  @State private var failure: String?
  @State private var muted = true
  @State private var gain: [Double] = [-12, -12]
  @State private var applied: [Double] = [-12, -12]
  @State private var measurements: [Impulse] = []
  @State private var analysisError = false
  @State private var confirmMute = false
  private let accent = Color(red: 0.52, green: 0.92, blue: 0.73)
  var body: some View {
    VStack(alignment: .leading, spacing: 22) {
      HStack {
        Label("BRUNCH", systemImage: "waveform")
          .font(.headline.weight(.bold)).foregroundStyle(accent)
        Spacer()
        Picker("View", selection: $role) {
          ForEach(Role.allCases, id: \.self) { role in Text(role.rawValue).tag(role) }
        }.labelsHidden().pickerStyle(.segmented).frame(maxWidth: 320)
        Spacer()
        Label("Silent rehearsal", systemImage: "speaker.slash").foregroundStyle(.secondary)
      }
      Divider()
      if let failure {
        ContentUnavailableView(
          "Show unavailable", systemImage: "exclamationmark.triangle", description: Text(failure))
      } else if let review = proposal {
        Text("Review Studio export    /    r\(review.source.show.revision)").foregroundStyle(accent)
        ScrollView { setList(review.source.show) }
        Divider()
        HStack {
          Button("Load for practice") {
            handle {
              try player?.loadPractice(review)
              let rows = review.source.show.rows
              localChoice = rows[min(1, rows.count - 1)].id
              proposal = nil
              preview = nil
            }
          }.buttonStyle(PrimaryAction())
          Button("Cancel") { proposal = nil }.keyboardShortcut(.cancelAction)
        }
      } else if let p = player {
        HStack {
          Text(p.mode.rawValue).fontWeight(.medium).foregroundStyle(
            p.mode == .manual ? Color.orange : accent)
          Spacer()
          Text(
            p.mode == .practice || p.mode == .ended
              ? "\(p.show.rows.count) slots    /    r\(p.show.revision)"
              : "Cue \(p.last?.sequence ?? 0) of \(cues.count)    /    r\(p.show.revision)"
          )
          .foregroundStyle(.secondary)
        }
        if let slot = p.active, p.mode != .ended {
          HStack(alignment: .firstTextBaseline) {
            Text(slot.chart.title).font(.system(size: 54, weight: .bold))
            Spacer()
            Text("\(slot.bpm) BPM    /    \(slot.chart.key)").font(.title2.monospacedDigit())
          }
          if role == .mixer {
            ForEach(0..<2, id: \.self) { i in
              HStack {
                Text(i == 0 ? "Guitar" : "Vocal").frame(width: 110, alignment: .leading)
                Text("Reverb \(i == 0 ? slot.guitar : slot.vocal)%").frame(width: 150)
                Slider(value: $gain[i], in: -60...0).accessibilityLabel(
                  i == 0 ? "Guitar level" : "Vocal level")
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
            ScrollView(.horizontal) {
              HStack(alignment: .bottom, spacing: 10) {
                ForEach(slot.chart.words) { word in
                  VStack(alignment: .leading) {
                    Text(slot.chart.chords[word.id] ?? "").foregroundStyle(accent).fontWeight(.bold)
                    Text(word.text)
                  }
                }
              }.font(.system(size: 36, weight: .medium)).padding(.top, 32)
            }
          } else {
            ScrollView {
              Text(slot.chart.words.map(\.text).joined(separator: " ")).font(
                .system(size: 42, weight: .medium)
              ).padding(.top, 32).frame(maxWidth: .infinity, alignment: .leading)
            }
          }
        } else {
          ScrollView { setList(p.show) }
        }
        Spacer()
        if let cue = preview, let row = p.show.rows.first(where: { $0.id == cue.slot }) {
          Text("Next   /   \(row.chart.title)   /   \(row.bpm) BPM   /   Guitar \(row.guitar)%")
            .foregroundStyle(accent).fontWeight(.medium)
        }
        if let notice { Text(notice).foregroundStyle(.orange) }
        Divider()
        controls(p).controlSize(.large).buttonStyle(.bordered)
      }
    }.font(.system(size: 16)).padding(34)
      .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
      .background(Color(red: 0.045, green: 0.115, blue: 0.095).ignoresSafeArea())
      .tint(accent)
      .environment(\.colorScheme, .dark)
      .task { if player == nil { load() } }
      .fileImporter(isPresented: $picking, allowedContentTypes: [.json]) { result in
        guard case .success(let url) = result, let current = player else { return }
        do {
          proposal = try StudioReview.select(url, current: current)
          notice = nil
        } catch {
          notice = "Cannot verify this file. Choose a signed Brunch export from the paired editor."
        }
      }
      .task(id: player?.active?.id) {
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
  private func setList(_ show: Show) -> some View {
    VStack(alignment: .leading, spacing: 18) {
      Text("Tonight’s set").font(.system(size: 46, weight: .bold))
      HStack {
        Text("Song")
        Spacer()
        Text("Tempo").frame(width: 112, alignment: .trailing)
        Text("Guitar reverb").frame(width: 112, alignment: .trailing)
        Text("Vocal reverb").frame(width: 112, alignment: .trailing)
      }.foregroundStyle(.secondary).padding(.top, 15)
      ForEach(Array(show.rows.enumerated()), id: \.element.id) { index, row in
        Divider()
        HStack {
          Text(String(format: "%02d", index + 1)).foregroundStyle(accent).monospacedDigit()
          Text(row.chart.title).font(.title2.weight(.medium))
          Spacer()
          Text("\(row.bpm) BPM").frame(width: 112, alignment: .trailing)
          Text("\(row.guitar)%").frame(width: 112, alignment: .trailing)
          Text("\(row.vocal)%").frame(width: 112, alignment: .trailing)
        }.monospacedDigit()
      }
    }
  }
  static func loadResources() throws -> (Player, [SignedDocument]) {
    func file(_ id: String) throws -> Data {
      guard let url = Bundle.main.url(forResource: id, withExtension: "json") else {
        throw Fault.manifest
      }
      return try Data(contentsOf: url)
    }
    let signed = try JSONDecoder().decode(SignedDocument.self, from: file("show"))
    let trusted = try JSONDecoder().decode([UInt8].self, from: file("trusted"))
    let cues = try JSONDecoder().decode([SignedDocument].self, from: file("cues"))
    let loaded = try Player(bundle: signed, trust: Data(trusted))
    guard !cues.isEmpty else { throw Fault.gap }
    for (i, signed) in cues.enumerated() {
      guard try loaded.read(signed).sequence == i + 1 else { throw Fault.gap }
    }
    return (loaded, cues)
  }
  init() {}
  #if os(macOS)
    init(
      snapshot: Player, signed: [SignedDocument], role: Role, preview: Cue? = nil,
      proposal: StudioReview? = nil
    ) throws {
      _proposal = State(initialValue: proposal)
      _player = State(initialValue: snapshot)
      _cues = State(initialValue: signed)
      _role = State(initialValue: role)
      _preview = State(initialValue: preview)
      let selected = snapshot.active?.id ?? snapshot.show.rows[0].id
      let i = snapshot.show.rows.firstIndex(where: { $0.id == selected }) ?? 0
      _localChoice = State(
        initialValue: snapshot.mode == .practice
          ? snapshot.show.rows[(i + 1) % snapshot.show.rows.count].id : selected)
      if let slot = snapshot.active {
        _measurements = State(
          initialValue: try [slot.guitar, slot.vocal].map { try Impulse.render(wet: $0) })
      }
    }
  #endif
  private func load() {
    do {
      let (loaded, list) = try Self.loadResources()
      cues = list
      localChoice = loaded.show.rows[0].id
      player = loaded
    } catch { failure = "The local fixture could not be verified." }
  }
  private func handle(_ action: () throws -> Void) {
    do {
      try action()
      notice = nil
    } catch { notice = "Cue refused. The current song has been kept." }
  }
  @ViewBuilder private func controls(_ p: Player) -> some View {
    switch p.mode {
    case .prepared:
      HStack(spacing: 18) {
        Button("Start soundcheck") { handle { try player?.soundcheck() } }
          .buttonStyle(PrimaryAction())
        if Bundle.main.url(forResource: "publisher", withExtension: "json") != nil {
          Button("Open Studio export") { picking = true }
        }
      }
    case .practice:
      HStack {
        Picker("Next slot", selection: $localChoice) {
          ForEach(Array(p.show.rows.enumerated()), id: \.element.id) { n, row in
            Text("\(n+1)  ·  \(row.chart.title)  ·  \(row.bpm) BPM  ·  Guitar \(row.guitar)%").tag(
              row.id)
          }
        }
        Button("Advance") {
          handle {
            try player?.choose(slot: localChoice, inManifest: p.manifest)
            if let n = p.show.rows.firstIndex(where: { $0.id == localChoice }) {
              localChoice = p.show.rows[(n + 1) % p.show.rows.count].id
            }
          }
        }.buttonStyle(PrimaryAction()).keyboardShortcut(.return, modifiers: [])
        Spacer()
        Button("End") { endConfirmation = true }.confirmationDialog(
          "End local practice?", isPresented: $endConfirmation
        ) {
          Button("End practice") {
            player?.end()
            muted = true
          }
        }
      }
    case .soundcheck:
      Text("Verified \(p.show.rows.count) slots and \(cues.count) cues")
      Button("Arm rehearsal") { handle { try player?.arm(first: cues[0]) } }
        .buttonStyle(PrimaryAction())
    case .armed, .live, .manual:
      if p.mode != .armed {
        HStack {
          Picker("Local song", selection: $localChoice) {
            ForEach(p.show.rows) { row in Text("\(row.chart.title) · \(row.bpm) BPM").tag(row.id) }
          }
          Button("Use locally") {
            handle {
              try player?.local(slot: localChoice)
              preview = nil
            }
          }
          Spacer()
          Button("End") { endConfirmation = true }
            .confirmationDialog("End this rehearsal?", isPresented: $endConfirmation) {
              Button("End rehearsal") {
                player?.end()
                muted = true
                preview = nil
              }
            }
        }
      }
      if p.mode == .manual {
        HStack {
          if let reviewed = p.pending,
            let row = p.show.rows.first(where: { $0.id == reviewed.slot })
          {
            Text(
              "Controller  /  \(row.chart.title)  /  \(row.bpm) BPM  /  Cue \(reviewed.sequence)")
            Button("Rejoin") { handle { try player?.rejoin(reviewed: reviewed) } }.buttonStyle(
              PrimaryAction())
          } else {
            Button("Check controller") {
              handle { try player?.review(snapshot: cues[min(p.nextSequence + 2, cues.count - 1)]) }
            }
          }
        }
      } else {
        HStack {
          Button("Preview next") {
            handle {
              guard let current = player, current.nextSequence <= cues.count else {
                throw Fault.gap
              }
              preview = try current.read(cues[current.nextSequence - 1])
            }
          }.disabled(p.nextSequence > cues.count).keyboardShortcut("j", modifiers: [])
          Button("Advance") {
            handle {
              guard let selected = preview, let current = player, current.nextSequence <= cues.count
              else { throw Fault.gap }
              let signed = cues[current.nextSequence - 1]
              guard try current.read(signed) == selected else { throw Fault.stale }
              try player?.accept(signed)
              preview = nil
            }
          }.disabled(preview == nil).buttonStyle(PrimaryAction())
            .keyboardShortcut(.return, modifiers: [])
        }
      }
    case .ended:
      Button("Prepare again") {
        muted = true
        gain = [-12, -12]
        applied = gain
        load()
      }
    }
  }
}
