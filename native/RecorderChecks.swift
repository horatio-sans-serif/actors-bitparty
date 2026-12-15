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
}
