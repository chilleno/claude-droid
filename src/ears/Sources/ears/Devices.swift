import AppCore
import Foundation

// MARK: phones (Droid Eyes)
//
// What a phone hears after its name comes here as sound. This Mac understands it with its
// own speech model, shows the words on the phone, and hands them to a Claude session as a
// message; the phone is told where they went. Claude answers on the phone with
// `phonectl say` and `phonectl show`.
//
// A phone makes no words of its own: while it sends, the words so far come from here too,
// made as this Mac's preview box makes them (see `preview`).

final class Devices {
    private unowned let ears: Ears
    private var looked = Date.distantPast
    private var previewed = Date.distantPast
    private var busy = false
    /// A look for live words is under way, off the main thread (it reads what the phones sent
    /// and hands it over from the core): the next waits for it.
    private var previewing = false
    private let previews = DispatchQueue(label: "device-previews", qos: .userInitiated)
    private var following = ""
    /// "Follow me": the droid this app holds, going by the phone that rides on it.
    private lazy var followMe = FollowMe(host: ears.droid.host)

    /// The app's voice history: what is dictated on a phone is kept there too. Nothing in
    /// the checks, which have no app.
    static var history: HistoryFile?

    init(ears: Ears) { self.ears = ears; Devices.history = ears.history }

    /// Called a few times a second; looks twice a second, and only while receiving is on.
    func poll() {
        guard ears.remote.isOn else { return }
        // The live words are looked at more often: the core says when a pass is due.
        if !previewing, Date().timeIntervalSince(previewed) >= 0.2 {
            previewed = Date()
            previewing = true
            let (names, transcriber) = (ears.names, ears.transcriber)
            previews.async { [weak self] in
                Devices.preview(names: names, transcriber: transcriber)
                DispatchQueue.main.async { self?.previewing = false }
            }
        }
        guard Date().timeIntervalSince(looked) >= 0.5 else { return }
        looked = Date()
        // "Follow me": asked for with droidctl, steered by the core with the droid this app holds.
        let follow = followMe
        DispatchQueue.global().async { [weak self] in
            let state = follow.sync()
            DispatchQueue.main.async { if let self, state != self.following { self.following = state; if !state.isEmpty { print("DEVICE: follow \(state)") } } }
        }
        guard !busy else { return }
        let said = devicesSaid()
        guard !said.isEmpty else { return }
        busy = true
        let (names, transcriber) = (ears.names, ears.transcriber)
        Task {
            for one in said { _ = await Devices.take(one, names: names, transcriber: transcriber, hand: true) }
            DispatchQueue.main.async { [weak self] in self?.busy = false }
        }
    }

    /// While a phone sends: what it sent so far, understood by the speech model every moment,
    /// as the Mac's own preview box does it, and the words so far shown there. `shown` hears
    /// each time words went to a phone (the device's key, the words).
    static func preview(names: [String], transcriber: Transcriber, shown: @escaping (String, String) -> Void = { _, _ in }) {
        for job in devicePreviewsDue(now: ProcessInfo.processInfo.systemUptime) {
            Task {
                let text = await transcriber.transcribe(job.samples)
                let sent = devicePreviewHeard(key: job.key, id: job.id, pass: job.pass, settled: job.settled, text: text, names: names)
                if !sent.isEmpty { shown(job.key, sent) }
            }
        }
    }

    /// The words of a whole recording, as this Mac's own dictation makes them: the name off
    /// when it was said after the name, the word fixes, and the same translation (words not
    /// in the language to translate from stay as said).
    static func words(_ heard: String, afterName: Bool, names: [String], device: String) async -> String {
        let made = deviceFinalWords(transcript: heard, afterName: afterName, names: names)
        guard !made.from.isEmpty else { return made.text }
        print("DEVICE: \(device) translating \(made.from)-\(made.to)")
        let translation = await Translator.translate(made.text, from: made.from, to: made.to)
        return deviceTranslated(said: made.text, translation: translation)
    }

    /// Understand what one phone heard, show it there, and (with `hand`) give it to the
    /// session phones talk to. Answers the words.
    static func take(_ said: DeviceSaid, names: [String], transcriber: Transcriber, hand: Bool) async -> String {
        if said.dictation { return await dictated(said, transcriber: transcriber) }
        let heard = await transcriber.transcribe(said.samples)
        let text = await words(heard, afterName: true, names: names, device: said.name)
        print("DEVICE: \(said.name) heard \(said.samples.count / 16000) s: \(text.isEmpty ? "(nothing)" : "\(text.count) characters")")
        guard !text.isEmpty else {
            _ = deviceWords(key: said.key, id: said.id, text: "")
            _ = deviceShow(key: said.key, title: "Not understood", text: "Say the name again, then what you want.", seconds: 6, notice: "error")
            return ""
        }
        _ = deviceWords(key: said.key, id: said.id, text: text)
        guard hand else { return text }
        let handed = deviceSaid(key: said.key, name: said.name, place: said.place, text: text)
        _ = deviceWords(key: said.key, id: said.id, text: "")
        // A passing notice over the phone's screen; what was not sent stays there to be read.
        if handed.problem.isEmpty { _ = deviceShow(key: said.key, title: handed.waits ? "Goes to \(handed.session) once Claude is idle" : "Sent to \(handed.session)", text: text, seconds: 8, notice: "info") }
        else { _ = deviceShow(key: said.key, title: "Not sent", text: handed.problem + "\n\n" + text, seconds: 15, notice: "") }
        return text
    }

    /// What was said with a phone's Talk button: understood as this Mac's own dictation is
    /// — the same speech model, the same word fixes, the same translation — and given back
    /// to the phone, where the user reads it and sends it. It goes to no session from here,
    /// and it is kept in the voice history like anything else that was dictated.
    static func dictated(_ said: DeviceSaid, transcriber: Transcriber) async -> String {
        guard said.samples.count > 16000 / 4 else {
            _ = deviceDictated(key: said.key, id: said.id, text: "", problem: "Nothing was heard. Hold the phone closer and try again.")
            return ""
        }
        let heard = await transcriber.transcribe(said.samples)
        print("DEVICE: \(said.name) dictated \(said.samples.count / 16000) s: \(heard.isEmpty ? "(nothing)" : "\(heard.count) characters")")
        let text = await words(heard, afterName: false, names: [], device: said.name)
        guard !text.isEmpty else {
            _ = deviceDictated(key: said.key, id: said.id, text: "", problem: "Nothing was understood. Try again.")
            return ""
        }
        history?.add(text: text, time: Date().timeIntervalSince1970)
        _ = deviceDictated(key: said.key, id: said.id, text: text, problem: "")
        return text
    }
}
