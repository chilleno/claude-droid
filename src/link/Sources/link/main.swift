import AppKit
import AppCore
import Foundation

// Droid Link starts here.

/// Where the settings, the pairing and the log live (shared with `claude-relay`).
let dataHome = prepareDataHome()

/// A droid server may be running on this computer: Droid Link before 0.15 added a plugin
/// that was the whole toolkit, and that plugin started one at the first Claude session.
/// This computer has no droid. It is told to stop, and that is said in the log. Nothing
/// here starts one again: the plugin this app adds now cannot.
func stopALeftoverDroidServer() {
    func ask(_ path: String) -> String? {
        guard let url = URL(string: "http://127.0.0.1:8377" + path) else { return nil }
        var request = URLRequest(url: url); request.timeoutInterval = 1
        var answer: String?
        let done = DispatchSemaphore(value: 0)
        URLSession.shared.dataTask(with: request) { data, _, _ in
            answer = data.flatMap { String(data: $0, encoding: .utf8) }
            done.signal()
        }.resume()
        _ = done.wait(timeout: .now() + 2)
        return answer
    }
    guard let status = ask("/status"), status.contains("\"ok\":true") else { return }
    _ = ask("/shutdown")
    print("LINK: a droid server was running on this computer (started by the plugin of an older Droid Link); it was told to stop")
}

try? FileManager.default.createDirectory(atPath: dataHome, withIntermediateDirectories: true)
// For the checks: the window with made-up contents, drawn into a file. Nothing is shown.
if let at = CommandLine.arguments.firstIndex(of: "--picture"), CommandLine.arguments.count > at + 1 {
    let file = CommandLine.arguments[at + 1]
    exit(MainActor.assumeIsolated { Pictures.draw(to: file) } ? 0 : 1)
}
// For the checks: hand on, as the app does, without a window, a menu or a question; say on
// standard output how things stand, until stopped.
if CommandLine.arguments.contains("--headless") {
    setvbuf(stdout, nil, _IOLBF, 0)
    try? "\(getpid())\n".write(toFile: dataHome + "/link.pid", atomically: true, encoding: .utf8)
    signal(SIGTERM) { _ in try? FileManager.default.removeItem(atPath: dataHome + "/link.pid"); exit(0) }
    let node = Forwarding()
    node.start()
    var said = ""
    while true {
        let status = node.status()
        let line = "TO \(status.receiver ?? "nobody") \(status.reachable.map { $0 ? "reachable" : "unreachable" } ?? "?") | \(status.last)"
        if line != said { said = line; print(line) }
        usleep(200_000)
    }
}
freopen(dataHome + "/link.log", "w", stdout)
freopen(dataHome + "/link.log", "a", stderr)
setvbuf(stdout, nil, _IONBF, 0)
let app = NSApplication.shared
app.setActivationPolicy(.accessory)
// Droid Ears answers on this computer itself: two apps reading the same questions would
// take each other's. Droid Link is for the computers without it.
let earsPid = Int32(((try? String(contentsOfFile: dataHome + "/ears.pid", encoding: .utf8)) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)) ?? 0
if earsPid > 1, kill(earsPid, 0) == 0 {
    let alert = NSAlert()
    alert.messageText = "Droid Ears is running on this computer"
    alert.informativeText = "Droid Link is for computers without Droid Ears: it sends their questions to the Mac where you answer. Here, Droid Ears answers them itself. Quit Droid Ears first if this computer should send its questions on."
    NSApp.activate(ignoringOtherApps: true)
    alert.runModal()
    exit(0)
}
try? "\(getpid())\n".write(toFile: dataHome + "/link.pid", atomically: true, encoding: .utf8)
signal(SIGTERM) { _ in try? FileManager.default.removeItem(atPath: dataHome + "/link.pid"); exit(0) }
DispatchQueue.global().async { stopALeftoverDroidServer() }
let link = DroidLink()
link.start()
withExtendedLifetime(link) { app.run() }
exit(0)
