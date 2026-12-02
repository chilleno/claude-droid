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

/// One place Claude Code keeps its settings and plugins. Most people have one, `~/.claude`;
/// some keep several and start Claude Code with `CLAUDE_CONFIG_DIR` set to one of them. The
/// plugin has to be added to each.
struct ClaudeProfile: Identifiable, Equatable {
    /// The folder, in full.
    let id: String
    /// Found by looking, not added by hand.
    let detected: Bool
    var isDefault: Bool { id == ClaudeCode.defaultProfile }
    /// As the user would write it: "~/.claude-work".
    var name: String { id.hasPrefix(NSHomeDirectory()) ? "~" + id.dropFirst(NSHomeDirectory().count) : id }
}

/// Claude Code on this Mac: where its program is, which profiles it has, and adding this
/// app's plugin to them. Settings:
/// - `claude_program`: the program, when the user chose one; empty: looked for
/// - `claude_profiles`: profile folders added by hand, separated by ":"
enum ClaudeCode {
    /// How things stand between one profile and the plugin.
    enum Link: Equatable {
        /// The `claude` program is not on this Mac (or not where it is looked for).
        case noClaude
        case missing
        /// The plugin under its old name, droid-depot: it is swapped for the new one.
        case old
        case installed
    }

    static var defaultProfile: String { NSHomeDirectory() + "/.claude" }

    /// The PATH the user's shell has in a terminal. An app started from the Dock has only the
    /// system's own folders.
    private static var pathFound: String?
    static func shellPath() -> String {
        // Asking a login shell takes a moment; its answer does not change while the app runs.
        if let pathFound { return pathFound }
        let shell = ProcessInfo.processInfo.environment["SHELL"] ?? "/bin/zsh"
        let marker = "__DROID_PATH__"
        let (out, _) = run(shell, ["-lic", "echo \(marker)$PATH\(marker)"], path: nil, seconds: 10)
        let parts = out.components(separatedBy: marker)
        let found = parts.count >= 3 ? parts[1] : ""
        let home = NSHomeDirectory()
        let usual = ["\(home)/.local/bin", "\(home)/.claude/local", "/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"]
        let path = ([found] + usual).filter { !$0.isEmpty }.joined(separator: ":")
        pathFound = path
        return path
    }


    /// Where the `claude` program is: along `path` first, then in the places it is commonly
    /// installed that a fresh login shell does not always have on its path — above all the
    /// folders of Node version managers, where the version in use changes per terminal.
    static func findClaude(path: String) -> String? {
        let files = FileManager.default
        for folder in path.split(separator: ":") {
            let candidate = String(folder) + "/claude"
            if files.isExecutableFile(atPath: candidate) { return candidate }
        }
        let home = NSHomeDirectory()
        var candidates = ["\(home)/.claude/local/claude", "\(home)/.local/bin/claude", "\(home)/.bun/bin/claude",
                          "\(home)/.volta/bin/claude", "\(home)/Library/pnpm/claude", "\(home)/.npm-global/bin/claude",
                          "/opt/homebrew/bin/claude", "/usr/local/bin/claude"]
        // One folder per installed Node version; the newest that has claude wins.
        for versions in ["\(home)/.nvm/versions/node", "\(home)/.local/share/fnm/node-versions", "\(home)/.asdf/installs/nodejs"] {
            let found = ((try? files.contentsOfDirectory(atPath: versions)) ?? []).flatMap { version in
                ["\(versions)/\(version)/bin/claude", "\(versions)/\(version)/installation/bin/claude"]
            }.filter { files.isExecutableFile(atPath: $0) }
            let date = { (file: String) in ((try? files.attributesOfItem(atPath: file))?[.modificationDate] as? Date) ?? .distantPast }
            candidates += found.sorted { date($0) > date($1) }
        }
        return candidates.first { files.isExecutableFile(atPath: $0) }
    }


    /// The program to use: the one the user chose, when it is still there; else the one found.
    static func program(chosen: String?) -> String? {
        if let chosen, !chosen.isEmpty, FileManager.default.isExecutableFile(atPath: chosen) { return chosen }
        return findClaude(path: shellPath())
    }

    /// The profiles: the default one, the folders beside it that are named like it
    /// (`~/.claude-work`) and look like a profile, and the ones added by hand.
    static func profiles(added: String?) -> [ClaudeProfile] {
        let files = FileManager.default, home = NSHomeDirectory()
        var out = [ClaudeProfile(id: defaultProfile, detected: true)]
        let siblings = ((try? files.contentsOfDirectory(atPath: home)) ?? []).filter { $0.hasPrefix(".claude-") }.sorted()
        for name in siblings {
            let folder = home + "/" + name
            var isFolder: ObjCBool = false
            // A profile holds Claude Code's own files; a stray folder of that name does not.
            guard files.fileExists(atPath: folder, isDirectory: &isFolder), isFolder.boolValue,
                  ["settings.json", ".claude.json", "plugins", "projects"].contains(where: { files.fileExists(atPath: folder + "/" + $0) }) else { continue }
            out.append(ClaudeProfile(id: folder, detected: true))
        }
        for folder in (added ?? "").split(separator: ":").map(String.init) where !folder.isEmpty && !out.contains(where: { $0.id == folder }) {
            out.append(ClaudeProfile(id: folder, detected: false))
        }
        return out
    }

    /// The `claude_profiles` setting with one folder added or taken out.
    static func added(_ setting: String?, folder: String, add: Bool) -> String {
        var list = (setting ?? "").split(separator: ":").map(String.init).filter { !$0.isEmpty && $0 != folder }
        if add { list.append(folder) }
        return list.joined(separator: ":")
    }

    /// The plugin that rides inside the app: the same files `claude plugin marketplace add`
    /// takes from a folder. Nil when this is not the app (a build run from a terminal).
    static var bundledPlugin: String? {
        guard let resources = Bundle.main.resourcePath else { return nil }
        let folder = resources + "/plugin"
        return FileManager.default.fileExists(atPath: folder + "/.claude-plugin/plugin.json") ? folder : nil
    }

    /// Run a program and wait; answers what it printed and its exit code (-1: could not run,
    /// -2: took too long and was stopped).
    private static func run(_ program: String, _ arguments: [String], path: String?, seconds: Double, extra: [String: String] = [:]) -> (String, Int32) {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: program)
        process.arguments = arguments
        var environment = ProcessInfo.processInfo.environment
        if let path {
            // The program's own folder first: claude installed with Node needs the `node`
            // that sits beside it.
            let beside = (program as NSString).deletingLastPathComponent
            environment["PATH"] = beside.isEmpty ? path : beside + ":" + path
        }
        environment["NO_COLOR"] = "1"
        for (key, value) in extra { environment[key] = value }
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


    /// A profile other than the default one is named to Claude Code through its environment.
    private static func environment(_ profile: String) -> [String: String] {
        profile == defaultProfile ? [:] : ["CLAUDE_CONFIG_DIR": profile]
    }

    /// The plugin's name in Claude Code, and the name it had before the project was renamed.
    static let pluginID = "claude-droid@claude-droid"
    static let oldPluginID = "droid-depot@droid-depot"

    /// Does this profile have the plugin? Not for the main thread.
    static func look(program: String?, profile: String) -> Link {
        guard let program else { return .noClaude }
        let (out, code) = run(program, ["plugin", "list"], path: shellPath(), seconds: 30, extra: environment(profile))
        guard code == 0 else { return .missing }
        // Both may be there after a half-done swap: the old one still has to go.
        if out.contains(oldPluginID) { return .old }
        return out.contains(pluginID) ? .installed : .missing
    }

    /// Add the plugin to this profile, from the folder inside the app. Answers "" when it
    /// went well, else what went wrong in a few lines. Not for the main thread.
    static func connect(program: String?, profile: String, plugin: String) -> String {
        guard let program else { return "Claude Code was not found." }
        let path = shellPath(), extra = environment(profile)
        // The plugin under its old name goes first: with both, every hook would run twice and
        // every question would arrive twice.
        let (_, oldGone) = run(program, ["plugin", "uninstall", oldPluginID], path: path, seconds: 60, extra: extra)
        let (_, oldMarket) = run(program, ["plugin", "marketplace", "remove", "droid-depot"], path: path, seconds: 60, extra: extra)
        print("claude \(profile): old plugin removed → \(oldGone), old marketplace removed → \(oldMarket)")
        let (added, addCode) = run(program, ["plugin", "marketplace", "add", plugin], path: path, seconds: 60, extra: extra)
        print("claude \(profile): marketplace add → \(addCode)")
        // A marketplace of that name from an earlier try is fine: the install below says
        // whether the plugin can be had from it.
        let (installed, installCode) = run(program, ["plugin", "install", pluginID], path: path, seconds: 120, extra: extra)
        print("claude \(profile): install → \(installCode)")
        if installCode == 0 || look(program: program, profile: profile) == .installed { return "" }
        return [tidy(addCode == 0 ? "" : added), tidy(installed)].filter { !$0.isEmpty }.joined(separator: "\n")
    }
}
