// ears-translate: put a text from one language into another with the Mac's own translator.
// On this Mac, free, nothing sent anywhere. A program of its own, started by Droid Ears for
// each dictation. Why not inside the app: the Mac's translator refuses a program that is
// marked as built with an older system kit than its own ("Unable to Translate"), and the
// app is marked for macOS 14 so that it runs and looks the same there. This helper is
// marked with the kit it was built with (see `build_ears` in bin/droidctl).
//
//   ears-translate FROM TO          the text on standard input, its translation on standard
//                                   output. Exit 0: translated. 2: the text is not in FROM
//                                   (nothing printed). 3: could not be done.
//   ears-translate check FROM TO    prints ready | download | unsupported | old
//
// FROM and TO are two-letter codes: es, en.
import Foundation
import NaturalLanguage
import Translation

/// True when the text is in `from` rather than in `to`. Only these two are considered:
/// someone who translates Spanish into English speaks one or the other.
func isIn(_ text: String, _ from: String, ratherThan to: String) -> Bool {
    let recognizer = NLLanguageRecognizer()
    recognizer.languageConstraints = [NLLanguage(rawValue: from), NLLanguage(rawValue: to)]
    recognizer.processString(text)
    let guesses = recognizer.languageHypotheses(withMaximum: 2)
    return (guesses[NLLanguage(rawValue: from)] ?? 0) > (guesses[NLLanguage(rawValue: to)] ?? 0)
}

@available(macOS 26.0, *)
func translate(_ text: String, _ from: String, _ to: String) async -> String? {
    do {
        return try await TranslationSession(installedSource: Locale.Language(identifier: from),
                                            target: Locale.Language(identifier: to)).translate(text).targetText
    } catch {
        FileHandle.standardError.write(Data("\(error.localizedDescription)\n".utf8))
        return nil
    }
}

let arguments = Array(CommandLine.arguments.dropFirst())
let fine = { (code: String) in code.count == 2 && code.allSatisfy { $0.isASCII && $0.isLowercase } }

@available(macOS 26.0, *)
func start() {
    if arguments.count == 3, arguments[0] == "check", fine(arguments[1]), fine(arguments[2]) {
        let from = arguments[1], to = arguments[2]
        Task.detached {
            // Found by trying: that is the answer that counts.
            if await translate(from == "es" ? "hola" : "hello", from, to) != nil { print("ready"); exit(0) }
            let status = await LanguageAvailability().status(from: Locale.Language(identifier: from), to: Locale.Language(identifier: to))
            print(status == .unsupported ? "unsupported" : "download")
            exit(0)
        }
    } else if arguments.count == 2, fine(arguments[0]), fine(arguments[1]) {
        let from = arguments[0], to = arguments[1]
        let text = (String(data: FileHandle.standardInput.readDataToEndOfFile(), encoding: .utf8) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        if text.isEmpty || !isIn(text, from, ratherThan: to) { exit(2) }
        Task.detached {
            guard let out = await translate(text, from, to) else { exit(3) }
            print(out)
            exit(0)
        }
    } else {
        FileHandle.standardError.write(Data("usage: ears-translate FROM TO < text | ears-translate check FROM TO\n".utf8))
        exit(64)
    }
}

if #available(macOS 26.0, *) { start() } else { print("old"); exit(3) }
// Never keep a dictation waiting for long.
DispatchQueue.main.asyncAfter(deadline: .now() + 10) { exit(3) }
RunLoop.main.run()
