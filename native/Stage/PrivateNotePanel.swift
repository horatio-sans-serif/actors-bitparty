import SwiftUI

struct PlayerNoteView: View {
  let letter: PlayerLetter

  var body: some View {
    VStack(alignment: .leading, spacing: 18) {
      Label("Private note", systemImage: "lock.fill").font(.headline).foregroundStyle(.mint)
      Text("\(letter.address.occurrence) / \(letter.address.title)").font(.largeTitle.bold())
      HStack {
        Text(letter.address.role)
        Spacer()
        Text(letter.offline ? "Offline copy" : "Studio")
      }.foregroundStyle(.secondary)
      Divider()
      Text(verbatim: letter.line ?? "No private note for this occurrence.")
        .font(.title2.weight(.medium)).fixedSize(horizontal: false, vertical: true)
        .privacySensitive()
      if letter.offline { Text("Reconnect to check for changes.").foregroundStyle(.orange) }
      HStack {
        Text("Approval ends")
        Text(letter.expiry, style: .time)
      }.font(.callout).foregroundStyle(.secondary)
    }.frame(maxWidth: .infinity, alignment: .leading)
  }
}

struct PublicCodeView: View {
  let pairing: PairingCode
  let role: String
  var body: some View {
    VStack(alignment: .leading, spacing: 16) {
      Label("Pair \(role) with Studio", systemImage: "person.badge.key.fill").font(.title2.bold())
      Text("Compare this fingerprint with the operator.")
      Text(verbatim: pairing.fingerprint).font(.system(.headline, design: .monospaced))
        .foregroundStyle(.mint)
      Divider()
      Text("Share this public player code with the operator.")
      Text(verbatim: pairing.code).font(.system(.caption, design: .monospaced)).lineLimit(2)
        .truncationMode(.middle)
      Button("Copy public code") {
        #if os(macOS)
          NSPasteboard.general.clearContents()
          NSPasteboard.general.setString(pairing.code, forType: .string)
        #else
          UIPasteboard.general.setItems(
            [["public.utf8-plain-text": pairing.code]], options: [.localOnly: true])
        #endif
      }
    }.frame(maxWidth: .infinity, alignment: .leading)
  }
}

struct PrivateNotePanel: View {
  let address: NoteAddress
  @Environment(\.dismiss) private var dismiss
  @Environment(\.scenePhase) private var phase
  @State private var exists: Bool?
  @State private var generated = ""
  @State private var code = ""
  @State private var pairing: PairingCode?
  @State private var letter: PlayerLetter?
  @State private var problem: String?
  @State private var action: Action?
  private enum Action { case create, pairing, refresh, offline }
  var body: some View {
    VStack(alignment: .leading, spacing: 22) {
      ScrollView {
        VStack(alignment: .leading, spacing: 18) {
          if let letter {
            PlayerNoteView(letter: letter)
          } else if let pairing {
            PublicCodeView(pairing: pairing, role: address.role)
          } else if let exists {
            Label("Private notes  /  \(address.role)", systemImage: "lock.fill").font(
              .title2.bold())
            Text("\(address.occurrence) / \(address.title)").foregroundStyle(.mint)
            if exists {
              SecureField("Player unlock code", text: $code).textFieldStyle(.roundedBorder)
              HStack {
                Button("Read from Studio") { action = .refresh }
                Button("Open offline copy") { action = .offline }
                Button("Pairing code") { action = .pairing }
              }.disabled(code.isEmpty)
            } else if generated.isEmpty {
              Text("Create a separate encrypted player profile for this role on this device.")
              Button("Review new profile") { generated = PrivateNotes.newCode() }
            } else {
              Text(
                "Keep this unlock code in your password manager. Only your public pairing code goes to the operator."
              )
              Text(verbatim: generated).font(.system(.body, design: .monospaced)).textSelection(
                .enabled
              ).privacySensitive()
              SecureField("Confirm your unlock code", text: $code).textFieldStyle(.roundedBorder)
              Button("Create profile") { action = .create }.disabled(code != generated)
            }
          }
          if let problem { Text(problem).foregroundStyle(.orange) }
          if action != nil { ProgressView("Checking profile") }
        }.frame(maxWidth: .infinity, alignment: .leading).disabled(action != nil)
      }
      Divider()
      Button("Close") { close() }.keyboardShortcut(.cancelAction)
    }
    .padding(28).tint(.mint).preferredColorScheme(.dark)
    #if os(macOS)
      .frame(width: 560, height: 444)
    #endif
    .task {
      do { exists = try await PrivateNotes.shared.exists(address) } catch {
        problem = "The local profile is unavailable."
      }
    }
    .task(id: action) {
      guard let requested = action else { return }
      problem = nil
      defer {
        code = ""
        action = nil
      }
      do {
        let store = PrivateNotes.shared
        switch requested {
        case .create, .pairing:
          let result = try await store.pair(address, code: code, create: requested == .create)
          try Task.checkCancellation()
          generated = ""
          pairing = result
        case .refresh, .offline:
          let result: PlayerLetter
          if requested == .refresh {
            result = try await store.fetch(address, code: code, link: StudioLink.paired())
          } else {
            result = try await store.offline(address, code: code)
          }
          try Task.checkCancellation()
          guard result.expiry > Date(), result.address == address else { throw Fault.stale }
          letter = result
        }
      } catch is URLError {
        problem = "Studio is offline. Enter your code again to open a saved copy."
      } catch {
        problem = "Cannot open this profile or note. Check the code, approval and current show."
      }
    }
    .task(id: letter?.expiry) {
      guard let limit = letter?.expiry else { return }
      try? await Task.sleep(for: .seconds(max(0, limit.timeIntervalSinceNow)))
      if !Task.isCancelled { close() }
    }
    .onChange(of: phase) { _, new in
      if new == .background || (letter != nil && new != .active) { close() }
    }
    .onDisappear { clear() }
  }
  private func clear() {
    letter = nil
    pairing = nil
    action = nil
    code = ""
    generated = ""
  }
  private func close() {
    clear()
    dismiss()
  }
}
