import Foundation

// The Mac app itself is the muted mixer. Its two one-shot child processes
// receive only generated-input requests on private pipes. No audio route or
// listening socket is opened. No request, key or packet is written to disk.
enum MacSenders {
  static let limit = 2048

  static func read<T: Decodable>(_ handle: FileHandle) throws -> T {
    var data = Data()
    while let part = try handle.read(upToCount: limit + 1 - data.count), !part.isEmpty {
      data.append(part)
      guard data.count <= limit else { throw Fault.budget }
    }
    return try JSONDecoder().decode(T.self, from: data)
  }

  // Called before AppKit starts. Reject a request routed to the wrong child.
  static func send(_ source: String) throws {
    let request: LineCheck.Request = try read(.standardInput)
    let response = try JSONEncoder().encode(request.generate(on: source))
    guard response.count <= limit else { throw Fault.budget }
    try FileHandle.standardOutput.write(contentsOf: response)
  }

  final class Sender {
    private let source: String
    let child = Process()
    private let output = Pipe()
    private let done = DispatchSemaphore(value: 0)

    init(source: String, input: Pipe) throws {
      self.source = source
      guard let binary = Bundle.main.executableURL else { throw Fault.identity }
      child.executableURL = binary
      child.arguments = ["--line-source", source]
      child.standardInput = input
      child.standardOutput = output
      child.standardError = FileHandle.nullDevice
      child.terminationHandler = { [done] _ in done.signal() }
      try child.run()
    }

    func stop() {
      if child.isRunning { child.terminate() }
    }

    func receive(by deadline: DispatchTime) throws -> LineCheck.Reply {
      guard done.wait(timeout: deadline) == .success else {
        stop()
        throw LineCheck.Timeout(source: source)
      }
      guard child.terminationReason == .exit, child.terminationStatus == 0 else {
        throw Fault.payload
      }
      let reply: LineCheck.Reply = try MacSenders.read(output.fileHandleForReading)
      guard reply.pid == child.processIdentifier else { throw Fault.identity }
      return reply
    }
  }

  static func launch(_ request: LineCheck.Request, on source: String) throws -> Sender {
    // The bounded request fits in one empty pipe before launch. Closing the
    // writer here gives the child an unambiguous end of request.
    let input = Pipe()
    let data = try JSONEncoder().encode(request)
    guard data.count <= limit else { throw Fault.budget }
    try input.fileHandleForWriting.write(contentsOf: data)
    try input.fileHandleForWriting.close()
    return try Sender(source: source, input: input)
  }

  static func collect(_ trial: LineCheck.Trial) throws -> [LineCheck.Reply] {
    let deadline = DispatchTime.now() + .seconds(4)
    var senders = [Sender]()
    defer { for sender in senders { sender.stop() } }
    for request in trial.requests {
      try Task.checkCancellation()
      senders.append(try launch(request, on: request.route.source))
    }
    let replies = try senders.map { try $0.receive(by: deadline) }
    guard Set(replies.map(\.pid) + [ProcessInfo.processInfo.processIdentifier]).count == 3
    else { throw Fault.identity }
    return replies
  }

  static func check(_ trial: LineCheck.Trial) throws -> LineCheck.Reading {
    try trial.measure(collect(trial))
  }
}
