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
        utterance.voice = AVSpeechSynthesisVoice(language: Voice.language(of: text))
        synthesizer.speak(utterance)
    }

    public func hush() { synthesizer.stopSpeaking(at: .immediate) }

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
