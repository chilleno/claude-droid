import ClaudeSetup
import Foundation

/// The pull request open for a session's branch, to tell sessions apart at a glance ("#42").
/// Asked of GitHub's own command, `gh`, when it is installed and signed in; otherwise there
/// is simply no number. Each branch is asked about at most once every ten minutes, never on
/// the main thread, and never for the main branch.
enum PullRequests {
    private static var known: [String: (number: String, at: Date)] = [:]
    private static var asking: Set<String> = []
    private static let queue = DispatchQueue(label: "local.claude-droid.pull-requests")

    private static var gh: String? = {
        let places = ClaudeCode.shellPath().split(separator: ":").map { "\($0)/gh" } + ["/opt/homebrew/bin/gh", "/usr/local/bin/gh"]
        return places.first { FileManager.default.isExecutableFile(atPath: $0) }
    }()

    /// The number now if it is known; else nil, and `then` is called on the main thread
    /// once it has been looked up (only when there is one).
    static func number(cwd: String, branch: String, then: @escaping (String) -> Void) -> String? {
        guard !cwd.isEmpty, !branch.isEmpty, !["main", "master", "HEAD", "develop"].contains(branch) else { return nil }
        let key = cwd + "\n" + branch
        var answer: String?
        var look = false
        queue.sync {
            if let have = known[key], Date().timeIntervalSince(have.at) < 600 { answer = have.number }
            else if !asking.contains(key) { asking.insert(key); look = true }
        }
        if let answer { return answer.isEmpty ? nil : answer }
        guard look, let gh else { return nil }
        DispatchQueue.global().async {
            let process = Process()
            process.executableURL = URL(fileURLWithPath: gh)
            process.arguments = ["pr", "view", branch, "--json", "number", "--jq", ".number"]
            process.currentDirectoryURL = URL(fileURLWithPath: cwd)
            var environment = ProcessInfo.processInfo.environment
            environment["GH_PROMPT_DISABLED"] = "1"
            environment["NO_COLOR"] = "1"
            process.environment = environment
            let out = Pipe()
            process.standardOutput = out
            process.standardError = FileHandle.nullDevice
            process.standardInput = FileHandle.nullDevice
            var found = ""
            if (try? process.run()) != nil {
                let watchdog = DispatchWorkItem { process.terminate() }
                DispatchQueue.global().asyncAfter(deadline: .now() + 8, execute: watchdog)
                let data = out.fileHandleForReading.readDataToEndOfFile()
                process.waitUntilExit()
                watchdog.cancel()
                let text = (String(data: data, encoding: .utf8) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
                if process.terminationStatus == 0, !text.isEmpty, text.allSatisfy(\.isNumber) { found = "#" + text }
            }
            queue.sync { known[key] = (found, Date()); asking.remove(key) }
            if !found.isEmpty { DispatchQueue.main.async { then(found) } }
        }
        return nil
    }
}
