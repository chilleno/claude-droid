import Foundation

// MARK: a plugin of an app, in Claude Code

/// A plugin as Claude Code names it, and the ones it takes the place of.
public struct ClaudePlugin {
    /// "claude-relay@claude-relay": the plugin, and the marketplace it comes from.
    public let id: String
    /// Plugins that must go when this one is added (an older name, or a larger plugin this
    /// one replaces), each with its marketplace.
    public let replaces: [(id: String, marketplace: String)]
    public init(id: String, replaces: [(id: String, marketplace: String)] = []) { self.id = id; self.replaces = replaces }
}

/// One Claude Code profile as a window lists it.
public struct ProfileRow: Identifiable, Equatable {
    /// The folder, in full.
    public let id: String
    /// "~/.claude-work"
    public let name: String
    /// Added by hand, so it can be taken out again.
    public let removable: Bool
    /// nil: being looked at.
    public var link: ClaudeCode.Link?
    /// The plugin is being added right now.
    public var busy = false
    /// What went wrong the last time.
    public var problem = ""
    public init(id: String, name: String, removable: Bool, link: ClaudeCode.Link?) { self.id = id; self.name = name; self.removable = removable; self.link = link }
}


/// One place Claude Code keeps its settings and plugins. Most people have one, `~/.claude`;
/// some keep several and start Claude Code with `CLAUDE_CONFIG_DIR` set to one of them. The
/// plugin has to be added to each.
public struct ClaudeProfile: Identifiable, Equatable {
    /// The folder, in full.
    public let id: String
    /// Found by looking, not added by hand.
    public let detected: Bool
    public init(id: String, detected: Bool) { self.id = id; self.detected = detected }
    public var isDefault: Bool { id == ClaudeCode.defaultProfile }
    /// As the user would write it: "~/.claude-work".
    public var name: String { id.hasPrefix(NSHomeDirectory()) ? "~" + id.dropFirst(NSHomeDirectory().count) : id }
}

/// Claude Code on this Mac: where its program is, which profiles it has, and adding this
/// app's plugin to them. Settings:
/// - `claude_program`: the program, when the user chose one; empty: looked for
/// - `claude_profiles`: profile folders added by hand, separated by ":"
public enum ClaudeCode {
    /// How things stand between one profile and the plugin.
    public enum Link: Equatable {
        /// The `claude` program is not on this Mac (or not where it is looked for).
        case noClaude
        case missing
        /// A plugin this one takes the place of is there: it is swapped for the new one.
        case old
        case installed
    }

    public static var defaultProfile: String { NSHomeDirectory() + "/.claude" }

    /// The PATH the user's shell has in a terminal. An app started from the Dock has only the
    /// system's own folders.
    private static var pathFound: String?
    public static func shellPath() -> String {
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
    public static func findClaude(path: String) -> String? {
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
    public static func program(chosen: String?) -> String? {
        if let chosen, !chosen.isEmpty, FileManager.default.isExecutableFile(atPath: chosen) { return chosen }
        return findClaude(path: shellPath())
    }

    /// The profiles: the default one, the folders beside it that are named like it
    /// (`~/.claude-work`) and look like a profile, and the ones added by hand.
    public static func profiles(added: String?) -> [ClaudeProfile] {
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
    public static func added(_ setting: String?, folder: String, add: Bool) -> String {
        var list = (setting ?? "").split(separator: ":").map(String.init).filter { !$0.isEmpty && $0 != folder }
        if add { list.append(folder) }
        return list.joined(separator: ":")
    }

    /// The plugin that rides inside the app: the same files `claude plugin marketplace add`
    /// takes from a folder. Nil when this is not the app (a build run from a terminal).
    public static var bundledPlugin: String? { bundled("plugin") }

    /// A plugin folder inside the app, by its name there.
    public static func bundled(_ name: String) -> String? {
        guard let resources = Bundle.main.resourcePath else { return nil }
        let folder = resources + "/" + name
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


    /// Does this profile have the plugin? Not for the main thread.
    public static func look(program: String?, profile: String, plugin: ClaudePlugin) -> Link {
        guard let program else { return .noClaude }
        let (out, code) = run(program, ["plugin", "list"], path: shellPath(), seconds: 30, extra: environment(profile))
        guard code == 0 else { return .missing }
        // Both may be there after a half-done swap: the old one still has to go.
        if plugin.replaces.contains(where: { out.contains($0.id) }) { return .old }
        return out.contains(plugin.id) ? .installed : .missing
    }

    /// Take the plugin out of this profile, with the marketplace it came from. Answers ""
    /// when it is gone (or was not there), else what went wrong. Not for the main thread.
    public static func disconnect(program: String?, profile: String, plugin: ClaudePlugin) -> String {
        guard let program else { return "Claude Code was not found." }
        let path = shellPath(), extra = environment(profile)
        let (out, code) = run(program, ["plugin", "uninstall", plugin.id], path: path, seconds: 60, extra: extra)
        let marketplace = plugin.id.split(separator: "@").last.map(String.init) ?? ""
        let (_, market) = run(program, ["plugin", "marketplace", "remove", marketplace], path: path, seconds: 60, extra: extra)
        print("claude \(profile): \(plugin.id) removed → \(code), its marketplace removed → \(market)")
        return look(program: program, profile: profile, plugin: plugin) == .installed ? tidy(out) : ""
    }

    /// Add the plugin to this profile, from the folder inside the app. Answers "" when it
    /// went well, else what went wrong in a few lines. Not for the main thread.
    public static func connect(program: String?, profile: String, folder: String, plugin: ClaudePlugin) -> String {
        guard let program else { return "Claude Code was not found." }
        let path = shellPath(), extra = environment(profile)
        // What this plugin takes the place of goes first: with both, every hook would run
        // twice and every question would arrive twice.
        for old in plugin.replaces {
            let (_, gone) = run(program, ["plugin", "uninstall", old.id], path: path, seconds: 60, extra: extra)
            let (_, market) = run(program, ["plugin", "marketplace", "remove", old.marketplace], path: path, seconds: 60, extra: extra)
            print("claude \(profile): \(old.id) removed → \(gone), its marketplace removed → \(market)")
        }
        let (added, addCode) = run(program, ["plugin", "marketplace", "add", folder], path: path, seconds: 60, extra: extra)
        print("claude \(profile): marketplace add → \(addCode)")
        // A marketplace of that name from an earlier try is fine: the install below says
        // whether the plugin can be had from it.
        let (installed, installCode) = run(program, ["plugin", "install", plugin.id], path: path, seconds: 120, extra: extra)
        print("claude \(profile): install → \(installCode)")
        if installCode == 0 || look(program: program, profile: profile, plugin: plugin) == .installed { return "" }
        return [tidy(addCode == 0 ? "" : added), tidy(installed)].filter { !$0.isEmpty }.joined(separator: "\n")
    }
}
