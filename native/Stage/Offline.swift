import AVFAudio
import AudioToolbox
import Foundation

extension AVAudioUnitReverb {
  fileprivate func inspectUnit<T>(_ action: (AUAudioUnit) -> T) -> T {
    if #available(macOS 27, iOS 27, *) {
      return withAUAudioUnit { action($0) }
    } else {
      return action(auAudioUnit)
    }
  }
}

// The signed show selects the wet value. Only the rehearsal's built-in
// medium hall may supply the rest of the state. Never load arbitrary units.
struct HallPreset: Codable {
  struct Component: Codable, Equatable {
    var type, subtype, manufacturer, version: UInt32
    init(_ unit: AVAudioUnitReverb) {
      let (id, revision) = unit.inspectUnit { ($0.componentDescription, $0.componentVersion) }
      type = id.componentType
      subtype = id.componentSubType
      manufacturer = id.componentManufacturer
      version = revision
    }
  }

  static let limit = 65_536
  var component: Component
  var label: String
  var wet: Int
  var rate: Int
  var channels: Int
  var state: Data
  var digest: String

  static func reference(_ wet: Int) throws -> AVAudioUnitReverb {
    guard (0...100).contains(wet) else { throw Fault.payload }
    let effect = AVAudioUnitReverb()
    effect.loadFactoryPreset(.mediumHall)
    effect.wetDryMix = Float(wet)
    return effect
  }

  init(wet: Int) throws {
    let effect = try Self.reference(wet)
    guard let values = effect.inspectUnit({ $0.fullState }) else { throw Fault.payload }
    let blob = try PropertyListSerialization.data(
      fromPropertyList: values, format: .binary, options: 0)
    guard !blob.isEmpty, blob.count <= Self.limit else { throw Fault.budget }
    component = Component(effect)
    label = "Medium Hall"
    self.wet = wet
    rate = MediaFixture.rate
    channels = 2
    state = blob
    digest = checksum(blob)
  }

  func restore(expected: Int) throws -> AVAudioUnitReverb {
    guard label == "Medium Hall", wet == expected, rate == MediaFixture.rate, channels == 2
    else { throw Fault.identity }
    guard !state.isEmpty, state.count <= Self.limit else { throw Fault.budget }
    guard checksum(state) == digest else { throw Fault.checksum }
    let approved = try Self.reference(expected)
    // Property list key ordering can vary across instances. Check the actual
    // values against the trusted preset before passing anything to the unit.
    var format = PropertyListSerialization.PropertyListFormat.binary
    guard Component(approved) == component, let reference = approved.inspectUnit({ $0.fullState }),
      let saved = try PropertyListSerialization.propertyList(
        from: state, options: [], format: &format) as? [String: Any],
      format == .binary, NSDictionary(dictionary: reference).isEqual(to: saved)
    else { throw Fault.identity }
    let fresh = AVAudioUnitReverb()
    guard Component(fresh) == component else { throw Fault.identity }
    let applied = fresh.inspectUnit {
      $0.fullState = saved
      return $0.fullState
    }
    guard fresh.wetDryMix == Float(expected), let readback = applied,
      NSDictionary(dictionary: reference).isEqual(to: readback)
    else { throw Fault.payload }
    return fresh
  }

  static func validateDelay(_ seconds: Double) throws -> Int {
    let frames = seconds * Double(MediaFixture.rate)
    guard frames.isFinite, frames >= 0, frames <= Double(MediaFixture.frames) else {
      throw Fault.budget
    }
    return Int(ceil(frames))
  }
}

// An isolated impulse test. Never request a microphone, start a live route, or write to a speaker.
struct Impulse: Sendable {
  let peak: Float
  let tail: Double
  let frames: Int
  let mono: [Float]

  let right: [Float]
  let delayFrames: Int

  static func render(wet: Int, saved: HallPreset? = nil) throws -> Impulse {
    let preset = try saved ?? HallPreset(wet: wet)
    return try measure(preset.restore(expected: wet))
  }

  static func measure(_ effect: AVAudioUnitReverb) throws -> Impulse {
    guard let format = AVAudioFormat(standardFormatWithSampleRate: 48000, channels: 2),
      let pulse = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 48000),
      let block = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 512),
      let samples = pulse.floatChannelData
    else { throw Fault.payload }
    pulse.frameLength = 48000
    for channel in 0..<2 {
      samples[channel].update(repeating: 0, count: 48000)
      samples[channel][0] = 0.25
    }
    let engine = AVAudioEngine()
    let source = AVAudioPlayerNode()
    engine.attach(source)
    engine.attach(effect)
    if #available(macOS 27.0, iOS 27.0, *) {
      try engine.connectNode(source, to: effect, format: format)
      try engine.connectNode(effect, to: engine.mainMixerNode, format: format)
    } else {
      engine.connect(source, to: effect, format: format)
      engine.connect(effect, to: engine.mainMixerNode, format: format)
    }
    try engine.enableManualRenderingMode(.offline, format: format, maximumFrameCount: 512)
    source.scheduleBuffer(pulse, completionHandler: nil)
    engine.prepare()
    for bus in [effect.inputFormat(forBus: 0), effect.outputFormat(forBus: 0)] {
      guard bus.channelCount == 2, bus.sampleRate == 48000 else { throw Fault.payload }
    }
    let delayFrames = try HallPreset.validateDelay(effect.inspectUnit { $0.latency })
    try engine.start()
    defer {
      source.stop()
      engine.stop()
      engine.disableManualRenderingMode()
    }
    if #available(macOS 27.0, iOS 27.0, *) { try source.playAudio() } else { source.play() }
    var peak: Float = 0
    var energy: Double = 0
    var mono = [Float](repeating: 0, count: 48000)
    var right = mono
    var count = 0
    while count < 48000 {
      let frames = AVAudioFrameCount(min(512, 48000 - count))
      guard try engine.renderOffline(frames, to: block) == .success,
        block.frameLength == frames, let samples = block.floatChannelData
      else { throw Fault.payload }
      for ch in 0..<2 {
        for i in 0..<Int(frames) {
          let x = samples[ch][i]
          guard x.isFinite else { throw Fault.payload }
          if ch == 0 { mono[count + i] = x } else { right[count + i] = x }
          peak = max(peak, abs(x))
          if count + i >= 2400 { energy += Double(x) * Double(x) }
        }
      }
      count += Int(frames)
    }
    return Impulse(
      peak: peak, tail: energy, frames: count, mono: mono, right: right, delayFrames: delayFrames)
  }
}
