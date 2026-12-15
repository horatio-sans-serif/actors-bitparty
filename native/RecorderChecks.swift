import CryptoKit
import Foundation

func checkRecorderTrial(_ bundle: SignedDocument, trust: Data) throws {
  let show = try bundle.verified(trust: trust)
  let slot = show.rows[1]
  var desk = RehearsalDesk()
  desk.draft.level = [-6, -15]
  desk.draft.mute[1] = true
  desk.apply()
  var prior = TestMeters()
  prior.clip[1] = true
  desk.observe(prior)
  let saved = desk.saved
  let quiet = desk.request(slot, manifest: bundle.manifest, epoch: show.epoch)
  var trial = RecorderTrial()
  trial.start()
  try check(trial.run == nil)
  trial.choose(.outage)
  guard let probe = trial.probe else { throw Fault.sequence }
  trial.start()
  try check(trial.run == nil && !trial.canRun)
  trial.inspected(.enough, id: probe)
  try check(trial.run == nil && trial.report == nil)
  trial.start()
  guard let id = trial.run else { throw Fault.sequence }
  trial.start()
  try check(trial.run == id)
  let complete = try RecorderTrial.measure(.outage, quiet)
  trial.finish(complete, id: UUID())
  try check(trial.report == nil && trial.run == id)
  trial.finish(complete, id: id)
  try check(trial.report?.complete == true && trial.run == nil)
  try check(complete.readings.map(\.pending) == [10, 10, 0])
  try check(complete.readings.map(\.free) == [5, 5, 15])
  try check(complete.readings.map(\.confirmed) == [0, 5, 15])
  try check(complete.readings.allSatisfy { $0.gaps.isEmpty })
  try check(complete.validSeconds == 15 && complete.peak == 0 && desk.masterMuted)
  trial.choose(.full)
  guard let shortProbe = trial.probe else { throw Fault.sequence }
  trial.inspected(.enough, id: shortProbe)
  try check(trial.report == nil)
  trial.start()
  guard let other = trial.run else { throw Fault.sequence }
  trial.finish(complete, id: id)
  try check(trial.report == nil && other != id)
  desk.masterMuted = false
  let plan = desk.request(slot, manifest: bundle.manifest, epoch: show.epoch)
  let partial = try RecorderTrial.measure(.full, plan)
  trial.finish(partial, id: other)
  try check(trial.report?.complete == false && partial.validSeconds == 10)
  try check(partial.readings.map(\.pending) == [5, 5, 0])
  try check(partial.readings.map(\.free) == [0, 0, 5])
  try check(partial.readings.map(\.confirmed) == [0, 5, 10])
  try check(partial.readings.allSatisfy { $0.gaps == [5..<10] })
  try check(partial.peak > 0 && !desk.masterMuted && desk.clip == [false, true])
  try check(
    desk.saved == saved && desk.request(slot, manifest: bundle.manifest, epoch: show.epoch) == plan)
  trial.start()
  guard let failed = trial.run else { throw Fault.sequence }
  let invalid = desk.request(slot, manifest: "invalid", epoch: show.epoch)
  let refused = try? RecorderTrial.measure(.outage, invalid)
  trial.finish(refused, id: failed)
  try check(trial.failed && trial.report == nil && trial.run == nil)
  try result(
    "recorderStart", ["lateIgnored": true, "duplicateBlocked": true, "choiceRequired": true])
  try result(
    "recorderQueue",
    [
      "queued": complete.readings.map(\.pending),
      "free": complete.readings.map(\.free), "confirmed": complete.readings.map(\.confirmed),
    ])
  try result(
    "recorderLoss",
    [
      "gapSeconds": [5, 10], "verified": partial.validSeconds,
      "confirmed": partial.readings.map(\.confirmed),
    ])
  try result(
    "recorderMaster",
    [
      "mutedPeak": complete.peak, "activePeak": partial.peak,
      "settingsRetained": true, "failedRunCleared": true,
    ])
  try checkStorage(plan, complete: complete, partial: partial)
}

private func checkStorage(
  _ plan: Soundcheck, complete: RecorderTrial.Report, partial: RecorderTrial.Report
) throws {
  let long = RecorderTrial.Scenario.extended
  let size = 1_440_028
  try check(long.required == 414_728_064 && long.spare == 69_121_344 && long.limit == 345_606_720)
  try check(complete.readings.map(\.watermark) == [.low, .low, .ready])
  try check(partial.readings.map(\.watermark) == [.full, .full, .ready])
  try check(complete.sizes == [size, size, size] && partial.sizes == [size, size])
  let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: dir) }
  let key = SymmetricKey(size: .bits256)
  var limited = try Spool(root: dir, gig: plan.manifest, key: key, limit: size * 2 - 1)
  try check(RecorderTrial.Reading(limited).free == 5)
  let segment = Data(repeating: 0, count: Spool.bytes)
  try limited.append(segment, sequence: 0)
  try check(RecorderTrial.Reading(limited).free == 0)
  try reject { try limited.append(segment, sequence: 1) }
  try check(limited.entries.last?.gap == "spool capacity")
  let smaller = try Spool(root: dir, gig: plan.manifest, key: key, limit: 1)
  try check(RecorderTrial.Reading(smaller).free == 0 && smaller.pendingBytes == size)

  let target = long.required
  func sample(_ first: Int?, _ next: Int?) throws -> RecorderTrial.Space {
    var inputs = [first, next]
    let space = RecorderTrial.inspect(target) { inputs.removeFirst() }
    try check(inputs.isEmpty)
    return space
  }
  try check(try sample(target, target) == .enough)
  try check(try sample(target - 1, target + 1) == .short)
  try check(try sample(target + 1, target - 1) == .short)
  try check(try sample(nil, target) == .unknown)
  try check(try sample(target, -1) == .unknown)
  var state = RecorderTrial()
  state.choose(.outage)
  guard let stale = state.probe else { throw Fault.sequence }
  state.choose(.extended)
  guard let current = state.probe else { throw Fault.sequence }
  state.inspected(.enough, id: stale)
  state.start()
  try check(state.run == nil && state.probe == current)
  state.inspected(.short, id: current)
  state.start()
  try check(state.run == nil && !state.canRun)
  state.choose(.extended)
  guard let retry = state.probe else { throw Fault.sequence }
  state.inspected(.enough, id: retry)
  state.start()
  guard let run = state.run else { throw Fault.sequence }
  for count in [0, 4] {
    var calls = 0
    do {
      _ = try RecorderTrial.measure(long, plan) {
        calls += 1
        return calls <= count ? target : 0
      }
      throw Fault.identity
    } catch RecorderTrial.Space.short {
      try check(calls == count + 2)
    }
  }
  state.finish(nil, id: run, problem: .short)
  try check(!state.canRun && state.failed && state.report == nil)
  try result(
    "storageFloor",
    [
      "required": target, "spare": long.spare, "bothReadings": true, "lateIgnored": true,
      "refusedBeforeWrite": true, "refusedAfterOne": true,
    ])
  let rates = [0, 1_000_000, 2_304_044, 2_304_045, 3_000_000, 5_000_000]
  let projected = rates.map { long.catchUpSeconds(bitsPerSecond: $0) ?? -1 }
  try check(projected == [-1, -1, -1, 13_824_268_800, 3973, 1026])
  try check(long.catchUpSeconds(bitsPerSecond: Int.max) == 1)
  try result("drainEstimate", ["bitsPerSecond": rates, "seconds": projected])
  let test = try RecorderTrial.measure(long, plan)
  let total = test.sizes.reduce(0, +)
  try check(test.sizes == Array(repeating: size, count: 240) && total == 345_606_720)
  try check(test.readings.map(\.pending) == [1200, 1195, 0])
  try check(test.readings.map(\.confirmed) == [0, 5, 1200])
  try check(test.readings.map(\.free) == [0, 5, 1200])
  try check(test.readings.map(\.watermark) == [.full, .low, .ready])
  try result(
    "sealedCapacity",
    [
      "fileBytes": test.sizes, "pendingBytes": total, "partialSlots": 0,
      "watermarks": test.readings.map { $0.watermark.rawValue },
    ])
  try check(test.complete && test.validSeconds == 1200 && test.uniqueLoops == 240 && test.peak > 0)
  try check(test.readings.allSatisfy { $0.gaps.isEmpty })
  try result(
    "longRecording",
    [
      "confirmed": test.readings.map(\.confirmed), "queued": test.readings.map(\.pending),
      "distinctSegments": test.uniqueLoops, "frames": test.validSeconds * 48000,
      "gaps": 0, "peak": test.peak,
    ])
}
