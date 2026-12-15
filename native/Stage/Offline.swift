import AVFAudio
import Foundation

// An isolated impulse test. Never request a microphone, start a live route, or write to a speaker.
struct Impulse: Sendable {
  let peak: Float
  let tail: Double
  let frames: Int
  let mono: [Float]

  static func render(wet: Int) throws -> Impulse {
    guard (0...100).contains(wet),
      let format = AVAudioFormat(standardFormatWithSampleRate: 48000, channels: 2),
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
    let effect = AVAudioUnitReverb()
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
    effect.loadFactoryPreset(.mediumHall)
    effect.wetDryMix = Float(wet)
    source.scheduleBuffer(pulse, completionHandler: nil)
    engine.prepare()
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
          if ch == 0 { mono[count + i] = x }
          peak = max(peak, abs(x))
          if count + i >= 2400 { energy += Double(x) * Double(x) }
        }
      }
      count += Int(frames)
    }
    return Impulse(peak: peak, tail: energy, frames: count, mono: mono)
  }
}
