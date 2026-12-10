import AppCore
import Foundation

// MARK: talking and writing to a session
//
// The Talk button (a recording the Mac turns into words, which land in the box to be read
// before they are sent), and the messages written for a session.

extension Eyes {
    func wireTalk() {
        model.onTalkDown = { [unowned self] in
            if model.talking { talkBegan = false; return }
            guard model.attending, model.there, !model.understanding else { return }
            guard listening.isRunning else {
                model.talkNote = model.microphoneOn ? "The microphone is not allowed for Droid Eyes (the phone's Settings › Droid Eyes)." : "The microphone is switched off here (the gear above)."
                return
            }
            voice.hush()
            let id = UUID().uuidString
            link.dictate(id: id)
            guard listening.talk(id) else { return }
            talkId = id; talkDown = Date(); talkBegan = true
            model.talking = true; model.talkWords = ""; model.talkNote = ""
        }
        model.onTalkUp = { [unowned self] in
            guard model.talking else { return }
            // A tap began it: it goes on until the next tap. Held: letting go ends it.
            if talkBegan, Date().timeIntervalSince(talkDown) < 0.6 { return }
            endTalk(wanted: true)
        }
        model.onCancelTalk = { [unowned self] in if model.talking { endTalk(wanted: false) } else { dictating = ""; model.understanding = false } }
        listening.onPartial = { [weak self] text in if self?.model.talking == true { self?.model.talkWords = text } }
        model.onTell = { [unowned self] in
            let text = model.writing.trimmingCharacters(in: .whitespacesAndNewlines)
            guard let session = model.picked, !text.isEmpty, !model.telling else { return }
            model.telling = true; model.toldNote = ""; model.toldFailed = false
            telling = UUID().uuidString
            link.tell(id: telling, session: session, text: text)
        }
        model.onChoose = { [unowned self] session in
            link.choose(session: session)
            for index in model.sessions.indices { model.sessions[index].chosen = model.sessions[index].id == session }
        }
    }

    /// The recording ends. `wanted`: its words are awaited; otherwise they are thrown away
    /// when they come.
    func endTalk(wanted: Bool) {
        listening.endTalk()
        model.talking = false
        if wanted { awaitWords(talkId) } else { model.talkWords = "" }
        talkId = ""
    }

    func awaitWords(_ id: String) {
        dictating = id
        model.understanding = true
        // The Mac answers within seconds; when it does not, the button is free again.
        DispatchQueue.main.asyncAfter(deadline: .now() + 45) { [weak self] in
            guard let self, self.dictating == id else { return }
            self.dictating = ""; self.model.understanding = false
            self.model.talkNote = "The Mac did not answer. Try again."
        }
    }
}
