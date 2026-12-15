import Foundation

// Offline timing model. A trusted synthetic calibration marker links the
// first source sample of a packet to a fractional mixer frame. Arrival times
// are never used as calibration. No hardware synchronization is assumed.
struct ClockedLine {
  struct Marker {
    let source: Int
    let reference: Double
  }

  private let codec: MediaFixture
  private let fixedDelay: Double
  private var anchor: Marker?
  private(set) var markerCount = 0
  private var ratio = 1.0
  private var ring = [Float](repeating: 0, count: 8 * MediaFixture.frames)
  private(set) var written = 0
  private(set) var position = 0.0
  private(set) var outputFrames = 0
  private(set) var held = false
  private(set) var appliedPPM = 0.0

  var estimatedPPM: Double { (ratio - 1) * 1_000_000 }
  var buffered: Int { written - Int(position) }

  init(_ codec: MediaFixture, fixedDelay: Double) throws {
    guard codec.line.channels == 1, (0...48).contains(fixedDelay) else { throw Fault.payload }
    self.codec = codec
    self.fixedDelay = fixedDelay
  }

  private mutating func stop(_ error: Fault) throws -> Never {
    held = true
    throw error
  }

  // Call on ordered input outside render. Authentication failure can be
  // retried until the playout deadline, but a skipped block breaks continuity.
  mutating func append(_ packet: Data, index: UInt32, marker: Double?) throws {
    guard !held else { throw Fault.stale }
    let n = MediaFixture.frames
    let samples = try codec.unpack(packet, index: index)
    let first = Int(index) * n
    guard first >= written else { throw Fault.stale }
    guard first == written else { try stop(.gap) }
    guard buffered + n <= ring.count else { try stop(.budget) }
    // Expire the prior calibration before accepting a replacement. Otherwise
    // a late marker can hide a gap and re-enable an unqualified source.
    if let anchor, first - anchor.source > MediaFixture.rate { try stop(.stale) }
    if let marker {
      let tick = marker - fixedDelay
      guard tick.isFinite else { try stop(.payload) }
      if let anchor {
        let delta = tick - anchor.reference
        guard delta > 0 else { try stop(.stale) }
        let rate = Double(first - anchor.source) / delta
        guard (0.9997...1.0003).contains(rate) else { try stop(.budget) }
        ratio = rate
      } else {
        guard first == 0, abs(tick) <= 0.5 else { try stop(.identity) }
      }
      anchor = Marker(source: first, reference: tick)
      markerCount += 1
    }
    guard anchor != nil else { try stop(.stale) }
    for i in samples.indices {
      ring[(written + i) % ring.count] = Float(samples[i]) / 8_388_608
    }
    written += n
  }

  // This fixture uses linear interpolation on a low-frequency pilot only.
  // Trim residual phase over half a second and limit total rate adjustment.
  mutating func take(into samples: inout [Float]) throws {
    let n = MediaFixture.frames
    guard samples.count == n else { throw Fault.payload }
    guard !held, let anchor else { throw Fault.stale }
    let expected = Double(anchor.source) + (Double(outputFrames) - anchor.reference) * ratio
    let error = expected - position
    guard abs(error) <= 8 else { try stop(.stale) }
    let step = min(1.0005, max(0.9995, ratio + error / 24_000))
    guard Int(position + step * Double(n - 1)) + 1 < written else { try stop(.gap) }
    appliedPPM = (step - 1) * 1_000_000
    for frame in samples.indices {
      let point = position + step * Double(frame)
      let base = Int(point)
      let frac = Float(point - Double(base))
      let a = ring[base % ring.count]
      let b = ring[(base + 1) % ring.count]
      samples[frame] = a + (b - a) * frac
    }
    position += step * Double(n)
    outputFrames += n
  }
}
