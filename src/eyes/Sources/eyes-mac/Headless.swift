import AVFoundation
import AppCore
import EyesKit
import Foundation

/// A camera that takes no photo: it hands over a picture made here, or the file named in
/// EYES_PHOTO. The checks must not open the Mac's camera.
final class PretendCamera: Camera {
    override func take(_ which: String, _ done: @escaping (Data?, String?) -> Void) {
        if which == "wide" { return done(nil, "This device has no such camera.") }
        if let file = ProcessInfo.processInfo.environment["EYES_PHOTO"], let data = FileManager.default.contents(atPath: file) { return done(data, nil) }
        DispatchQueue.main.async { done(Pictures.jpeg(), nil) }
    }
}

/// A view camera that opens no camera: the same drawn picture, five times a second.
final class PretendViewCamera: ViewCamera {
    private var timer: Timer?
    override func start() {
        guard timer == nil, let drawn = Pictures.jpeg(), let picture = Camera.smaller(drawn, longest: 320) else { return }
        timer = Timer.scheduledTimer(withTimeInterval: 0.2, repeats: true) { [weak self] _ in self?.onView(picture) }
    }
    override func stop() { timer?.invalidate(); timer = nil }
}

/// The pretend phone without a window. It prints what the Mac asks of it, one line each,
/// and takes orders on standard input:
///   answer allow | deny | LABEL     answer the question on the screen
///   sound FILE                      as if FILE (a sound file) had been said after the name
///   target BEARING DISTANCE SURE    as if the person to follow were there
///   pose X Y HEADING TILT
///   switch camera|microphone|messages on|off
///   touch                           a touch on the screen (stops following)
///   talk FILE                       as if FILE (a sound file) had been said with the Talk button
///   open SESSION                    show that session's conversation
///   attend on|off                   "Listen here" and "Stop listening"
///   tell SESSION TEXT               write TEXT to the session with that id
///   choose SESSION                  what is said aloud goes to that session
///   unwatch                         the Stop button of the sign that the Mac watches
///   quit
/// EYES_PAIR="HOST:PORT CODE" pairs first when it is not paired yet.
enum Headless {
    static func run(home: String, platform: Platform) -> Never {
        setvbuf(stdout, nil, _IOLBF, 0)
        let store = UserDefaults(suiteName: "local.claude-droid.eyes-headless-\(getpid())") ?? .standard
        // No microphone in the checks: nothing listens.
        store.set(false, forKey: "microphone")
        // The checks begin with a device that takes part; `attend off` makes it idle.
        store.set(true, forKey: "attending")
        let eyes = Eyes(home: home, platform: platform, store: store, camera: PretendCamera(), viewCamera: PretendViewCamera())
        eyes.setSilent(true)
        eyes.findsPeople = false
        let model = eyes.model
        if model.mac == nil, let pair = ProcessInfo.processInfo.environment["EYES_PAIR"]?.split(separator: " "), pair.count == 2 {
            model.chosen = "typed"; model.typedAddress = String(pair[0]); model.code = String(pair[1])
            model.onPair()
        }
        eyes.start()
        var said: [String: String] = [:]
        func tell(_ key: String, _ line: String) { if said[key] != line { said[key] = line; if !line.isEmpty { print(line) } } }
        Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { _ in
            tell("pair", model.pairNote.isEmpty ? (model.mac.map { "PAIRED \($0)" } ?? "") : "PAIR_FAILED \(model.pairNote)")
            tell("there", model.mac == nil ? "" : (model.there ? "THERE \(model.mac ?? "")" : "AWAY \(model.note)"))
            tell("ask", model.asks.first.map { ask in
                ask.kind == .permission ? "ASK \(ask.id) permission \(ask.tool): \(ask.detail)"
                    : "ASK \(ask.id) question \(ask.questions.map { "\($0.question) [\($0.options.map(\.label).joined(separator: " | "))]" }.joined(separator: " ; "))"
            } ?? (said["ask"] == nil ? "" : "NO_ASK"))
            tell("shown", model.shown.map { "SHOWN \($0.title): \($0.text)" } ?? (said["shown"] == nil ? "" : "NOT_SHOWN"))
            tell("speaking", model.speaking ? "SPEAKING" : "")
            tell("looking", model.looking ? "LOOKING" : "")
            tell("words", model.words.isEmpty ? "" : "WORDS \(model.words)")
            tell("names", model.names.isEmpty ? "" : "NAMES \(model.names.joined(separator: ","))")
            tell("sessions", model.attending ? "SESSIONS \(model.sessions.count)" : "")
            tell("writing", model.writing.isEmpty ? "" : "WRITING \(model.writing)")
            tell("talknote", model.talkNote.isEmpty ? "" : "TALK_FAILED \(model.talkNote)")
            tell("lines", model.picked == nil ? "" : "LINES \(model.lines.count)")
            tell("told", model.toldNote.isEmpty ? "" : "TOLD \(model.toldFailed ? "failed" : "ok"): \(model.toldNote)")
            tell("watched", model.watched ? "WATCHED" : (said["watched"] == nil ? "" : "NOT_WATCHED"))
            tell("following", model.following ? "FOLLOWING" : (said["following"] == nil ? "" : "NOT_FOLLOWING"))
        }
        DispatchQueue.global().async {
            while let line = readLine() {
                let words = line.split(separator: " ").map(String.init)
                DispatchQueue.main.async {
                    switch words.first {
                    case "answer":
                        guard let ask = model.asks.first else { print("NOTHING_TO_ANSWER"); return }
                        let given = words.dropFirst().joined(separator: " ")
                        if ask.kind == .permission { model.onAnswer(ask, given == "allow" ? .allow : .deny) }
                        else { model.onAnswer(ask, .answers(answers: Dictionary(uniqueKeysWithValues: ask.questions.map { ($0.question, given) }))) }
                        print("ANSWERED \(ask.id) \(given)")
                    case "sound":
                        guard let samples = sound(words.dropFirst().joined(separator: " ")) else { print("NO_SOUND"); return }
                        eyes.pretendHeard(samples)
                        print("SENT_SOUND \(samples.count) samples")
                    case "target":
                        let n = words.dropFirst().compactMap(Float.init)
                        if n.count == 3 { eyes.pretendTarget(bearing: n[0], distance: n[1], sure: n[2]) }
                    case "pose":
                        let n = words.dropFirst().compactMap(Float.init)
                        if n.count == 4 { eyes.pretendPose(x: n[0], y: n[1], heading: n[2], tilt: n[3]) }
                    case "switch":
                        guard words.count == 3 else { return }
                        let on = words[2] == "on"
                        switch words[1] { case "camera": model.cameraOn = on; case "microphone": model.microphoneOn = on; case "messages": model.messagesOn = on; default: break }
                        model.onSwitches()
                        print("SWITCHED \(words[1]) \(words[2])")
                    case "talk":
                        guard let samples = sound(words.dropFirst().joined(separator: " ")) else { print("NO_SOUND"); return }
                        eyes.pretendTalk(samples)
                        print("TALKED \(samples.count) samples")
                    case "open":
                        model.sessionsOpen = true
                        model.picked = words.count > 1 ? words[1] : nil
                    case "attend":
                        model.onAttend(words.last == "on")
                        print("ATTENDING \(words.last == "on" ? "on" : "off")")
                    case "tell":
                        guard words.count >= 3 else { return }
                        // No list to pick from in the checks: the session is named.
                        model.sessions.append(DeviceSession(id: words[1], title: words[1], line: "", status: "idle", whyNot: "", chosen: false))
                        model.picked = words[1]; model.writing = words.dropFirst(2).joined(separator: " ")
                        model.onTell()
                    case "choose": model.onChoose(words.count > 1 ? words[1] : ""); print("CHOSE \(words.count > 1 ? words[1] : "-")")
                    case "unwatch": model.onStopWatching(); print("STOPPED_WATCHING")
                    case "touch": if model.following { model.onStopFollowing(); print("TOUCHED") }
                    case "quit": eyes.stop(); exit(0)
                    default: break
                    }
                }
            }
            // Standard input closed: stay until stopped.
        }
        RunLoop.main.run()
        exit(0)
    }

    /// A sound file as samples at 16 kHz, mono.
    static func sound(_ path: String) -> [Float]? {
        guard let file = try? AVAudioFile(forReading: URL(fileURLWithPath: path)),
              let wanted = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 16_000, channels: 1, interleaved: false),
              let source = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: AVAudioFrameCount(file.length)),
              (try? file.read(into: source)) != nil,
              let converter = AVAudioConverter(from: file.processingFormat, to: wanted) else { return nil }
        let capacity = AVAudioFrameCount(Double(source.frameLength) * 16_000 / file.processingFormat.sampleRate) + 1024
        guard let out = AVAudioPCMBuffer(pcmFormat: wanted, frameCapacity: capacity) else { return nil }
        var given = false
        converter.convert(to: out, error: nil) { _, status in
            if given { status.pointee = .endOfStream; return nil }
            given = true; status.pointee = .haveData; return source
        }
        guard let channel = out.floatChannelData?[0] else { return nil }
        return Array(UnsafeBufferPointer(start: channel, count: Int(out.frameLength)))
    }
}
