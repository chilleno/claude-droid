import Foundation

/// Translating what was said, with the Mac's own translator: on this Mac, free, nothing
/// sent anywhere. The core decides when (`ears_translate`, machine.rs). The work is done by
/// a small program of its own beside this one, `ears-translate` (Sources/translate), started
/// for each dictation — the Mac's translator refuses this app's main program because of the
/// system kit it is marked with; the helper's own comment says more.
enum Translator {
    /// How things stand for a pair of languages.
    enum Readiness: Equatable {
        case ready
        /// The Mac has to download the languages once.
        case toDownload
        case unsupported
        /// macOS is too old for this, or the helper is not there.
        case tooOld
    }

    private static var helper: String? {
        guard let beside = Bundle.main.executableURL?.deletingLastPathComponent().appendingPathComponent("ears-translate").path,
              FileManager.default.isExecutableFile(atPath: beside) else { return nil }
        return beside
    }

    /// Whether this Mac can be asked at all: macOS 26, and the helper in its place.
    static var possible: Bool {
        guard #available(macOS 26.0, *) else { return false }
        return helper != nil
    }

    /// Run the helper; what it printed, and how it ended (-1: could not be started).
    private static func run(_ arguments: [String], input: String?) async -> (String, Int32) {
        guard let helper else { return ("", -1) }
        return await withCheckedContinuation { done in
            DispatchQueue.global().async {
                let process = Process()
                process.executableURL = URL(fileURLWithPath: helper)
                process.arguments = arguments
                let out = Pipe(), into = Pipe()
                process.standardOutput = out
                process.standardError = FileHandle.nullDevice
                process.standardInput = into
                do { try process.run() } catch { done.resume(returning: ("", -1)); return }
                if let input { into.fileHandleForWriting.write(Data(input.utf8)) }
                try? into.fileHandleForWriting.close()
                let data = out.fileHandleForReading.readDataToEndOfFile()
                process.waitUntilExit()
                done.resume(returning: ((String(data: data, encoding: .utf8) ?? "").trimmingCharacters(in: .whitespacesAndNewlines), process.terminationStatus))
            }
        }
    }

    static func readiness(from: String, to: String) async -> Readiness {
        guard possible else { return .tooOld }
        switch await run(["check", from, to], input: nil).0 {
        case "ready": return .ready
        case "download": return .toDownload
        case "unsupported": return .unsupported
        default: return .tooOld
        }
    }

    /// The text in the other language. Nil when it is not in `from` (then it is pasted as
    /// said), when the Mac cannot do it, or when it takes too long.
    static func translate(_ text: String, from: String, to: String) async -> String? {
        let began = Date()
        let (out, code) = await run([from, to], input: text)
        switch code {
        case 0 where !out.isEmpty:
            print(String(format: "    translated %@ → %@ in %.1f s", from, to, Date().timeIntervalSince(began)))
            return out
        case 2:
            print("    not translated: said in \(to), not \(from)")
        default:
            print("    not translated: the Mac could not do it. If it has not downloaded \(from) and \(to) yet: System Settings > General > Language & Region > Translation Languages")
        }
        return nil
    }
}
