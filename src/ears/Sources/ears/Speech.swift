import AVFoundation
import AppKit
import Carbon.HIToolbox
import CoreAudio
import FluidAudio
import Foundation

// MARK: speech-to-text

/// A speech model the ears can use. All of them run on this Mac through the same library and
/// are downloaded the first time they are chosen.
struct SpeechModel {
    let id: String              // the name in the config file
    let version: AsrModelVersion
    let name: String
    let about: String

    static let all: [SpeechModel] = [
        SpeechModel(id: "parakeet-v3", version: .v3, name: "Parakeet v3",
                    about: "25 European languages · about 460 MB · the default, and the one Droid Ears is tested with"),
        SpeechModel(id: "parakeet-ultra", version: .ultra, name: "Parakeet Ultra",
                    about: "25 European languages · its makers measure it as more accurate than v3 at the same speed"),
        SpeechModel(id: "parakeet-redux", version: .redux, name: "Parakeet Redux",
                    about: "25 European languages · smallest download, about 220 MB · needs macOS 15"),
        SpeechModel(id: "phonon-2.5", version: .phonon25, name: "Phonon 2.5",
                    about: "25 languages · about 290 MB · needs macOS 15"),
        SpeechModel(id: "bark-3-clean", version: .bark3Clean, name: "Bark 3.0 Clean",
                    about: "English only · leaves out “uh”, false starts and repeated words · needs macOS 15"),
        SpeechModel(id: "bark-3", version: .bark3, name: "Bark 3.0",
                    about: "English only · word for word · needs macOS 15"),
        SpeechModel(id: "parakeet-v2", version: .v2, name: "Parakeet v2", about: "English only"),
        SpeechModel(id: "parakeet-110m", version: .tdtCtc110m, name: "Parakeet 110M",
                    about: "English only · small and fast"),
    ]
    static let standard = all[0]
    static func named(_ id: String?) -> SpeechModel { all.first { $0.id == id } ?? standard }

    /// Where its files live. DROID_EARS_MODELS points that elsewhere (to try a first download
    /// without touching the shared copy).
    var folder: URL {
        let usual = AsrModels.defaultCacheDirectory(for: version)
        if let other = ProcessInfo.processInfo.environment["DROID_EARS_MODELS"], !other.isEmpty {
            return URL(fileURLWithPath: other).appendingPathComponent(usual.lastPathComponent)
        }
        return usual
    }
    /// Its files are complete on this Mac (nothing has to be downloaded).
    var installed: Bool { AsrModels.modelsExist(at: folder, version: version) }
}

/// Shown in the preview box and the menu.
var speechModelName = SpeechModel.standard.name + " · on this Mac"

/// The chosen speech model, loaded on first use and dropped again after a while without use.
actor Transcriber {
    private(set) var model: SpeechModel
    init(model: SpeechModel = .standard) { self.model = model }

    /// Switch to another model; it is loaded (and downloaded, if missing) on the next use.
    func use(_ other: SpeechModel) {
        if other.id != model.id { model = other; asr = nil }
    }

    private var asr: AsrManager?
    private var lastUse = Date()
    /// The loading under way, for the model of that id: whoever asks meanwhile waits for the
    /// same one (each would otherwise load a copy of its own, hundreds of MB each).
    private var loading: (id: String, task: Task<AsrManager, Error>)?

    /// Load the model, downloading it first when it is missing. `progress` gets the download's
    /// state (called on any queue).
    func load(progress: ProgressHandler? = nil) async throws {
        if asr != nil { return }
        let chosen = model
        if loading?.id != chosen.id {
            loading = (chosen.id, Task {
                let started = Date()
                if !chosen.installed { print("speech model \(chosen.name) not on this Mac yet — downloading it") }
                let models = try await AsrModels.downloadAndLoad(to: chosen.folder, version: chosen.version, progressHandler: progress)
                let manager = AsrManager(config: .default)
                try await manager.loadModels(models)
                print(String(format: "speech model ready: %@ (%.1fs)", chosen.name, Date().timeIntervalSince(started)))
                return manager
            })
        }
        guard let task = loading?.task else { return }
        do {
            let manager = try await task.value
            if loading?.id == chosen.id { loading = nil }
            // Another model was chosen meanwhile: that one is loaded on its next use.
            if model.id == chosen.id, asr == nil { asr = manager; lastUse = Date() }
        } catch {
            if loading?.id == chosen.id { loading = nil }
            throw error
        }
    }

    /// Text for 16 kHz mono samples; "" when nothing was understood.
    func transcribe(_ samples: [Float]) async -> String {
        do {
            try await load()
            guard let asr else { return "" }
            lastUse = Date()
            // The model wants at least about a second of sound.
            var padded = samples
            if padded.count < 17600 { padded += [Float](repeating: 0, count: 17600 - padded.count) }
            // A fresh decoder state each time: every pass reads its sound from the start.
            var state = TdtDecoderState.make(decoderLayers: await asr.decoderLayerCount)
            return try await asr.transcribe(padded, decoderState: &state).text
                .trimmingCharacters(in: .whitespacesAndNewlines)
        } catch {
            print("ERROR: transcription failed: \(error.localizedDescription)")
            return ""
        }
    }

    func transcribe(file: URL) async throws -> String {
        try await load()
        guard let asr else { return "" }
        var state = TdtDecoderState.make(decoderLayers: await asr.decoderLayerCount)
        return try await asr.transcribe(file, decoderState: &state).text
    }

    /// Free the model's memory when it has not been used for `seconds`.
    func unloadIfIdle(_ seconds: Double) {
        if asr != nil, Date().timeIntervalSince(lastUse) > seconds {
            asr = nil
            print("speech model unloaded (idle)")
        }
    }
}
