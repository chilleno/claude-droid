import AVFoundation

/// Says Claude's words aloud with the system's voice.
public final class Voice: NSObject, AVSpeechSynthesizerDelegate {
    private let synthesizer = AVSpeechSynthesizer()
    /// True while it speaks: the microphone does not listen to the phone's own voice.
    var onSpeaking: (Bool) -> Void = { _ in }

    public override init() { super.init(); synthesizer.delegate = self }

    /// Nothing is heard; everything else happens as if it were.
    var silent = false

    public func say(_ text: String) {
        if silent { onSpeaking(true); DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { self.onSpeaking(false) }; return }
        #if os(iOS)
        // Heard even with the ring switch off, and beside the microphone when it listens.
        try? AVAudioSession.sharedInstance().setCategory(.playAndRecord, mode: .default, options: [.defaultToSpeaker, .allowBluetooth])
        try? AVAudioSession.sharedInstance().setActive(true)
        #endif
        let utterance = AVSpeechUtterance(string: text)
        utterance.voice = Voice.best(for: Voice.language(of: text))
        // A little under the system's own pace: an answer is listened to from across a room.
        utterance.rate = AVSpeechUtteranceDefaultSpeechRate * 0.96
        synthesizer.speak(utterance)
    }

    public func hush() { synthesizer.stopSpeaking(at: .immediate) }

    /// The most natural voice on this device for a language: a premium one, else an
    /// enhanced one, else the system's default. The better voices are downloaded by the
    /// user (Settings › Accessibility › Spoken Content › Voices); an app cannot fetch them
    /// and cannot use Siri's own voice. Joke voices and the old robotic ones are never picked.
    public static func best(for language: String) -> AVSpeechSynthesisVoice? {
        let family = String(language.prefix(2))
        let usable = AVSpeechSynthesisVoice.speechVoices().filter { voice in
            guard voice.language.hasPrefix(family) else { return false }
            let id = voice.identifier.lowercased()
            if id.contains("eloquence") || id.contains("speech.synthesis.voice") { return false }
            if #available(iOS 17.0, macOS 14.0, *), voice.voiceTraits.contains(.isNoveltyVoice) { return false }
            return true
        }
        // The best quality first; among equals the one of the very region asked for.
        let chosen = usable.max { a, b in
            if a.quality.rawValue != b.quality.rawValue { return a.quality.rawValue < b.quality.rawValue }
            return (a.language == language ? 1 : 0) < (b.language == language ? 1 : 0)
        }
        return chosen ?? AVSpeechSynthesisVoice(language: language)
    }

    /// What the voice in use is, for the settings: its name, and whether a better one can be had.
    public static func about(language: String) -> (name: String, natural: Bool) {
        guard let voice = best(for: language) else { return ("the system's voice", false) }
        return (voice.name, voice.quality != .default)
    }

    /// The language to speak in: what the text looks like, else the phone's own.
    static func language(of text: String) -> String {
        let spanish = text.range(of: "[¿¡ñáéíóú]", options: .regularExpression) != nil
        let preferred = Locale.preferredLanguages.first ?? "en-US"
        if spanish { return preferred.hasPrefix("es") ? preferred : "es-ES" }
        return preferred
    }

    public func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didStart utterance: AVSpeechUtterance) { DispatchQueue.main.async { self.onSpeaking(true) } }
    public func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
        DispatchQueue.main.async { if !synthesizer.isSpeaking { self.onSpeaking(false) } }
    }
    public func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didCancel utterance: AVSpeechUtterance) { DispatchQueue.main.async { self.onSpeaking(false) } }
}
