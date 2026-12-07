import DroidCore
import Foundation

// MARK: phones (Droid Eyes)
//
// What a phone hears after its name comes here as sound. This Mac understands it with its
// own speech model, shows the words on the phone, and hands them to a Claude session as a
// message; the phone is told where they went. Claude answers on the phone with
// `droidctl device say` and `droidctl device show`.

final class Devices {
    private unowned let ears: Ears
    private var looked = Date.distantPast
    private var busy = false
    private var following = ""
    /// "Follow me": the droid this app holds, going by the phone that rides on it.
    private lazy var followMe = FollowMe(host: ears.droid.host)

    init(ears: Ears) { self.ears = ears }

    /// Called a few times a second; looks twice a second, and only while receiving is on.
    func poll() {
        guard ears.remote.isOn, Date().timeIntervalSince(looked) >= 0.5 else { return }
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

    /// Understand what one phone heard, show it there, and (with `hand`) give it to the
    /// session phones talk to. Answers the words.
    static func take(_ said: DeviceSaid, names: [String], transcriber: Transcriber, hand: Bool) async -> String {
        let heard = await transcriber.transcribe(said.samples)
        let text = withoutName(transcript: heard, names: names).trimmingCharacters(in: .whitespacesAndNewlines)
        print("DEVICE: \(said.name) heard \(said.samples.count / 16000) s: \(text.isEmpty ? "(nothing)" : "\(text.count) characters")")
        guard !text.isEmpty else {
            _ = deviceWords(key: said.key, id: said.id, text: "")
            _ = deviceShow(key: said.key, title: "Not understood", text: "Say the name again, then what you want.", seconds: 6)
            return ""
        }
        _ = deviceWords(key: said.key, id: said.id, text: text)
        guard hand else { return text }
        let handed = deviceSaid(name: said.name, place: said.place, text: text)
        _ = deviceWords(key: said.key, id: said.id, text: "")
        if handed.problem.isEmpty { _ = deviceShow(key: said.key, title: "Sent to \(handed.session)", text: text, seconds: 8) }
        else { _ = deviceShow(key: said.key, title: "Not sent", text: handed.problem + "\n\n" + text, seconds: 15) }
        return text
    }
}
