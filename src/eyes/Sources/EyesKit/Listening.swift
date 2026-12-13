import AVFoundation
import Foundation
import Speech

/// Listens for the name. Until it is said, nothing leaves the phone: Apple's recogniser on
/// the device looks only for the name. After it, the sound goes to the Mac (which
/// understands it with its own model) until the speaker falls silent for as long as the
/// Mac's own pause. The words shown meanwhile come from the Mac too, never from the phone:
/// Apple's guesses, in the phone's language, read like words that were never said.
public final class Listening {
    public var names: [String] = ["claudito"]
    /// The phone itself is speaking: its own voice is not listened to.
    var muted = false
    var onHeard: (String) -> Void = { _ in }
    var onSound: (String, [Float]) -> Void = { _, _ in }
    var onEnd: (String) -> Void = { _ in }
    /// While the droid follows: "stop" is heard here, on the droid itself, and acted on at
    /// once, without the Mac.
    var watchForStop = false
    var onStop: () -> Void = {}
    /// The Talk button's recording reached the longest one (`longestTalk`) and was ended
    /// here: what was said until then went, and the app says it was cut.
    var onCut: (String) -> Void = { _ in }
    /// The longest recording of the Talk button, in seconds.
    public static let longestTalk: TimeInterval = 120
    /// The Talk button holds the microphone: no name is needed and silence ends nothing.
    private var talking = false
    /// What was heard just before the Talk button was pressed goes with it: the first word
    /// is often said as the finger comes down.
    public static let preRoll: TimeInterval = 0.5
    /// After the name, this much quiet ends what is said: the Mac's own pause, as it tells.
    private var pause: TimeInterval = 2.5
    public var isRunning: Bool { queue.sync { running } }
    public static let stopWords = ["stop", "para", "alto", "quieto", "halt"]

    private let engine = AVAudioEngine()
    private var recognizer: SFSpeechRecognizer?
    private var request: SFSpeechAudioBufferRecognitionRequest?
    private var task: SFSpeechRecognitionTask?
    private var converter: AVAudioConverter?
    private let wanted = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 16_000, channels: 1, interleaved: false)!
    private var running = false
    /// Speech recognition is allowed here: the name can be listened for.
    private var speechAllowed = false
    private var taskBegan = Date()
    /// The last seconds of sound, so that what was said with the name is not cut off.
    private var recent: [Float] = []
    private let keep = 16_000 * 3
    /// While sending: the id, when it began, and when sound was last loud enough to be speech.
    private var sending: (id: String, began: Date, loud: Date)?
    private let queue = DispatchQueue(label: "eyes.listening")

    public init() {}

    public func start() {
        queue.async { [self] in
            guard !running else { return }
            running = true
            // The Talk button needs the microphone only: the Mac makes out the words. The
            // speech recogniser here only listens for the name. It used to be asked first and
            // a "no" to it left the microphone shut, so Talk did nothing at all.
            AVCaptureDevice.requestAccess(for: .audio) { [self] allowed in
                queue.async { if allowed, self.running { self.open() } else { self.running = false } }
                SFSpeechRecognizer.requestAuthorization { [self] status in
                    queue.async {
                        self.speechAllowed = status == .authorized
                        if self.speechAllowed, self.running, self.converter != nil { self.look() }
                    }
                }
            }
        }
    }

    public func stop() {
        queue.async { [self] in
            guard running else { return }
            running = false
            if let sending { DispatchQueue.main.async { self.onEnd(sending.id) } }
            sending = nil
            talking = false
            close()
        }
    }

    /// The Mac's pause (seconds; 0: it did not say, and the usual one stays).
    public func setPause(_ seconds: Double) {
        queue.async { [self] in if seconds > 0 { pause = seconds } }
    }

    /// The last half second of `recent`: what goes ahead of a Talk recording.
    public static func preRoll(of recent: [Float]) -> [Float] { Array(recent.suffix(Int(16_000 * preRoll))) }

    /// The Talk button was pressed: from now the sound goes out under `id`, until `endTalk`,
    /// with the half second before the press in front of it. False when the microphone is
    /// not open.
    public func talk(_ id: String) -> Bool {
        queue.sync {
            guard running else { return false }
            sending = (id, Date(), Date())
            talking = true
            // The name is not listened for meanwhile: nothing of Apple's is needed.
            task?.cancel(); task = nil
            request?.endAudio(); request = nil
            let before = Listening.preRoll(of: recent)
            if !before.isEmpty { DispatchQueue.main.async { self.onSound(id, before) } }
            return true
        }
    }

    /// The Talk button was pressed again, or let go: what was said is whole.
    public func endTalk() {
        queue.async { [self] in
            guard talking, let now = sending else { return }
            talking = false
            sending = nil
            DispatchQueue.main.async { self.onEnd(now.id) }
            look()
        }
    }

    private func open() {
        #if os(iOS)
        try? AVAudioSession.sharedInstance().setCategory(.playAndRecord, mode: .default, options: [.defaultToSpeaker, .allowBluetooth])
        try? AVAudioSession.sharedInstance().setActive(true)
        #endif
        let input = engine.inputNode
        let format = input.outputFormat(forBus: 0)
        guard format.sampleRate > 0, let converter = AVAudioConverter(from: format, to: wanted) else { running = false; return }
        self.converter = converter
        input.removeTap(onBus: 0)
        // The tap runs on the audio thread: it touches nothing of this object's but the
        // queue, and hands over a copy (the engine may use its buffer again). Everything
        // else, the recogniser's request included, is only ever touched on the queue: the
        // request used to be fed from the audio thread while the queue replaced it or let it
        // go (when the microphone stopped, say, as the connection to the Mac was lost in the
        // middle of a recording), and the app could crash.
        input.installTap(onBus: 0, bufferSize: 4096, format: format) { [weak self] buffer, _ in
            guard let self, let copy = Listening.copy(buffer) else { return }
            self.queue.async { self.request?.append(copy); self.heard(copy) }
        }
        engine.prepare()
        do { try engine.start() } catch { input.removeTap(onBus: 0); running = false; return }
        look()
    }

    private func close() {
        // The sound stops first; then what was fed by it.
        engine.inputNode.removeTap(onBus: 0)
        engine.stop()
        task?.cancel(); task = nil
        request?.endAudio(); request = nil
        recent = []
    }

    /// A buffer of the tap, copied.
    static func copy(_ buffer: AVAudioPCMBuffer) -> AVAudioPCMBuffer? {
        guard buffer.frameLength > 0, let copy = AVAudioPCMBuffer(pcmFormat: buffer.format, frameCapacity: buffer.frameLength) else { return nil }
        copy.frameLength = buffer.frameLength
        let from = buffer.audioBufferList, to = copy.mutableAudioBufferList
        let source = UnsafeMutableAudioBufferListPointer(UnsafeMutablePointer(mutating: from)), target = UnsafeMutableAudioBufferListPointer(to)
        for (a, b) in zip(source, target) {
            guard let data = a.mData, let into = b.mData else { return nil }
            memcpy(into, data, Int(min(a.mDataByteSize, b.mDataByteSize)))
        }
        return copy
    }

    /// Start looking for the name afresh: a recogniser's memory of what was said is short.
    private func look() {
        task?.cancel(); task = nil
        request?.endAudio(); request = nil
        guard speechAllowed, !talking else { return }
        let recognizer = SFSpeechRecognizer()
        self.recognizer = recognizer
        guard let recognizer, recognizer.isAvailable else { return }
        let request = SFSpeechAudioBufferRecognitionRequest()
        request.shouldReportPartialResults = true
        // The name is looked for on the phone itself, never at Apple.
        guard recognizer.supportsOnDeviceRecognition else { return }
        request.requiresOnDeviceRecognition = true
        request.contextualStrings = names
        self.request = request
        taskBegan = Date()
        task = recognizer.recognitionTask(with: request) { [weak self] result, error in
            guard let self else { return }
            let text = result?.bestTranscription.formattedString
            self.queue.async {
                guard self.request === request else { return }
                if let text { self.said(text) }
            }
        }
    }

    static func plain(_ text: String) -> String {
        text.folding(options: [.diacriticInsensitive, .caseInsensitive], locale: nil).lowercased()
    }

    /// True when what was understood ends on the name, or holds it in its last words.
    public static func hasName(_ text: String, names: [String]) -> Bool {
        let last = plain(text).split(whereSeparator: { !$0.isLetter && !$0.isNumber }).suffix(6).map(String.init)
        let words = " " + last.joined(separator: " ") + " "
        // Whole words only: "stop" is not heard in "stopwatch", nor "para" in "parallel".
        return names.map(plain).contains { !$0.isEmpty && words.contains(" " + $0 + " ") }
    }

    private func said(_ text: String) {
        if talking { return }
        if running, watchForStop, Listening.hasName(text, names: Listening.stopWords) {
            DispatchQueue.main.async { self.onStop() }
            look()
            return
        }
        guard running, sending == nil, !muted, Listening.hasName(text, names: names) else { return }
        let id = UUID().uuidString
        sending = (id, Date(), Date())
        // What was said with the name goes too; the Mac takes the name off.
        let before = Array(recent.suffix(Int(16_000 * 2.5)))
        DispatchQueue.main.async { self.onHeard(id); self.onSound(id, before) }
    }

    private func heard(_ buffer: AVAudioPCMBuffer) {
        guard running, let converter else { return }
        let capacity = AVAudioFrameCount(Double(buffer.frameLength) * wanted.sampleRate / buffer.format.sampleRate) + 64
        guard let out = AVAudioPCMBuffer(pcmFormat: wanted, frameCapacity: capacity) else { return }
        var given = false
        converter.convert(to: out, error: nil) { _, status in
            if given { status.pointee = .noDataNow; return nil }
            given = true; status.pointee = .haveData; return buffer
        }
        guard out.frameLength > 0, let channel = out.floatChannelData?[0] else { return }
        let samples = Array(UnsafeBufferPointer(start: channel, count: Int(out.frameLength)))
        recent.append(contentsOf: samples)
        if recent.count > keep { recent.removeFirst(recent.count - keep) }
        if var now = sending {
            let loud = sqrt(samples.reduce(0) { $0 + $1 * $1 } / Float(samples.count)) > 0.012
            if loud { now.loud = Date(); sending = now }
            DispatchQueue.main.async { self.onSound(now.id, samples) }
            // Over: as long a quiet as the Mac's pause, or a minute in all. With the Talk
            // button silence ends nothing: the button does, or the longest recording, which
            // the app is told of (what was said until then still goes).
            let cut = talking && Date().timeIntervalSince(now.began) > Listening.longestTalk
            if cut || (!talking && (Date().timeIntervalSince(now.loud) > pause || Date().timeIntervalSince(now.began) > 60)) {
                sending = nil
                talking = false
                DispatchQueue.main.async { self.onEnd(now.id); if cut { self.onCut(now.id) } }
                look()
            }
        } else if Date().timeIntervalSince(taskBegan) > 45 {
            look()
        }
    }
}
