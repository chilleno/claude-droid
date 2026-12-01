import AVFoundation
import CoreAudio
import DroidCore
import Foundation

/// An output the Mac can play through.
struct SoundOutput: Identifiable, Equatable {
    /// The system's lasting name for it; "" stands for "whatever the Mac is using".
    let id: String
    let name: String
}

/// The sound this Mac makes for a reaction: which set of sounds, how loud, through which
/// output. All three are chosen in Settings > Notifications.
/// - `mac_sound_set`: beeps (the app's own droid-like ones, the default), system (the Mac's
///   alert sounds), files (the user's own, from the sounds folder)
/// - `mac_volume`: 0 to 100
/// - `mac_output`: an output's id; empty: the Mac's current output
enum MacSound {
    /// The Mac's own alert sounds, one per reaction.
    private static let system: [String: String] = [
        "done": "Glass", "yes": "Hero", "no": "Basso", "permission": "Ping", "question": "Funk", "idle": "Tink",
        "hello": "Blow", "goodbye": "Bottle", "prompt": "Pop", "error": "Sosumi", "agent-start": "Morse",
        "agent-done": "Purr", "compact": "Submarine", "working": "Tink",
    ]
    static let fileKinds = ["wav", "aiff", "aif", "m4a", "mp3", "caf"]

    /// Where the user's own sounds go: one file per reaction, named after it ("done.wav").
    static var folder: String { dataHome + "/sounds" }

    /// The user's own file for a reaction, when there is one.
    static func ownFile(_ event: String) -> URL? {
        fileKinds.map { URL(fileURLWithPath: "\(folder)/\(event).\($0)") }.first { FileManager.default.fileExists(atPath: $0.path) }
    }

    private static func make(_ event: String, set: String) -> AVAudioPlayer? {
        switch set {
        case "system":
            if let name = system[event], let player = try? AVAudioPlayer(contentsOf: URL(fileURLWithPath: "/System/Library/Sounds/\(name).aiff")) { return player }
        case "files":
            if let file = ownFile(event), let player = try? AVAudioPlayer(contentsOf: file) { return player }
        default: break
        }
        // The app's own sound: also when the chosen set has nothing for this reaction.
        return try? AVAudioPlayer(data: DroidBeeps.wav(event))
    }

    private static var player: AVAudioPlayer?

    /// Play the reaction's sound once, as the settings say. A sound still playing is cut
    /// short by the next.
    static func play(_ event: String, settings: SettingsFile) {
        guard let next = make(event, set: settings.get(key: "mac_sound_set") ?? "beeps") else {
            print("MAC: no sound could be made for \(event)")
            return
        }
        next.volume = Float(max(0, min(100, Double(settings.get(key: "mac_volume") ?? "") ?? 70))) / 100
        // A chosen output that is not there (headphones unplugged): the Mac's own choice.
        if let wanted = settings.get(key: "mac_output"), !wanted.isEmpty, outputs().contains(where: { $0.id == wanted }) {
            next.currentDevice = wanted
        }
        player?.stop()
        player = next
        next.play()
    }

    /// Everything the Mac can play through right now.
    static func outputs() -> [SoundOutput] {
        var address = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyDevices, mScope: kAudioObjectPropertyScopeGlobal,
                                                 mElement: kAudioObjectPropertyElementMain)
        var size: UInt32 = 0
        guard AudioObjectGetPropertyDataSize(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size) == noErr else { return [] }
        var devices = [AudioDeviceID](repeating: 0, count: Int(size) / MemoryLayout<AudioDeviceID>.size)
        guard AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size, &devices) == noErr else { return [] }
        func text(_ device: AudioDeviceID, _ selector: AudioObjectPropertySelector) -> String? {
            var address = AudioObjectPropertyAddress(mSelector: selector, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
            var value: Unmanaged<CFString>?
            var size = UInt32(MemoryLayout<Unmanaged<CFString>?>.size)
            guard AudioObjectGetPropertyData(device, &address, 0, nil, &size, &value) == noErr, let value else { return nil }
            return value.takeRetainedValue() as String
        }
        var out: [SoundOutput] = []
        for device in devices {
            // Only what has channels to play through.
            var streams = AudioObjectPropertyAddress(mSelector: kAudioDevicePropertyStreamConfiguration, mScope: kAudioDevicePropertyScopeOutput,
                                                     mElement: kAudioObjectPropertyElementMain)
            var bytes: UInt32 = 0
            guard AudioObjectGetPropertyDataSize(device, &streams, 0, nil, &bytes) == noErr, bytes > 0 else { continue }
            let buffers = UnsafeMutableRawPointer.allocate(byteCount: Int(bytes), alignment: MemoryLayout<AudioBufferList>.alignment)
            defer { buffers.deallocate() }
            guard AudioObjectGetPropertyData(device, &streams, 0, nil, &bytes, buffers) == noErr else { continue }
            let list = UnsafeMutableAudioBufferListPointer(buffers.assumingMemoryBound(to: AudioBufferList.self))
            guard list.reduce(0, { $0 + Int($1.mNumberChannels) }) > 0 else { continue }
            // The system's own stand-in devices are not something to choose.
            if let id = text(device, kAudioDevicePropertyDeviceUID), let name = text(device, kAudioObjectPropertyName),
               !name.hasPrefix("CADefaultDeviceAggregate") {
                out.append(SoundOutput(id: id, name: name))
            }
        }
        return out
    }
}
