import AVFoundation
import AppCore
import FluidAudio
import Foundation
import Security

// MARK: the voice phones read answers in
//
// A phone's own voice is the system's, and sounds it. This Mac makes a better one and the
// core sends it to the phone as sound, sentence by sentence (see phone-link's `voice`): with
// Kokoro on this Mac (the default: free, and nothing leaves the Mac), or with the user's own
// ElevenLabs or OpenAI account. Whenever none can be made, the phone uses its own voice.

/// The keys of the user's own accounts with a voice service: kept in the macOS Keychain
/// only, never in the config file, and never written to the log.
enum VoiceKeys {
    static let service = "Droid Ears voice"

    private static func query(_ source: String) -> [String: Any] {
        [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service, kSecAttrAccount as String: source]
    }

    static func get(_ source: String) -> String? {
        var query = query(source)
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var found: AnyObject?
        guard SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess, let data = found as? Data,
              let key = String(data: data, encoding: .utf8), !key.isEmpty else { return nil }
        return key
    }

    /// Answers "" or what went wrong.
    static func set(_ source: String, _ key: String) -> String {
        forget(source)
        var item = query(source)
        item[kSecValueData as String] = Data(key.utf8)
        item[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlock
        item[kSecAttrLabel as String] = "Droid Ears: \(VoiceSource.named(source).name) key"
        let status = SecItemAdd(item as CFDictionary, nil)
        return status == errSecSuccess ? "" : "The Keychain did not keep it (\(status))."
    }

    static func forget(_ source: String) { SecItemDelete(query(source) as CFDictionary) }
}

/// The sources Settings offers, in its order.
struct VoiceSource {
    let id: String
    let name: String
    /// The voices offered for a language: (id, how it is shown). Empty: typed in.
    let voices: (String) -> [(String, String)]
    var needsKey: Bool { id == "elevenlabs" || id == "openai" }

    static let kokoroEnglish: [(String, String)] = [
        ("af_heart", "Heart — American, woman"), ("af_bella", "Bella — American, woman"), ("af_nicole", "Nicole — American, woman, soft"),
        ("af_sarah", "Sarah — American, woman"), ("am_michael", "Michael — American, man"), ("am_fenrir", "Fenrir — American, man"),
        ("am_puck", "Puck — American, man"), ("bf_emma", "Emma — British, woman"), ("bf_isabella", "Isabella — British, woman"),
        ("bm_george", "George — British, man"), ("bm_fable", "Fable — British, man"),
    ]
    static let kokoroSpanish: [(String, String)] = [("ef_dora", "Dora — woman"), ("em_alex", "Alex — man"), ("em_santa", "Santa — man")]
    /// OpenAI's own voices; marin and cedar are the ones it calls the most natural.
    static let openAIVoices: [(String, String)] = ["marin", "cedar", "coral", "sage", "alloy", "ash", "ballad", "echo", "fable", "nova", "onyx", "shimmer", "verse"]
        .map { ($0, $0.prefix(1).uppercased() + $0.dropFirst()) }

    static let all: [VoiceSource] = [
        VoiceSource(id: "kokoro", name: "Kokoro on this Mac", voices: { $0 == "es" ? kokoroSpanish : kokoroEnglish }),
        VoiceSource(id: "elevenlabs", name: "ElevenLabs", voices: { _ in [] }),
        VoiceSource(id: "openai", name: "OpenAI", voices: { _ in openAIVoices }),
        VoiceSource(id: "phone", name: "The phone's own voice", voices: { _ in [] }),
    ]
    static func named(_ id: String) -> VoiceSource { all.first { $0.id == id } ?? all[0] }
}

/// Kokoro-82M on this Mac, through FluidAudio (Core ML). Its files are downloaded the first
/// time it is used, into the app's data folder (models/), and loaded only while it is used.
actor Kokoro {
    static let folder = URL(fileURLWithPath: dataHome + "/models")
    /// Written once everything Kokoro needs is downloaded: until then it is not used.
    static var marker: URL { folder.appendingPathComponent("kokoro.ready") }
    static var installed: Bool { FileManager.default.fileExists(atPath: marker.path) }
    /// What is downloaded, as Settings says it.
    static let size = "100 MB"

    private var managers: [String: KokoroAneManager] = [:]
    private var downloading: Task<Void, Never>?
    private var lastUse = Date()

    /// Download it (when missing) without waiting: `progress` hears 0 to 1, then `done` an
    /// empty problem or what went wrong. Asked again while it runs, nothing new starts.
    func download(progress: @escaping @Sendable (Double) -> Void, done: @escaping @Sendable (String) -> Void) {
        if Kokoro.installed { done(""); return }
        if downloading != nil { return }
        downloading = Task {
            do {
                print("VOICE: downloading Kokoro into \(Kokoro.folder.path)")
                try FileManager.default.createDirectory(at: Kokoro.folder, withIntermediateDirectories: true)
                // English and Spanish share one set of model files; the rest (English
                // pronunciation, the Spanish word list) is small and comes as each is loaded.
                try await KokoroAneResourceDownloader.ensureModels(variant: .english, directory: Kokoro.folder) { state in
                    progress(min(0.95, state.fractionCompleted * 0.95))
                }
                for variant in [KokoroAneVariant.english, .spanish] {
                    let manager = KokoroAneManager(variant: variant, directory: Kokoro.folder)
                    try await manager.initialize()
                    managers[variant == .spanish ? "es" : "en"] = manager
                }
                try Data("\(Date())\n".utf8).write(to: Kokoro.marker)
                progress(1)
                print("VOICE: Kokoro is on this Mac")
                done("")
            } catch {
                print("VOICE: Kokoro could not be downloaded: \(error.localizedDescription)")
                done("Kokoro could not be downloaded: \(error.localizedDescription)")
            }
            downloading = nil
        }
    }

    /// One sentence as 24 kHz samples.
    func make(language: String, voice: String, text: String) async throws -> [Float] {
        let spanish = language == "es"
        let known = spanish ? VoiceSource.kokoroSpanish.map(\.0) + KokoroAneConstants.spanishVoices : KokoroAneConstants.englishVoices
        let voice = known.contains(voice) ? voice : (spanish ? KokoroAneConstants.defaultVoiceSpanish : KokoroAneConstants.defaultVoice)
        let key = spanish ? "es" : "en"
        let manager: KokoroAneManager
        if let loaded = managers[key] { manager = loaded } else {
            let started = Date()
            manager = KokoroAneManager(variant: spanish ? .spanish : .english, directory: Kokoro.folder)
            try await manager.initialize()
            managers[key] = manager
            print(String(format: "VOICE: Kokoro (%@) loaded in %.1fs", key, Date().timeIntervalSince(started)))
        }
        lastUse = Date()
        let samples = try await manager.synthesizeDetailed(text: text, voice: voice).samples
        lastUse = Date()
        unloadLater()
        return samples
    }

    /// Its memory is given back after ten minutes without use.
    private func unloadLater() {
        let asked = lastUse
        Task {
            try? await Task.sleep(nanoseconds: 600_000_000_000)
            guard lastUse == asked, !managers.isEmpty else { return }
            for manager in managers.values { await manager.cleanup() }
            managers = [:]
            print("VOICE: Kokoro unloaded (idle)")
        }
    }
}

/// What makes the Mac's voice, for the core (one sentence at a time, on its own thread) and
/// for "Try it" in Settings.
final class MacVoice: VoiceMaker, @unchecked Sendable {
    static let shared = MacVoice()
    let kokoro = Kokoro()
    /// What Settings says of Kokoro's download: nothing, a fraction while it runs, a problem.
    private let lock = NSLock()
    private var _downloaded: Double = -1
    private var _problem = ""
    var downloaded: Double { lock.lock(); defer { lock.unlock() }; return _downloaded }
    var problem: String { lock.lock(); defer { lock.unlock() }; return _problem }
    /// Told on the main thread whenever the download moves on.
    var onChange: () -> Void = {}

    func startDownload() {
        let changed: @Sendable (Double, String) -> Void = { [weak self] fraction, problem in
            guard let self else { return }
            self.lock.lock(); self._downloaded = fraction; self._problem = problem; self.lock.unlock()
            DispatchQueue.main.async { self.onChange() }
        }
        Task { await kokoro.download(progress: { changed($0, "") }, done: { problem in changed(problem.isEmpty ? 1 : -1, problem) }) }
    }

    /// The core's call: blocks its thread until the sound is there.
    func make(source: String, language: String, voice: String, text: String) -> MadeVoice {
        let box = Box<MadeVoice>()
        let done = DispatchSemaphore(value: 0)
        Task.detached { box.value = await self.made(source: source, language: language, voice: voice, text: text); done.signal() }
        if done.wait(timeout: .now() + 60) == .timedOut { return MadeVoice(sound: Data(), rate: 0, problem: "the voice took over a minute") }
        return box.value ?? MadeVoice(sound: Data(), rate: 0, problem: "no voice was made")
    }

    final class Box<Value>: @unchecked Sendable { var value: Value? }

    func made(source: String, language: String, voice: String, text: String) async -> MadeVoice {
        let began = Date()
        let result: MadeVoice
        switch source {
        case "kokoro":
            guard Kokoro.installed else {
                startDownload()
                let fraction = downloaded
                return MadeVoice(sound: Data(), rate: 0, problem: fraction >= 0 ? "Kokoro is still being downloaded (\(Int(fraction * 100))%)" : "Kokoro is not on this Mac yet; it is being downloaded")
            }
            do {
                let samples = try await kokoro.make(language: language, voice: voice, text: text)
                result = MadeVoice(sound: MacVoice.pcm(samples), rate: 24_000, problem: "")
            } catch { result = MadeVoice(sound: Data(), rate: 0, problem: "Kokoro: \(error.localizedDescription)") }
        case "elevenlabs", "openai":
            guard let key = VoiceKeys.get(source) else { return MadeVoice(sound: Data(), rate: 0, problem: "no \(VoiceSource.named(source).name) key is saved") }
            result = await MacVoice.service(source, key: key, language: language, voice: voice, text: text)
        default:
            return MadeVoice(sound: Data(), rate: 0, problem: "the phone's own voice was chosen")
        }
        if result.problem.isEmpty {
            print(String(format: "VOICE: %@ made %.1fs of %@ in %.2fs", source, Double(result.sound.count / 2) / Double(max(result.rate, 1)), language, Date().timeIntervalSince(began)))
        }
        return result
    }

    /// 16-bit little-endian samples.
    static func pcm(_ samples: [Float]) -> Data {
        var data = Data(capacity: samples.count * 2)
        for sample in samples {
            let value = Int16(max(-1, min(1, sample)) * 32767).littleEndian
            withUnsafeBytes(of: value) { data.append(contentsOf: $0) }
        }
        return data
    }

    /// One sentence from the user's own account. Both services answer 24 kHz 16-bit mono
    /// when asked for "pcm". The key goes in a header only; it is never logged.
    static func service(_ source: String, key: String, language: String, voice: String, text: String) async -> MadeVoice {
        var request: URLRequest
        switch source {
        case "elevenlabs":
            let voiceId = voice.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? voice
            request = URLRequest(url: URL(string: "https://api.elevenlabs.io/v1/text-to-speech/\(voiceId)?output_format=pcm_24000")!)
            request.setValue(key, forHTTPHeaderField: "xi-api-key")
            // Flash: its fastest model that speaks both languages.
            request.httpBody = try? JSONSerialization.data(withJSONObject: ["text": text, "model_id": "eleven_flash_v2_5", "language_code": language])
        default:
            request = URLRequest(url: URL(string: "https://api.openai.com/v1/audio/speech")!)
            request.setValue("Bearer \(key)", forHTTPHeaderField: "Authorization")
            request.httpBody = try? JSONSerialization.data(withJSONObject: [
                "model": "gpt-4o-mini-tts", "input": text, "voice": voice, "response_format": "pcm",
                "instructions": language == "es" ? "Speak in natural, warm Spanish from Spain, at an easy pace." : "Speak in natural, warm English, at an easy pace.",
            ])
        }
        request.httpMethod = "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.timeoutInterval = 20
        let name = VoiceSource.named(source).name
        do {
            let (data, response) = try await URLSession.shared.data(for: request)
            let status = (response as? HTTPURLResponse)?.statusCode ?? 0
            guard status == 200 else {
                // What the service says is wrong, short; never the request (it holds the key).
                let said = String(data: data.prefix(300), encoding: .utf8)?.replacingOccurrences(of: "\n", with: " ") ?? ""
                return MadeVoice(sound: Data(), rate: 0, problem: "\(name) answered \(status): \(said)")
            }
            return MadeVoice(sound: data.count % 2 == 0 ? data : data.dropLast(), rate: 24_000, problem: "")
        } catch {
            return MadeVoice(sound: Data(), rate: 0, problem: "\(name) could not be reached: \(error.localizedDescription)")
        }
    }

    // MARK: Try it

    private let engine = AVAudioEngine()
    private let player = AVAudioPlayerNode()

    static let samples = ["Hello! This is how Claude's answers sound on your phone.", "¡Hola! Así suenan las respuestas de Claude en tu teléfono."]

    /// Play the samples on this Mac in the voice chosen, and have every phone that is
    /// there say them. Answers what happened, in a sentence, on the main thread.
    func tryIt(done: @escaping (String) -> Void) {
        let phones = devicesList(now: Date().timeIntervalSince1970).filter(\.here)
        for phone in phones { for text in MacVoice.samples { _ = deviceSpeak(key: phone.key, text: text) } }
        let sent = phones.isEmpty ? "No phone is connected now." : "Sent to \(phones.map(\.name).joined(separator: ", "))."
        Task.detached {
            var problem = ""
            var buffers: [AVAudioPCMBuffer] = []
            for text in MacVoice.samples {
                let plan = voicePlan(text: text)
                if plan.source == "phone" { problem = "The phone's own voice was chosen: nothing is made on this Mac."; break }
                for sentence in plan.sentences {
                    let made = await self.made(source: plan.source, language: plan.language, voice: plan.voice, text: sentence)
                    if !made.problem.isEmpty { problem = made.problem; break }
                    if let buffer = MacVoice.buffer(made.sound, rate: Double(made.rate)) { buffers.append(buffer) }
                }
                if !problem.isEmpty { break }
            }
            let outcome = problem, made = Box<[AVAudioPCMBuffer]>()
            made.value = buffers
            DispatchQueue.main.async {
                if outcome.isEmpty { self.play(made.value ?? []) }
                let here = outcome.isEmpty ? "Played on this Mac." : outcome.hasSuffix(".") ? outcome : outcome + " — the phones use their own voice."
                done("\(here) \(sent)")
            }
        }
    }

    private func play(_ buffers: [AVAudioPCMBuffer]) {
        guard let format = buffers.first?.format else { return }
        if !engine.attachedNodes.contains(player) { engine.attach(player) } else { engine.disconnectNodeOutput(player) }
        engine.connect(player, to: engine.mainMixerNode, format: format)
        try? engine.start()
        player.stop()
        for buffer in buffers { player.scheduleBuffer(buffer) }
        player.play()
    }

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

    /// For `ears voice OUT TEXT`: the text in the voice chosen, as a WAV file. Answers "" or
    /// what went wrong. Waits for a download, unlike the phones.
    func write(_ text: String, to path: String) async -> String {
        let plan = voicePlan(text: text)
        if plan.source == "kokoro", !Kokoro.installed {
            let finished = DispatchSemaphore(value: 0)
            let box = Box<String>()
            await kokoro.download(progress: { print(String(format: "DOWNLOADING %.0f%%", $0 * 100)) }, done: { box.value = $0; finished.signal() })
            await withCheckedContinuation { (go: CheckedContinuation<Void, Never>) in DispatchQueue.global().async { finished.wait(); go.resume() } }
            if let problem = box.value, !problem.isEmpty { return problem }
        }
        var sound = Data()
        for sentence in plan.sentences {
            let began = Date()
            let made = await made(source: plan.source, language: plan.language, voice: plan.voice, text: sentence)
            guard made.problem.isEmpty else { return made.problem }
            print(String(format: "SENTENCE %.2fs %@ %@: %@", Date().timeIntervalSince(began), plan.language, plan.voice, sentence))
            sound += made.sound
        }
        var wav = Data("RIFF".utf8)
        func le<T: FixedWidthInteger>(_ value: T) { withUnsafeBytes(of: value.littleEndian) { wav.append(contentsOf: $0) } }
        le(UInt32(36 + sound.count)); wav += Data("WAVEfmt ".utf8)
        le(UInt32(16)); le(UInt16(1)); le(UInt16(1)); le(UInt32(24_000)); le(UInt32(48_000)); le(UInt16(2)); le(UInt16(16))
        wav += Data("data".utf8); le(UInt32(sound.count)); wav += sound
        do { try wav.write(to: URL(fileURLWithPath: path)) } catch { return error.localizedDescription }
        return ""
    }
}
