import CoreML
import Vision

// Offscreen reviews only. Avoid initializing a separate neural engine program
// on each cold launch. Keep the same language and accuracy in both test apps.
func reviewText(_ image: CGImage) throws -> [String] {
  let read = VNRecognizeTextRequest()
  read.recognitionLevel = .accurate
  read.recognitionLanguages = ["en-US"]
  read.usesLanguageCorrection = false
  for (stage, devices) in try read.supportedComputeStageDevices {
    let cpu = devices.first { device in
      if case .cpu = device { return true }
      return false
    }
    guard let cpu else { throw Fault.budget }
    read.setComputeDevice(cpu, for: stage)
  }
  try VNImageRequestHandler(cgImage: image, options: [:]).perform([read])
  return read.results?.compactMap { $0.topCandidates(1).first?.string } ?? []
}
