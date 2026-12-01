import AppKit
import DroidCore
import Foundation
import ServiceManagement

// MARK: open at login

/// Whether macOS opens Droid Ears when the user logs in. macOS keeps the answer (it is also
/// shown, and can be switched off, under System Settings > General > Login Items), so it is
/// asked each time and never copied into the settings file.
enum LoginItem {
    static var on: Bool { SMAppService.mainApp.status == .enabled }

    /// Nil when done; else why not, in words for the user.
    static func set(_ wanted: Bool) -> String? {
        do {
            if wanted { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() }
        } catch {
            if on == wanted { return nil }
            return error.localizedDescription
        }
        if wanted, SMAppService.mainApp.status == .requiresApproval {
            return "macOS wants you to allow it first: System Settings > General > Login Items, switch on Droid Ears."
        }
        return nil
    }
}

// MARK: update check

/// Looks for a newer Droid Ears: fetches the feed (a few lines of text at an address that is
/// a setting) and shows what the core makes of it. Nothing is downloaded or installed from
/// here — a newer version is offered as a link to open in the browser.
final class Updates {
    private unowned let ears: Ears
    private let settings = SettingsFile(path: dataHome + "/config")
    private var timer: Timer?
    private var checking = false
    /// A newer version the feed offered: (version, download address, what is new).
    private(set) var offer: (version: String, url: String, notes: String)?

    init(ears: Ears) { self.ears = ears }

    var version: String { Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0" }
    /// On unless switched off.
    var automatic: Bool { settings.get(key: "updates") != "off" }
    /// Where the feed is; empty when there is nowhere to ask.
    var feed: String {
        updateFeedAddress(setting: settings.get(key: "update_feed"),
                          builtIn: Bundle.main.object(forInfoDictionaryKey: "DroidUpdateFeed") as? String ?? "")
    }

    func setAutomatic(_ on: Bool) {
        ears.saveSetting("updates", on ? "on" : "off")
        if on { checkIfDue() }
    }

    /// Check a little after the app opened, then look every hour whether a day has gone by.
    func start() {
        DispatchQueue.main.asyncAfter(deadline: .now() + 20) { [weak self] in self?.checkIfDue() }
        timer = Timer.scheduledTimer(withTimeInterval: 3600, repeats: true) { [weak self] _ in self?.checkIfDue() }
    }

    private func checkIfDue() {
        let now = Date().timeIntervalSince1970
        guard updateDue(automatic: settings.get(key: "updates"), feed: feed,
                        last: settings.get(key: "update_last"), now: now) else { return }
        check(byHand: false)
    }

    /// Fetch the feed and act on it. By hand: always say how it went. Automatic: stay silent
    /// unless there is something newer, and then only the menu says so.
    func check(byHand: Bool, on window: NSWindow? = nil) {
        let address = feed
        guard let url = URL(string: address), !address.isEmpty else {
            if byHand {
                say(window, "There is nowhere to check yet",
                    "Droid Ears \(version) has no update address. When there is a place that offers new versions, type its address into “Update address” in Settings > General.")
            }
            return
        }
        guard !checking else { return }
        checking = true
        let setup = URLSessionConfiguration.ephemeral   // no cookies, nothing kept
        setup.timeoutIntervalForRequest = 15
        setup.timeoutIntervalForResource = 20
        setup.requestCachePolicy = .reloadIgnoringLocalCacheData
        let session = URLSession(configuration: setup)
        var request = URLRequest(url: url)
        request.setValue("Droid-Ears-update-check", forHTTPHeaderField: "User-Agent")
        session.dataTask(with: request) { [weak self] data, response, error in
            session.finishTasksAndInvalidate()
            let status = (response as? HTTPURLResponse)?.statusCode ?? 200
            var text: String?
            if error == nil, status == 200, let data, data.count <= 16 * 1024 { text = String(data: data, encoding: .utf8) }
            let problem = error?.localizedDescription ?? (status != 200 ? "the address answered \(status)" : "the answer is not a feed")
            DispatchQueue.main.async { self?.fetched(text, problem: problem, byHand: byHand, window: window) }
        }.resume()
    }

    private func fetched(_ text: String?, problem: String, byHand: Bool, window: NSWindow?) {
        checking = false
        guard let text else {
            print("update check failed: \(problem)")
            if byHand { say(window, "Could not check for updates", "Asked \(feed): \(problem).") }
            return
        }
        ears.saveSetting("update_last", String(Int(Date().timeIntervalSince1970)))
        switch updateJudge(current: version, feed: text) {
        case .current:
            offer = nil
            print("update check: \(version) is the newest")
            if byHand { say(window, "Droid Ears is up to date", "Version \(version) is the newest one.") }
        case .unreadable:
            print("update check failed: the answer is not a feed")
            if byHand { say(window, "Could not check for updates", "What \(feed) answered is not an update feed.") }
        case .newer(let newVersion, let url, let notes):
            offer = (newVersion, url, notes)
            print("update check: \(newVersion) is available")
            if byHand { showOffer(on: window) }
        }
    }

    /// Tell about the newer version and offer to open its download page.
    func showOffer(on window: NSWindow? = nil) {
        guard let offer else { return }
        let alert = NSAlert()
        alert.messageText = "Droid Ears \(offer.version) is available"
        alert.informativeText = (offer.notes.isEmpty ? "" : offer.notes + "\n\n")
            + "You have \(version). The download opens in your browser:\n\(offer.url)\n\nOpen the image, drag Droid Ears onto Applications and replace the old one. Your permissions and settings stay."
        alert.addButton(withTitle: "Download")
        alert.addButton(withTitle: "Later")
        present(alert, on: window) { download in
            if download, let url = URL(string: offer.url), url.scheme == "https" { NSWorkspace.shared.open(url) }
        }
    }

    private func say(_ window: NSWindow?, _ title: String, _ text: String) {
        let alert = NSAlert()
        alert.messageText = title
        alert.informativeText = text
        present(alert, on: window)
    }
}

// MARK: updating the Claude Code plugin

/// One click for the two commands that bring the droid-depot plugin in Claude Code up to
/// date. They are run as the user would type them, with the user's own shell settings, so the
/// `claude` program is found wherever it was installed.
final class PluginUpdate {
    static let commands = [
        ["plugin", "marketplace", "update", "droid-depot"],
        ["plugin", "update", "droid-depot@droid-depot"],
    ]
    private var running = false

    /// The PATH the user's shell has in a terminal. An app started from the Dock has only the
    /// system's own folders.
    private static func shellPath() -> String {
        let shell = ProcessInfo.processInfo.environment["SHELL"] ?? "/bin/zsh"
        let marker = "__DROID_PATH__"
        let (out, _) = run(shell, ["-lic", "echo \(marker)$PATH\(marker)"], path: nil, seconds: 10)
        let parts = out.components(separatedBy: marker)
        let found = parts.count >= 3 ? parts[1] : ""
        let home = NSHomeDirectory()
        let usual = ["\(home)/.local/bin", "\(home)/.claude/local", "/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"]
        return ([found] + usual).filter { !$0.isEmpty }.joined(separator: ":")
    }

    /// Where the `claude` program is, looking along `path`.
    static func findClaude(path: String) -> String? {
        for folder in path.split(separator: ":") {
            let candidate = String(folder) + "/claude"
            if FileManager.default.isExecutableFile(atPath: candidate) { return candidate }
        }
        return nil
    }

    /// Run a program and wait; answers what it printed and its exit code (-1: could not run,
    /// -2: took too long and was stopped).
    private static func run(_ program: String, _ arguments: [String], path: String?, seconds: Double) -> (String, Int32) {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: program)
        process.arguments = arguments
        var environment = ProcessInfo.processInfo.environment
        if let path { environment["PATH"] = path }
        environment["NO_COLOR"] = "1"
        process.environment = environment
        process.currentDirectoryURL = URL(fileURLWithPath: NSHomeDirectory())
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = pipe
        process.standardInput = FileHandle.nullDevice
        do { try process.run() } catch { return (error.localizedDescription, -1) }
        var late = false
        let watchdog = DispatchWorkItem { late = true; process.terminate() }
        DispatchQueue.global().asyncAfter(deadline: .now() + seconds, execute: watchdog)
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        watchdog.cancel()
        return (String(data: data, encoding: .utf8) ?? "", late ? -2 : process.terminationStatus)
    }

    /// What a command printed, without colour codes and blank lines, its last few lines.
    private static func tidy(_ text: String) -> String {
        let plain = text.replacingOccurrences(of: "\u{1B}\\[[0-9;?]*[A-Za-z]", with: "", options: .regularExpression)
        let lines = plain.split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        return lines.suffix(4).joined(separator: "\n")
    }

    /// Ask, run both commands, and say how it went.
    func start(on window: NSWindow? = nil) {
        guard !running else { return }
        let ask = NSAlert()
        ask.messageText = "Update the droid-depot plugin in Claude Code?"
        ask.informativeText = "This runs the two commands for you:\n\nclaude " + PluginUpdate.commands[0].joined(separator: " ")
            + "\nclaude " + PluginUpdate.commands[1].joined(separator: " ")
            + "\n\nIt changes the plugin Claude Code uses, not this app."
        ask.addButton(withTitle: "Update")
        ask.addButton(withTitle: "Cancel")
        present(ask, on: window) { [self] go in if go { run(on: window) } }
    }

    private func run(on window: NSWindow?) {
        guard !running else { return }
        running = true
        DispatchQueue.global().async { [self] in
            let path = PluginUpdate.shellPath()
            var title = "The plugin is up to date"
            var report: [String] = []
            if let claude = PluginUpdate.findClaude(path: path) {
                for command in PluginUpdate.commands {
                    let (out, code) = PluginUpdate.run(claude, command, path: path, seconds: 120)
                    print("plugin update: claude \(command.joined(separator: " ")) → \(code)")
                    report.append(PluginUpdate.tidy(out))
                    if code != 0 {
                        title = code == -2 ? "The update took too long and was stopped" : "The plugin could not be updated"
                        break
                    }
                }
                if title == "The plugin is up to date" {
                    report.append("Claude Code sessions that are open now use the new version after they are restarted.")
                }
            } else {
                title = "Claude Code was not found"
                report = ["The program “claude” is not in any of the places your shell looks. Install Claude Code, or run the two commands in a terminal where “claude” works."]
            }
            DispatchQueue.main.async { [self] in
                running = false
                let done = NSAlert()
                done.messageText = title
                done.informativeText = report.filter { !$0.isEmpty }.joined(separator: "\n\n")
                present(done, on: window)
            }
        }
    }
}
