import AppKit
import SwiftUI
import Vision

@main enum MacEntry {
  @MainActor static func main() {
    if CommandLine.arguments.count == 3 && CommandLine.arguments[1] == "--review" {
      do {
        try self.render(into: URL(fileURLWithPath: CommandLine.arguments[2], isDirectory: true))
      } catch {
        print("Review failed", error)
        exit(1)
      }
    } else {
      RehearsalApp.main()
    }
  }

  @MainActor static func render(into dir: URL) throws {
    let app = NSApplication.shared
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: false)
    app.setActivationPolicy(.prohibited)
    app.appearance = NSAppearance(named: .aqua)
    app.finishLaunching()
    var (player, records) = try LocalRehearsal.loadResources()
    guard records.count == 100, player.show.rows.map(\.bpm) == [104, 92, 96] else {
      throw Fault.payload
    }
    let size = NSRect(x: 0, y: 0, width: 960, height: 740)
    let window = NSWindow(
      contentRect: size, styleMask: [.borderless], backing: .buffered, defer: false)
    window.backgroundColor = .white
    window.isReleasedWhenClosed = false
    defer { window.close() }
    func capture(_ name: String, _ role: Role, preview: Cue? = nil) throws {
      let screen = try LocalRehearsal(
        snapshot: player, signed: records, role: role, preview: preview)
      let view = NSHostingView(rootView: screen)
      view.frame = size
      window.contentView = view
      view.layoutSubtreeIfNeeded()
      window.displayIfNeeded()
      RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.20))
      view.layoutSubtreeIfNeeded()
      guard let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds) else {
        throw Fault.payload
      }
      view.cacheDisplay(in: view.bounds, to: rep)
      guard let png = rep.representation(using: .png, properties: [:]) else { throw Fault.payload }
      try png.write(to: dir.appendingPathComponent(name + ".png"))
      guard let cg = rep.cgImage else { throw Fault.payload }
      let read = VNRecognizeTextRequest()
      read.recognitionLevel = .accurate
      read.recognitionLanguages = ["en-US"]
      read.usesLanguageCorrection = false
      try VNImageRequestHandler(cgImage: cg, options: [:]).perform([read])
      let seen = read.results?.compactMap { $0.topCandidates(1).first?.string } ?? []
      try seen.joined(separator: "\n").write(
        to: dir.appendingPathComponent(name + ".txt"), atomically: true, encoding: .utf8)
      print(
        [
          name, role.rawValue, player.mode.rawValue, String(player.active?.bpm ?? 0),
          String(rep.pixelsWide), String(rep.pixelsHigh),
        ].joined(separator: "|"))
    }
    try capture("01-start", .guitar)
    try player.soundcheck()
    try player.arm(first: records[0])
    try player.accept(records[0])
    try player.accept(records[1])
    try capture("02-guitar", .guitar, preview: player.read(records[2]))
    try capture("03-vocal", .vocal)
    try capture("04-mixer", .mixer)
    try player.local(slot: player.show.rows[0].id)
    try player.review(snapshot: records[5])
    try capture("05-rejoin", .guitar)
  }
}
