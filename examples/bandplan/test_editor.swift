// Runs the real editor in an isolated macOS WebKit view.
import AppKit
import WebKit

@main struct EditorCheck {
    @MainActor static func main() async {
        do { try await verify() }
        catch { print("WebKit failed: \(error)"); exit(1) }
    }

    @MainActor static func verify() async throws {
        _ = NSApplication.shared
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        let view = WKWebView(frame: NSRect(x: 0, y: 0, width: 1080, height: 850), configuration: config)
        let address = URL(string: CommandLine.arguments[1])!
        let shared = URL(fileURLWithPath: CommandLine.arguments[2])
        func js(_ script: String) async throws -> String {
            let result = try await view.evaluateJavaScript(script)
            return result as? String ?? ""
        }
        func expect(_ expression: String) async throws {
            for _ in 0..<150 {
                if (try? await js("String(Boolean(\(expression)))")) == "true" { return }
                try await Task.sleep(for: .milliseconds(100))
            }
            let body = try await js("document.body.innerText")
            throw NSError(domain: "EditorCheck", code: 1, userInfo: [NSLocalizedDescriptionKey:"\(expression) — \(body)"])
        }
        view.load(URLRequest(url: address))
        try await expect("document.querySelector('.next .tempo')?.textContent === '96 BPM' && document.querySelector('#advance').disabled")
        let current = try await js("document.querySelector('.current').innerText")
        let chart = try await js("document.querySelector('.next p').textContent")
        _ = try await js("document.querySelector('#preview').click(); document.querySelector('#bpm').value='92'; document.querySelector('#save').click(); 'ok'")
        try await expect("document.querySelector('#trace').innerText.includes('Pending delivery') && document.querySelector('.next .tempo').innerText === '92 BPM'")
        func checkPins() async throws {
            let text = try await js("document.querySelector('.current').innerText")
            let pin = try await js("document.querySelector('.next p').textContent")
            guard text == current && pin == chart else { throw NSError(domain:"Current or pinned chart changed",code:2) }
        }
        try await checkPins()
        try Data().write(to: shared.appendingPathComponent("edited"))
        for _ in 0..<200 {
            if FileManager.default.fileExists(atPath: shared.appendingPathComponent("restarted").path) { break }
            try await Task.sleep(for: .milliseconds(100))
        }
        view.reload()
        try await expect("document.querySelector('#trace').innerText.includes('Duplicate skipped') && document.querySelector('.next .tempo').innerText === '92 BPM'")
        try await checkPins()
        _ = try await js("document.querySelector('#advance').click(); 'ok'")
        try await expect("document.querySelector('#status').innerText.includes('rejected')")
        try await checkPins()
        _ = try await js("document.querySelector('#preview').click(); document.querySelector('#advance').click(); 'ok'")
        try await expect("document.querySelector('#status').innerText.includes('Advanced') && document.querySelector('.current .tempo').innerText === '92 BPM'")
        print("WebKit passed: edit, pinned chart, restart, stale and valid Advance.")
    }
}
