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
  @State private var note: NoteAddress?
  private var noteAddress: NoteAddress? {
    guard joining == nil, proposal == nil, let player else { return nil }
    return NoteAddress(player,role:role.rawValue)
  }
  @State private var cues: [SignedDocument] = []
  @State private var localChoice = ""
  @State private var notice: String?
  @State private var picking = false
  @State private var proposal: StudioReview?
  @State private var link: StudioLink?
  @State private var joining: StudioJoin?
  @State private var studioEffects = StudioEffectReview()
  @State private var contacting = false
  @State private var endConfirmation = false
  @State private var preview: CuePreparation?
  @State private var failure: String?
  @State private var desk = RehearsalDesk()
  @State private var inputs = LineCheck()
  private var reviewDrill: RecoveryDrill?
  private var reviewRecorder: RecorderTrial?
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
        if let address = noteAddress {
          Button("Private note", systemImage:"lock") { note=address }
        }
        Label("Silent rehearsal", systemImage: "speaker.slash").foregroundStyle(.secondary)
      }
      Divider()
      if let failure {
        ContentUnavailableView(
          "Show unavailable", systemImage: "exclamationmark.triangle", description: Text(failure))
      } else if let plan = joining {
        HStack {
          Text("Review Studio connection    /    r\(plan.frame.revision)").foregroundStyle(accent)
          Spacer()
          if studioEffects.ready(for: plan.review.source) {
            Text("Effects verified").foregroundStyle(accent)
          } else if studioEffects.request != nil {
            Text("Checking effects…").foregroundStyle(.secondary)
          } else {
            Text(studioEffects.failure?.message ?? "Effects unavailable.").foregroundStyle(.orange)
            Button("Retry effects") { studioEffects.start() }
          }
        }
        ScrollView { setList(plan.review.source.show) }
        inputPanel(plan.review.source).disabled(contacting)
        if let current = plan.review.source.show.rows.first(where: { $0.id == plan.frame.slot }) {
          Text(
            "Current    /    \(current.chart.title)    /    \(current.bpm) BPM    /    Cue \(plan.frame.sequence)"
          )
        } else {
          Text("Waiting for the first cue")
        }
        if let notice { Text(notice).foregroundStyle(.orange) }
        Divider()
        HStack {
          Button("Join as \(role.rawValue)") { connect(plan) }.buttonStyle(PrimaryAction())
            .disabled(
              !inputs.ready(for: plan.review.source)
                || !studioEffects.ready(for: plan.review.source))
          Button("Cancel") {
            inputs.invalidate()
            joining = nil
            studioEffects = StudioEffectReview()
            link = nil
            notice = nil
          }.keyboardShortcut(.cancelAction)
        }.disabled(contacting)
      } else if let review = proposal {
        if let diff = review.comparison {
          revisionPanel(diff, incoming: review.source.show)
        } else {
          Text("Review Studio export    /    r\(review.source.show.revision)").foregroundStyle(accent)
          ScrollView { setList(review.source.show) }
        }
        if let notice { Text(notice).foregroundStyle(.orange) }
        Divider()
        HStack {
          Button(review.comparison == nil ? "Load for practice" : "Apply revision") {
            handle {
              try player?.loadPractice(review)
              let rows = review.source.show.rows
              if let i = rows.firstIndex(where: { $0.id == player?.active?.id }) {
                localChoice = rows[(i + 1) % rows.count].id
              } else { localChoice = rows[0].id }
              proposal = nil
              preview = nil
            }
          }.buttonStyle(PrimaryAction())
          Button("Cancel") { proposal = nil; notice = nil }.keyboardShortcut(.cancelAction)
        }
      } else if let p = player {
        status(p)
        if let slot = p.active, p.mode != .ended {
          HStack(alignment: .firstTextBaseline) {
            Text(slot.chart.title).font(.system(size: 54, weight: .bold))
            Spacer()
            VStack(alignment: .trailing, spacing: 4) {
              Text("\(slot.bpm) BPM    /    \(slot.chart.key)").font(.title2.monospacedDigit())
              if role == .guitar {
                ScrollView(.horizontal) {
                  Text(verbatim: slot.chart.progression).font(.title3.bold())
                    .foregroundStyle(accent).fixedSize()
                }.frame(maxWidth: 460).defaultScrollAnchor(.leading)
              }
            }
          }
          if let notes = stageNotes(slot) {
            Text(verbatim: notes).font(.title2.weight(.semibold)).foregroundStyle(accent)
              .fixedSize(horizontal: false, vertical: true)
          }
          if role == .mixer && desk.scene != p.selectedScene {
            ProgressView("Recalling mixer scene")
          } else if role == .mixer {
            MixerPanel(
              desk: $desk, slot: slot, manifest: p.manifest, epoch: p.epoch,
              studio: p.session?.signal, drill: reviewDrill, recorder: reviewRecorder
            )
            .id("\(p.manifest)/\(p.epoch)/\(slot.id)")
          } else if slot.chart.arrangement != nil {
            SectionScore(visits: slot.chart.score(guitar: role == .guitar), accent: accent)
              .id(slot.pin + role.rawValue)
          } else if role == .guitar {
            ScrollView(.horizontal) {
              HStack(alignment: .bottom, spacing: 10) {
                ForEach(slot.chart.words) { word in
                  ChordWord(text: word.text, leading: slot.chart.leading(word.id,word.text),
                            chord: slot.chart.chords[word.id], accent: accent, large: true)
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
        if p.mode == .soundcheck { inputPanel(p) }
        if let preview, let row = p.show.rows.first(where: { $0.id == preview.cue.slot }) {
          HStack {
            Text("Next   /   \(row.chart.title)   /   \(row.bpm) BPM   /   Guitar \(row.guitar)%")
              .foregroundStyle(accent).fontWeight(.medium)
            Spacer()
            Text(preview.status)
              .foregroundStyle(preview.check == nil ? Color.orange : accent)
          }
          if let notes = stageNotes(row) {
            Text(verbatim: notes).font(.headline).fixedSize(horizontal: false, vertical: true)
          }
        }
        if let notice { Text(notice).foregroundStyle(.orange) }
        Divider()
        controls(p).controlSize(.large).buttonStyle(.bordered).disabled(contacting)
      }
    }.font(.system(size: 16)).padding(34)
      .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
      .background(Color(red: 0.045, green: 0.115, blue: 0.095).ignoresSafeArea())
      .tint(accent)
      .environment(\.colorScheme, .dark)
      .task { if player == nil { load() } }
      .sheet(item:$note) { address in
        if address == noteAddress { PrivateNotePanel(address:address) }
      }
      .onChange(of:noteAddress) { _,_ in note=nil }
      .onChange(of: player?.selectedScene, initial: true) { _, scene in desk.bind(scene) }
      .task(id: studioEffects.request) {
        guard let id = studioEffects.request, let source = joining?.review.source else { return }
        let worker = Task.detached(priority: .userInitiated) { try StudioEffects(source) }
        do {
          let result = try await withTaskCancellationHandler(
            operation: { try await worker.value }, onCancel: { worker.cancel() })
          guard !Task.isCancelled, let current = joining?.review.source else { return }
          studioEffects.finish(.success(result), id: id, source: current)
        } catch {
          guard !Task.isCancelled, let current = joining?.review.source,
            studioEffects.request == id
          else { return }
          if let failure = error as? StudioEffects.Failure {
            studioEffects.finish(.failure(failure), id: id, source: current)
          } else {
            studioEffects = StudioEffectReview()
          }
        }
      }
      .task(id: preview?.request) {
        guard let id = preview?.request, let cue = preview?.cue, let current = player,
          current.nextSequence <= cues.count
        else { return }
        let signed = cues[current.nextSequence - 1]
        let worker = Task.detached(priority: .userInitiated) {
          try EffectCheck(player: current, signed: signed, selection: cue)
        }
        let result = try? await withTaskCancellationHandler(
          operation: { try await worker.value }, onCancel: { worker.cancel() })
        guard !Task.isCancelled else { return }
        preview?.finish(result, request: id)
      }
      .task(id: player?.session?.id) {
        if let id = player?.session?.id, let link { await listen(link, id: id) }
      }
      .fileImporter(isPresented: $picking, allowedContentTypes: [.json]) { result in
        guard case .success(let url) = result, let current = player else { return }
        do {
          proposal = try StudioReview.select(url, current: current)
          notice = nil
        } catch {
          notice = current.mode == .practice
            ? "Cannot load this revision. Choose a newer export from the same paired editor."
            : "Cannot verify this file. Choose a signed Brunch export from the paired editor."
        }
      }
  }
  private func status(_ p: Player) -> some View {
    HStack {
      if let slot = p.active?.id, p.mode != .ended,
        let index = p.show.rows.firstIndex(where: { $0.id == slot })
      {
        Text("Slot \(index + 1)").fontWeight(.semibold).monospacedDigit()
        Divider().frame(height: 17)
      }
      if let connected = p.session {
        Text(connected.state.rawValue).fontWeight(.medium)
          .foregroundStyle(connected.state == .following ? accent : Color.orange)
        Spacer()
        Text("Cue \(connected.applied.sequence)    /    r\(p.show.revision)").foregroundStyle(
          .secondary)
      } else {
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
    }
  }
  @ViewBuilder private func inputPanel(_ target: Player) -> some View {
    if target.show.inputs != .duo {
      Label(
        "This show needs a new input plan. Publish it again in Studio.",
        systemImage: "exclamationmark.triangle"
      )
      .foregroundStyle(.orange)
    } else {
      let ready = inputs.ready(for: target)
      VStack(alignment: .leading, spacing: 12) {
        HStack {
          Text("Simulated inputs").font(.headline)
          #if os(macOS)
            Text("Two Mac senders · 48 kHz · master muted").foregroundStyle(.secondary)
          #else
            Text("48 kHz · mono · master muted").foregroundStyle(.secondary)
          #endif
          Spacer()
          Button("Check lines") {
            #if os(macOS)
              inputs.begin(for: target)
            #else
              inputs.run(for: target)
            #endif
          }
          .disabled(inputs.pending != nil)
          .keyboardShortcut("k", modifiers: .command)
        }
        ForEach(Array(InputPlan.duo.lines.enumerated()), id: \.element.id) { i, line in
          HStack(spacing: 14) {
            Text(line.role).frame(width: 72, alignment: .leading)
            Picker(
              line.role + " input",
              selection: Binding(
                get: { inputs.sources[i] }, set: { inputs.assign($0, at: i) }
              )
            ) {
              ForEach(VirtualInput.allCases, id: \.self) { source in
                Text(source.rawValue).tag(source)
              }
            }.labelsHidden().pickerStyle(.segmented).frame(maxWidth: 210)
            Image(systemName: "arrow.right").foregroundStyle(.secondary)
            Text("Strip \(line.strip)")
            Spacer()
            Text(inputs.status(for: target, at: i))
              .foregroundStyle(ready ? accent : Color.orange)
          }
        }
      }
      #if os(macOS)
        .task(id: inputs.pending?.id) {
          guard let trial = inputs.pending else { return }
          let worker = Task.detached(priority: .userInitiated) { try MacSenders.check(trial) }
          let result = await withTaskCancellationHandler(
            operation: { await worker.result }, onCancel: { worker.cancel() })
          guard !Task.isCancelled, let current = joining?.review.source ?? player else { return }
          switch result {
          case .success(let reading):
            inputs.finish(reading, id: trial.id, for: current)
          case .failure(let error):
            inputs.finish(nil, id: trial.id, for: current, timeout: error as? LineCheck.Timeout)
          }
        }
      #endif
    }
  }
  @ViewBuilder private func revisionPanel(_ diff: RevisionComparison, incoming: Show) -> some View {
    HStack {
      Text("Review set revision").font(.title.weight(.semibold))
      Spacer()
      Text("r\(diff.from) → r\(diff.to)").font(.title2).foregroundStyle(accent)
    }
    Text("\(diff.removed) removed    /    \(diff.added) added    /    \(diff.changes.count - diff.removed - diff.added) changed")
    if diff.losesSelection {
      Text("Current slot removed. Choose a song after applying.").foregroundStyle(.orange)
    }
    ScrollView {
      VStack(alignment: .leading, spacing: 12) {
        if diff.defaultsChanged { Text("Mixer defaults changed") }
        ForEach(diff.changes) { item in
          Divider()
          Text(verbatim: item.heading).font(.headline)
          Text(verbatim: item.id).font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary)
          Text(verbatim: item.fields.joined(separator: "    /    "))
            .foregroundStyle(item.orphan ? Color.orange : accent).fixedSize(horizontal: false, vertical: true)
          if let old = player?.show.rows.first(where: { $0.id == item.id }),
            let next = incoming.rows.first(where: { $0.id == item.id }),
            stageNotes(old) != stageNotes(next)
          {
            Text(verbatim: (stageNotes(old) ?? "Unset") + " → " + (stageNotes(next) ?? "Unset"))
          }
        }
        DisclosureGroup("Proposed set") { setList(incoming) }
      }.frame(maxWidth: .infinity, alignment: .leading)
    }
  }
  private func stageNotes(_ row: Occurrence) -> String? {
    switch role {
    case .guitar: return row.notes?.guitar?.display
    case .vocal: return row.notes?.singer?.display
    case .mixer: return nil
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
        if let notes = stageNotes(row) { Text(verbatim: notes).foregroundStyle(accent) }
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
      snapshot: Player, signed: [SignedDocument], role: Role, preview: CuePreparation? = nil,
      proposal: StudioReview? = nil, join: StudioJoin? = nil, desk: RehearsalDesk = RehearsalDesk(),
      inputs: LineCheck = LineCheck(), drill: RecoveryDrill? = nil, recorder: RecorderTrial? = nil,
      effectReview: StudioEffectReview? = nil
    ) throws {
      reviewDrill = drill
      reviewRecorder = recorder
      _joining = State(initialValue: join)
      var initial = effectReview ?? StudioEffectReview()
      if join != nil && effectReview == nil { initial.start() }
      _studioEffects = State(initialValue: initial)
      _inputs = State(initialValue: inputs)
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
      var initialDesk = desk
      initialDesk.bind(snapshot.selectedScene)
      _desk = State(initialValue: initialDesk)
    }
  #endif
  private func load() {
    inputs.invalidate()
    do {
      link = nil
      notice = nil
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
        Button("Start soundcheck") {
          inputs.invalidate()
          handle { try player?.soundcheck() }
        }
        .buttonStyle(PrimaryAction())
        if Bundle.main.url(forResource: "publisher", withExtension: "json") != nil {
          Button(contacting ? "Checking Studio…" : "Follow Studio") { reviewConnection(p) }
          Button("Open Studio export") { picking = true }
        }
      }
    case .studio:
      if let session = p.session { connectedControls(p, session) }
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
        Button("Review update") { picking = true }
        Button("End") { endConfirmation = true }.confirmationDialog(
          "End local practice?", isPresented: $endConfirmation
        ) {
          Button("End practice") {
            player?.end()
            desk.masterMuted = true
          }
        }
      }
    case .soundcheck:
      HStack {
        Button("Arm rehearsal") { handle { try player?.arm(first: cues[0], check: inputs) } }
          .buttonStyle(PrimaryAction()).disabled(!inputs.ready(for: p))
        Button("Cancel") { load() }.keyboardShortcut(.cancelAction)
        Spacer()
        Text("Verified \(p.show.rows.count) slots and \(cues.count) cues").foregroundStyle(
          .secondary)
      }
    case .armed, .live, .manual:
      if p.mode != .armed {
        HStack {
          Picker("Local song", selection: $localChoice) {
            ForEach(p.show.rows) { row in Text("\(row.chart.title) · \(row.bpm) BPM").tag(row.id) }
          }
          Button("Use locally") {
            handle {
              try player?.local(slot: localChoice)
              desk.clearPreview()
              preview = nil
            }
          }
          Spacer()
          Button("End") { endConfirmation = true }
            .confirmationDialog("End this rehearsal?", isPresented: $endConfirmation) {
              Button("End rehearsal") {
                player?.end()
                desk.clearPreview()
                desk.masterMuted = true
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
              let selected = try current.read(cues[current.nextSequence - 1])
              preview = .testing(selected, UUID())
            }
          }.disabled(p.nextSequence > cues.count || preview?.request != nil)
            .keyboardShortcut("j", modifiers: [])
          Button("Advance") {
            handle {
              guard let selected = preview, var current = player, current.nextSequence <= cues.count
              else { throw Fault.gap }
              let signed = cues[current.nextSequence - 1]
              try desk.advance(&current, signed: signed, preview: selected)
              player = current
              preview = nil
            }
          }.disabled(preview?.check == nil).buttonStyle(PrimaryAction())
            .keyboardShortcut(.return, modifiers: [])
        }
      }
    case .ended:
      Button("Prepare again") {
        desk = RehearsalDesk()
        load()
      }
    }
  }
}

extension LocalRehearsal {
  private func reviewConnection(_ base: Player) {
    guard !contacting else { return }
    contacting = true
    Task { @MainActor in
      defer { contacting = false }
      do {
        let client = try StudioLink.paired()
        let proposed = try await client.preview(from: base)
        guard player?.mode == .prepared, player?.manifest == base.manifest else { return }
        link = client
        if inputs.ready(for: proposed.review.source) { inputs.invalidate() }
        joining = proposed
        studioEffects.start()
        notice = nil
      } catch Fault.manifest {
        notice = "Publish a show in Studio first."
      } catch is URLError {
        notice = "Studio is unavailable. Open Studio on this Mac."
      } catch { notice = "Studio could not be verified. The current set is unchanged." }
    }
  }

  private func connect(_ plan: StudioJoin) {
    guard let link, !contacting, let checked = studioEffects.effects,
      checked.matches(plan.review.source)
    else { return }
    contacting = true
    Task { @MainActor in
      defer { contacting = false }
      do {
        let confirmed = try await link.current()
        try player?.join(plan, confirmed: confirmed.frame, check: inputs, effects: checked)
        studioEffects = StudioEffectReview()
        localChoice = plan.frame.slot ?? plan.review.source.show.rows[0].id
        joining = nil
        notice = nil
      } catch {
        joining = nil
        studioEffects = StudioEffectReview()
        self.link = nil
        notice = "Studio changed or went offline. Review the show again."
      }
    }
  }

  private func listen(_ client: StudioLink, id: UUID) async {
    var ticket: String?
    while !Task.isCancelled && player?.session?.id == id {
      do {
        let update = try await client.current(after: ticket)
        guard !Task.isCancelled, player?.session?.id == id else { return }
        ticket = update.ticket
        try player?.observe(update.frame)
      } catch {
        guard !Task.isCancelled, player?.session?.id == id else { return }
        if player?.session?.state == .changed { return }
        player?.holdStudio(error is URLError ? .offline : .invalid)
        ticket = nil
        try? await Task.sleep(for: .milliseconds(550))
      }
    }
  }

  private func confirmRejoin(_ current: StudioSession) {
    guard !contacting, let link else { return }
    contacting = true
    Task { @MainActor in
      defer { contacting = false }
      do {
        let confirmed = try await link.current()
        guard player?.session?.id == current.id else { return }
        try player?.rejoinStudio(reviewed: current.latest, confirmed: confirmed.frame)
        notice = nil
      } catch {
        notice = "The cue changed or Studio is unavailable. Review the current song again."
      }
    }
  }

  @ViewBuilder private func connectedControls(_ p: Player, _ session: StudioSession) -> some View {
    if session.state == .changed {
      Text("The loaded show is pinned. Leave Studio to review its replacement.")
    } else if session.state == .offline || session.state == .invalid {
      Text("Holding the current song until Studio reconnects.")
    } else if session.state == .review || session.state == .manual {
      if let index = p.show.rows.firstIndex(where: { $0.id == session.latest.slot }) {
        let row = p.show.rows[index]
        HStack {
          VStack(alignment: .leading, spacing: 5) {
            Text(
              "Studio    /    Slot \(index + 1)    /    \(row.chart.title)    /    \(row.bpm) BPM    /    Cue \(session.latest.sequence)"
            )
            if role == .mixer, let next = p.scene(for: row.id), next != desk.scene {
              let changes = desk.changes(on: next)
              Text(changes.isEmpty ? "Levels unchanged" : changes.joined(separator: "    /    "))
                .foregroundStyle(accent).fontWeight(.medium)
              if desk.pending { Text("Rejoining discards pending edits").foregroundStyle(.orange) }
            }
          }
          Spacer()
          Button("Rejoin") { confirmRejoin(session) }.buttonStyle(PrimaryAction())
        }
      } else {
        Text("Waiting for Studio to cue a song")
      }
    } else if p.active == nil {
      Text("Choose a song and advance in Studio.")
    }
    HStack {
      Picker("Local song", selection: $localChoice) {
        ForEach(Array(p.show.rows.enumerated()), id: \.element.id) { n, row in
          Text("\(n+1) · \(row.chart.title) · \(row.bpm) BPM").tag(row.id)
        }
      }
      Button("Use locally") { handle { try player?.chooseLocal(localChoice) } }
      Spacer()
      Button("Leave Studio") { endConfirmation = true }.confirmationDialog(
        "Leave Studio on this window?", isPresented: $endConfirmation
      ) {
        Button("Leave Studio") {
          player?.end()
          desk.masterMuted = true
          link = nil
          notice = nil
        }
      }
    }
  }
}

private struct MixerPanel: View {
  @Binding var desk: RehearsalDesk
  let slot: Occurrence
  let manifest: String
  let epoch: Int
  let studio: PresetSignal?
  @State var drill: RecoveryDrill?
  @State var recorder: RecorderTrial?
  @State private var problem = false
  @State private var selection = 0
  @State private var confirmation = false
  @State private var measured: Soundcheck?
  @State private var result: TestMeters?
  @State private var failed: Soundcheck?

  var request: Soundcheck { desk.request(slot, manifest: manifest, epoch: epoch, studio: studio) }
  var meters: TestMeters? { measured == request ? result : nil }
  private func level(_ sample: Float) -> String {
    sample > 0 ? String(format: "%.1f dBFS", 20 * log10(Double(sample))) : "silent"
  }
  private func bar(_ sample: Float) -> Double {
    sample > 0 ? min(1, max(0, (60 + 20 * log10(Double(sample))) / 60)) : 0
  }
  @ViewBuilder private func strip(_ i: Int) -> some View {
    let name = InputPlan.duo.lines[i].role
    let absent = meters?.absent[i] == true
    VStack(alignment: .leading, spacing: 6) {
      HStack(spacing: 16) {
        Text(name).fontWeight(.semibold).frame(width: 65, alignment: .leading)
        Text("Reverb \(request.wet[i])%").frame(width: 108, alignment: .leading)
        Slider(value: $desk.draft.level[i], in: -60...0, step: 0.5).accessibilityLabel(
          name + " level")
        Text(String(format: "%.1f dB", desk.draft.level[i])).monospacedDigit().frame(width: 80)
        Toggle(desk.draft.mute[i] ? "Muted" : "Mute", isOn: $desk.draft.mute[i]).toggleStyle(
          .button
        ).accessibilityLabel(
          name + " mute")
      }
      if let scene = desk.scene {
        let line = scene.lines[i]
        let gain = desk.saved.level[i] == line.gain ? line.gainSource : "Local"
        let mute = desk.saved.mute[i] == line.mute ? line.muteSource : "Local"
        Text("Gain · \(gain)      Mute · \(mute)").font(.system(size: 14)).foregroundStyle(.mint)
      }
      HStack(spacing: 12) {
        if absent {
          Text(name + " missing").foregroundStyle(.orange)
        } else if let meters {
          Text("Input " + level(meters.input[i]))
          ProgressView(value: bar(meters.input[i])).frame(maxWidth: 150)
            .accessibilityLabel(name + " input").accessibilityValue(level(meters.input[i]))
        }
        if let meters {
          if desk.saved.mute[i] { Text("Line muted").foregroundStyle(.orange) }
          Text("After fader " + level(meters.post[i]))
        }
        if desk.clip[i] || meters?.clip[i] == true { Text("Clip held").foregroundStyle(.orange) }
        Spacer()
        if desk.draft.mute[i] != desk.saved.mute[i] {
          Text(desk.draft.mute[i] ? "Mute pending" : "Unmute pending").foregroundStyle(.orange)
        } else if desk.draft.level[i] != desk.saved.level[i] {
          Text("Pending").foregroundStyle(.orange)
        }
      }.font(.system(size: 14).monospacedDigit()).foregroundStyle(.white.opacity(0.78)).frame(
        minHeight: 18)
    }
  }
  var body: some View {
    if let recorder {
      recorderPanel(recorder)
    } else if let drill {
      rehearsal(drill)
    } else {
      levels
      if problem { Text("Clock check unavailable").foregroundStyle(.orange) }
    }
  }
  private var levels: some View {
    VStack(alignment: .leading, spacing: 16) {
      strip(0)
      strip(1)
      Divider()
      HStack(spacing: 14) {
        Button(desk.masterMuted ? "Master muted" : "Master active") { confirmation = true }
          .confirmationDialog("Change simulated master mute?", isPresented: $confirmation) {
            Button(desk.masterMuted ? "Unmute simulation" : "Mute simulation") {
              desk.masterMuted.toggle()
            }
          }
        if let meters {
          Text("Program test peak    /    " + level(meters.program)).monospacedDigit()
          if let signal = request.signal {
            Text(signal.cue.map { "Checked cue \($0.sequence)" } ?? "Checked locally")
              .foregroundStyle(.mint)
          }
        } else if failed == request {
          Text("Offline soundcheck unavailable").foregroundStyle(.orange)
        } else {
          Text("Analyzing test signal…").foregroundStyle(.secondary)
        }
        Spacer()
        Button("Recorder test") { recorder = RecorderTrial() }.disabled(desk.pending)
        if desk.clip.contains(true) {
          Toggle(desk.clearClip ? "Clear on apply" : "Clear clip hold", isOn: $desk.clearClip)
            .toggleStyle(.button)
            .disabled(desk.draft.feed == .overload)
        }
      }
      HStack(spacing: 12) {
        Picker("Test signal", selection: $desk.draft.feed) {
          ForEach(TestFeed.allCases, id: \.self) { item in Text(item.rawValue).tag(item) }
        }.frame(maxWidth: 310)
        if desk.saved.feed != desk.draft.feed { Text("Pending").foregroundStyle(.orange) }
        Button("Recovery drill") {
          do {
            drill = try RecoveryDrill(manifest: manifest, epoch: epoch, desk: desk)
            problem = false
          } catch { problem = true }
        }.disabled(desk.pending)
        Spacer()
        if desk.scene != nil {
          Button("Recall scene") { desk.stageRecall() }.disabled(!desk.hasLocalLevels)
        }
        Button("Undo changes") { desk.undo() }.disabled(!desk.pending)
        Button("Apply levels") { desk.apply() }.buttonStyle(PrimaryAction()).disabled(!desk.pending)
      }
    }
    .task(id: request) {
      let plan = request
      if let meters {
        desk.observe(meters)
        return
      }
      failed = nil
      let work = Task.detached(priority: .utility) { try plan.render() }
      do {
        let observation = try await withTaskCancellationHandler(
          operation: { try await work.value }, onCancel: { work.cancel() })
        guard !Task.isCancelled, request == plan else { return }
        result = observation
        measured = plan
        desk.observe(observation)
      } catch { if !Task.isCancelled { failed = plan } }
    }
  }
}

extension MixerPanel {
  private func changeDrill(_ edit: (inout RecoveryDrill) throws -> Void) {
    guard var current = drill else { return }
    do {
      try edit(&current)
      drill = current
      problem = false
    } catch { problem = true }
  }
  @ViewBuilder private func rehearsal(_ model: RecoveryDrill) -> some View {
    VStack(alignment: .leading, spacing: 18) {
      HStack {
        Text("Clock recovery").font(.title2.bold())
        Text("Step by step with test tones").foregroundStyle(.secondary)
        Spacer()
        Text(model.mix.masterMuted ? "Master muted" : "Master active")
        Button("Back to levels") {
          drill = nil
          problem = false
        }
      }
      Divider()
      ForEach(model.bank.lines.indices, id: \.self) { i in
        let strip = model.mix.strips[i]
        HStack(spacing: 16) {
          Text(strip.line.label).fontWeight(.semibold).frame(width: 76, alignment: .leading)
          Text("Input " + InputPlan.duo.lines[i].source)
          switch model.bank.states[i] {
          case .held(let fault):
            Text(fault == .stale ? "Clock lost" : "Check failed").foregroundStyle(.orange)
          case .checking: Text("Checking timing")
          case .review: Text("Source verified").foregroundStyle(.mint)
          case .playing: Text(model.target == i ? "Restored" : "In sync").foregroundStyle(.mint)
          }
          if let clock = model.bank.clock(at: i) {
            Text(String(format: "%+.0f ppm", clock.estimatedPPM)).monospacedDigit()
          }
          Spacer()
          if strip.muted { Text("Line muted").foregroundStyle(.orange) }
          if strip.missing {
            Text("Held silent").foregroundStyle(.orange)
          } else {
            Text("After fader " + level(strip.postPeak)).monospacedDigit()
          }
        }
      }
      Divider()
      if problem {
        Text("Check expired. Return to levels and restart the drill.").foregroundStyle(.orange)
      } else if let i = model.target, model.bank.states[i] != .playing {
        let label = model.bank.lines[i].label
        HStack {
          if case .review(let token) = model.bank.states[i] {
            Text(
              "Confirm " + label + " on input " + InputPlan.duo.lines[i].source
                + " before fading in.")
            Spacer()
            Button("Restore " + label) { changeDrill { try $0.restore(token) } }
              .buttonStyle(PrimaryAction())
          } else {
            Text("Check the source and timing before restoring " + label + ".")
            Spacer()
            Button("Check source") { changeDrill { try $0.checkSource() } }
              .buttonStyle(PrimaryAction())
          }
        }
      } else {
        HStack {
          Picker("Interrupt", selection: $selection) {
            ForEach(model.bank.lines.indices, id: \.self) { i in
              Text(model.bank.lines[i].label).tag(i)
            }
          }.pickerStyle(.segmented).frame(maxWidth: 270)
          Spacer()
          Button("Interrupt clock") {
            changeDrill {
              try $0.interrupt(selection)
              try $0.step()  // show the silent block after the fade
            }
          }.buttonStyle(PrimaryAction())
        }
      }
    }
  }
}

extension MixerPanel {
  @ViewBuilder private func recorderPanel(_ model: RecorderTrial) -> some View {
    VStack(alignment: .leading, spacing: 15) {
      HStack {
        Text("Recorder test").font(.title2.bold())
        Text(
          model.selection == .extended
            ? "20 minutes of generated audio" : "15 seconds of generated audio"
        )
        .foregroundStyle(.secondary)
        Spacer()
        Text(desk.masterMuted ? "Master muted" : "Master active")
        Button("Back to levels") { recorder = nil }
      }
      HStack(spacing: 14) {
        ForEach(RecorderTrial.Scenario.allCases, id: \.self) { item in
          Button {
            recorder?.choose(item)
          } label: {
            Label(
              item.rawValue,
              systemImage: model.selection == item ? "checkmark.circle.fill" : "circle")
          }.disabled(model.run != nil)
        }
        Spacer()
        Button("Run test") { recorder?.start() }.buttonStyle(PrimaryAction())
          .disabled(!model.canRun)
      }
      Divider()
      if let option = model.selection, model.report == nil && model.run == nil {
        HStack {
          Text(String(format: "Sealed audio   %.2f MB", Double(option.audioBytes) / 1_000_000))
          Spacer()
          Text(String(format: "With reserve   %.2f MB", Double(option.required) / 1_000_000))
        }.monospacedDigit()
        HStack(spacing: 16) {
          Text("Assumed upload").foregroundStyle(.secondary)
          Picker(
            "Assumed upload", selection: Binding(get: { model.rate }, set: { recorder?.rate = $0 })
          ) {
            ForEach(RecorderTrial.Rate.allCases, id: \.self) { rate in
              Text("\(rate.rawValue) Mb/s").tag(rate)
            }
          }.pickerStyle(.segmented).frame(maxWidth: 270).labelsHidden()
          if let seconds = option.catchUpSeconds(bitsPerSecond: model.rate.rawValue * 1_000_000) {
            Text("Estimated catch-up   \(seconds / 60) min \(seconds % 60) s")
          } else {
            Text("Cannot catch up while recording").foregroundStyle(.orange)
          }
        }
        HStack {
          switch model.space {
          case .enough:
            Text("Space checked").foregroundStyle(.mint)
          case .short:
            Text("Not enough space").foregroundStyle(.orange)
          case .unknown:
            Text("Free space unavailable").foregroundStyle(.orange)
          case nil:
            ProgressView("Checking space")
          }
          Spacer()
          if model.space != nil && !model.canRun {
            Button("Check again") { recorder?.choose(option) }
          } else if option == .full {
            Text("Only 5 seconds fit. Expect a gap.").foregroundStyle(.orange)
          } else {
            Text("Local test only. Nothing uploads.").foregroundStyle(.secondary)
          }
        }
      }
      if let report = model.report {
        let labels = ["During outage", "Reconnected", "Final check"]
        Grid(alignment: .leading, horizontalSpacing: 42, verticalSpacing: 9) {
          GridRow {
            Text("Buffer")
            Text("Queued")
            Text("Free")
            Text("Confirmed")
            Text("Space")
          }.foregroundStyle(.secondary)
          ForEach(report.readings.indices, id: \.self) { i in
            let reading = report.readings[i]
            GridRow {
              Text(labels[i])
              Text("\(reading.pending) s")
              Text("\(reading.free) s")
              Text("\(reading.confirmed) s")
              Text(reading.watermark.rawValue)
                .foregroundStyle(reading.watermark == .ready ? Color.mint : Color.orange)
            }
          }
        }.monospacedDigit()
        HStack {
          if report.complete {
            Text("Archive complete").foregroundStyle(.mint)
          } else {
            ForEach(report.readings.last?.gaps ?? [], id: \.self) { gap in
              Text("Missing \(gap.lowerBound) to \(gap.upperBound) seconds").foregroundStyle(
                .orange)
            }
          }
          Spacer()
          Text("\(report.validSeconds) seconds verified")
          Text("Peak " + level(report.peak)).foregroundStyle(.secondary)
        }
      } else if model.failed && model.space == .enough {
        Text("Could not verify the recording. Run the test again.").foregroundStyle(.orange)
      } else if model.run != nil {
        ProgressView("Checking local recording")
      } else if model.selection == nil {
        Text("Choose a test. The temporary recording stays on this device.")
          .foregroundStyle(.secondary)
      }
    }
    .task(id: model.probe) {
      guard let id = model.probe, let scenario = model.selection else { return }
      let result = await Task.detached(priority: .utility) {
        RecorderTrial.inspect(scenario.required)
      }.value
      guard !Task.isCancelled else { return }
      recorder?.inspected(result, id: id)
    }
    .task(id: model.run) {
      guard let id = model.run, let scenario = model.selection else { return }
      let plan = request
      let job = Task.detached(priority: .utility) { try RecorderTrial.measure(scenario, plan) }
      let result = await withTaskCancellationHandler(
        operation: { await job.result }, onCancel: { job.cancel() })
      guard !Task.isCancelled else { return }
      switch result {
      case .success(let report): recorder?.finish(report, id: id)
      case .failure(let error):
        recorder?.finish(nil, id: id, problem: error as? RecorderTrial.Space)
      }
    }
  }
}

private struct ChordWord: View {
  let text, leading: String
  let chord: String?
  let accent: Color
  var large = false

  var body: some View {
    HStack(alignment: .bottom, spacing: 0) {
      if !leading.isEmpty { Text(verbatim: leading) }
      VStack(alignment: .leading, spacing: 0) {
        if let chord {
          Text(verbatim: chord).font(large ? .title.bold() : .title2.bold()).foregroundStyle(accent)
        }
        Text(verbatim: String(text.dropFirst(leading.count)))
      }
    }.fixedSize()
  }
}

private struct SectionScore: View {
  let visits: [ScoreVisit]
  let accent: Color

  var body: some View {
    ScrollView([.horizontal, .vertical]) {
      VStack(alignment: .leading, spacing: 8) {
        ForEach(visits) { visit in
          VStack(alignment: .leading, spacing: 2) {
            Text(verbatim: visit.title).font(.title3.bold()).foregroundStyle(accent)
            ForEach(visit.rows) { row in
              if row.cue {
                Text(verbatim: row.text).font(.title2)
              } else if row.pieces.contains(where: { $0.chord != nil }) {
                HStack(alignment: .bottom, spacing: 0) {
                  Text(verbatim: row.prefix)
                  ForEach(row.pieces) { piece in
                    ChordWord(text: piece.text, leading: piece.leading, chord: piece.chord, accent: accent)
                  }
                }
              } else {
                Text(verbatim: row.text)
              }
            }
          }
        }
      }.font(.system(size: 30, weight: .medium)).fixedSize().padding(.vertical, 3)
    }.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
  }
}
