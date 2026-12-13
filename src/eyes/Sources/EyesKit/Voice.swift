import AVFoundation

/// Says Claude's words aloud: in the voice the Mac makes and sends as sound, when it does,
/// else with the system's own voice. Both go in one queue, so that what was said first is
/// heard first, and one thing is heard at a time.
public final class Voice: NSObject, AVSpeechSynthesizerDelegate {
    private let synthesizer = AVSpeechSynthesizer()
    /// True while it speaks: the microphone does not listen to the phone's own voice.
    var onSpeaking: (Bool) -> Void = { _ in }
    /// Each piece of the Mac's voice as it begins to play (id, index, samples), and each text
    /// said with the system's voice: the checks print them.
    var onPlayed: (String, UInt32, Int) -> Void = { _, _, _ in }
    var onSaid: (String) -> Void = { _ in }

    public override init() { super.init(); synthesizer.delegate = self }

    /// Nothing is heard; everything else happens as if it were, as long as it would take.
    var silent = false

    /// What is to be said, in order; the first is being said.
    private enum Item: Equatable { case words(String), sound(String) }
    private var queue: [Item] = []
    /// The Mac's voice, by utterance: pieces not played yet, and whether the last came.
    private var pieces: [String: [AVAudioPCMBuffer]] = [:]
    private var lastCame: Set<String> = []
    /// Of the utterance being played: pieces handed to the player and pieces finished.
    private var handed = 0, finished = 0
    /// Utterances hushed while their sound still comes: what comes of them is let go.
    private var dropped: [String] = []
    /// Changes at every hush: what the player reports of an older utterance is let pass.
    private var round = 0
    private let engine = AVAudioEngine()
    private let player = AVAudioPlayerNode()
    private var playerRate: Double = 0

    // MARK: the system's voice

    public func say(_ text: String) {
        queue.append(.words(text))
        if queue.count == 1 { next() }
    }

    private func speak(_ text: String) {
        onSaid(text)
        if silent {
            let now = round
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { [weak self] in if self?.round == now { self?.itemDone() } }
            return
        }
        activate()
        let utterance = AVSpeechUtterance(string: text)
        utterance.voice = Voice.best(for: Voice.language(of: text))
        // A little under the system's own pace: an answer is listened to from across a room.
        utterance.rate = AVSpeechUtteranceDefaultSpeechRate * 0.96
        synthesizer.speak(utterance)
    }

    // MARK: the Mac's voice

    /// A piece of the Mac's voice for utterance `id`: 16-bit mono samples at `rate`. Pieces
    /// come in order; the one marked `last` ends the utterance.
    public func play(id: String, index: UInt32, last: Bool, rate: UInt32, sound: Data) {
        if dropped.contains(id) { return }
        let new = !queue.contains(.sound(id))
        // A piece after its utterance was over (or a lost beginning): nothing to add it to.
        if new { guard index == 0 else { return }; queue.append(.sound(id)) }
        if let buffer = Voice.buffer(sound, rate: Double(max(rate, 1))) { pieces[id, default: []].append(buffer) }
        if last { lastCame.insert(id) }
        guard queue.first == .sound(id) else { return }
        if new { next() } else { feed(id) }
    }

    /// Hand the player what came of the utterance being played; end it once all is heard.
    private func feed(_ id: String) {
        let waiting = pieces[id] ?? []
        pieces[id] = []
        for buffer in waiting {
            let index = UInt32(handed), now = round
            handed += 1
            onPlayed(id, index, Int(buffer.frameLength))
            let done: () -> Void = { [weak self] in
                guard let self, self.round == now else { return }
                self.finished += 1
                self.endIfHeard(id)
            }
            if silent {
                DispatchQueue.main.asyncAfter(deadline: .now() + Double(buffer.frameLength) / buffer.format.sampleRate, execute: done)
            } else {
                start(rate: buffer.format.sampleRate)
                player.scheduleBuffer(buffer) { DispatchQueue.main.async(execute: done) }
                if !player.isPlaying { player.play() }
            }
        }
        endIfHeard(id)
    }

    private func endIfHeard(_ id: String) {
        guard queue.first == .sound(id), lastCame.contains(id), finished == handed, pieces[id]?.isEmpty ?? true else {
            // All of it so far is heard and the rest is late: a Mac that went away mid-way
            // does not keep the phone "speaking" (and its microphone deaf) for ever.
            if queue.first == .sound(id), finished == handed {
                let now = round, heard = finished
                DispatchQueue.main.asyncAfter(deadline: .now() + 10) { [weak self] in
                    guard let self, self.round == now, self.queue.first == .sound(id), self.finished == heard, self.handed == heard else { return }
                    self.lastCame.insert(id); self.endIfHeard(id)
                }
            }
            return
        }
        pieces[id] = nil; lastCame.remove(id)
        itemDone()
    }

    /// 16-bit little-endian samples as a buffer the player takes.
    static func buffer(_ sound: Data, rate: Double) -> AVAudioPCMBuffer? {
        let count = sound.count / 2
        guard count > 0, let format = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: rate, channels: 1, interleaved: false),
              let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(count)), let out = buffer.floatChannelData?[0] else { return nil }
        sound.withUnsafeBytes { raw in
            for i in 0..<count { out[i] = Float(Int16(littleEndian: raw.loadUnaligned(fromByteOffset: i * 2, as: Int16.self))) / 32768 }
        }
        buffer.frameLength = AVAudioFrameCount(count)
        return buffer
    }

    /// The player, running at the rate of what it plays.
    private func start(rate: Double) {
        activate()
        if playerRate != rate {
            if engine.attachedNodes.contains(player) { engine.disconnectNodeOutput(player) } else { engine.attach(player) }
            engine.connect(player, to: engine.mainMixerNode, format: AVAudioFormat(standardFormatWithSampleRate: rate, channels: 1))
            playerRate = rate
        }
        if !engine.isRunning { try? engine.start() }
    }

    private func activate() {
        #if os(iOS)
        // Heard even with the ring switch off, and beside the microphone when it listens.
        try? AVAudioSession.sharedInstance().setCategory(.playAndRecord, mode: .default, options: [.defaultToSpeaker, .allowBluetooth])
        try? AVAudioSession.sharedInstance().setActive(true)
        #endif
    }

    // MARK: the queue

    /// The first in the queue is over: the next is said, or nothing is any more.
    private func itemDone() {
        if !queue.isEmpty { queue.removeFirst() }
        handed = 0; finished = 0
        next()
    }

    private func next() {
        guard let first = queue.first else { onSpeaking(false); return }
        onSpeaking(true)
        switch first {
        case .words(let text): speak(text)
        case .sound(let id): feed(id)
        }
    }

    public func hush() {
        round += 1
        for case .sound(let id) in queue where !lastCame.contains(id) {
            dropped.append(id)
            if dropped.count > 20 { dropped.removeFirst() }
        }
        queue = []; pieces = [:]; lastCame = []; handed = 0; finished = 0
        synthesizer.stopSpeaking(at: .immediate)
        if !silent { player.stop() }
        onSpeaking(false)
    }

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

    // The system's voice says one text at a time: its end is the end of the queue's first.
    public func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
        DispatchQueue.main.async { if case .words = self.queue.first { self.itemDone() } }
    }
}
