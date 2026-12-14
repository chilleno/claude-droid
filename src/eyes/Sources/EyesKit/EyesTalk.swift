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
            guard beginTalk(answer: nil) else { return }
            talkDown = Date(); talkBegan = true
        }
        // The same recording as Talk, but its words go to the question on the screen. A tap
        // starts it and the next tap ends it, as the button on the Mac's notch does.
        model.onSpeakAnswer = { [unowned self] in
            if model.talking { if model.answering { endTalk(wanted: true) }; return }
            guard let ask = model.current, ask.kind == .question else { return }
            _ = beginTalk(answer: ask.id)
        }
        model.onTalkUp = { [unowned self] in
            guard model.talking else { return }
            // A tap began it: it goes on until the next tap. Held: letting go ends it.
            if talkBegan, Date().timeIntervalSince(talkDown) < 0.6 { return }
            endTalk(wanted: true)
        }
        model.onCancelTalk = { [unowned self] in if model.talking { endTalk(wanted: false) } else { dictating = ""; model.understanding = false; model.answering = false; answering = "" } }
        // The longest recording was reached: what was said until then goes, as if Stop had
        // been pressed, and the note says it was cut.
        listening.onCut = { [weak self] id in
            guard let self, self.model.talking, self.talkId == id else { return }
            self.model.talking = false; self.talkId = ""
            self.awaitWords(id)
            let note = "Cut at \(Int(Listening.longestTalk / 60)) minutes: only what was said until then was sent."
            if self.model.answering { self.model.draft.heardNote = note } else { self.model.talkNote = note }
        }
        model.onTell = { [unowned self] in
            let text = model.writing.trimmingCharacters(in: .whitespacesAndNewlines)
            guard let session = model.picked, !text.isEmpty, !model.telling else { return }
            model.telling = true; model.toldNote = ""; model.toldFailed = false
            telling = UUID().uuidString
            // In the home session's conversation, for another session picked there: the home
            // session gets it, and passes it on word for word.
            if model.homeOpen, model.relays, let target = model.relayTarget {
                tellingVia = target.title
                link.tellViaHome(id: telling, home: session, target: target.id, text: text)
            } else {
                tellingVia = ""
                link.tell(id: telling, session: session, text: text)
            }
        }
        model.onNewSession = { [unowned self] in
            model.newOpen = true; model.foldersLoading = true; model.foldersNote = ""
            model.startNote = ""; model.startFailed = false
            link.wantFolders()
        }
        model.onStart = { [unowned self] in
            guard let folder = model.newFolder, !model.starting else { return }
            guard model.there, starting.isEmpty else { return }
            model.starting = true; model.startNote = ""; model.startFailed = false
            starting = UUID().uuidString
            let text = model.firstMessage.trimmingCharacters(in: .whitespacesAndNewlines)
            lastStart = (starting, folder, text)
            // Sent once, also when the connection is lost meanwhile: the Mac keeps the outcome
            // for the next connection.
            link.startSession(id: starting, folder: folder, text: text)
            // Claude takes up to a minute to start; past this the Mac has given up too, or
            // its answer was lost. The button is free again, and the note says where to look.
            let id = starting
            DispatchQueue.main.asyncAfter(deadline: .now() + 90) { [weak self] in
                guard let self, self.starting == id else { return }
                self.starting = ""; self.model.starting = false
                self.model.startFailed = true
                self.model.startNote = "The Mac did not say whether Claude started. Look at the sessions list, or at iTerm2 on the Mac, before you try again."
            }
        }
        model.onChoose = { [unowned self] session in
            link.choose(session: session)
            for index in model.sessions.indices { model.sessions[index].chosen = model.sessions[index].id == session }
        }
    }

    /// The recording begins, for the writing box or (`answer`: the ask's id) for a question.
    /// Only on a device that takes part, with the microphone on; otherwise a note says why.
    func beginTalk(answer: String?) -> Bool {
        guard model.attending, model.there, !model.understanding else { return false }
        guard listening.isRunning else {
            let why = model.microphoneOn ? "The microphone is not allowed for Droid Eyes (the phone's Settings › Droid Eyes)." : "The microphone is switched off here (the gear above)."
            if answer != nil { model.draft.heardNote = why } else { model.talkNote = why }
            return false
        }
        voice.hush()
        let id = UUID().uuidString
        // The microphone first: a Dictate the Mac was told of, with no sound ever after it,
        // left it waiting for nothing.
        guard listening.talk(id) else {
            let why = "The microphone is not open yet. Try again in a moment."
            if answer != nil { model.draft.heardNote = why } else { model.talkNote = why }
            return false
        }
        link.dictate(id: id)
        talkId = id
        answering = answer ?? ""; model.answering = answer != nil
        model.talking = true; model.talkWords = ""; model.talkNote = ""
        if answer != nil { model.draft.heard = ""; model.draft.heardNote = "" }
        return true
    }

    /// The recording ends. `wanted`: its words are awaited; otherwise they are thrown away
    /// when they come.
    func endTalk(wanted: Bool) {
        listening.endTalk()
        model.talking = false
        // Held open while the Mac was away only for this recording.
        applyListening()
        if wanted { awaitWords(talkId) } else { model.talkWords = ""; model.answering = false; answering = "" }
        talkId = ""
    }

    /// The recording, or the words awaited for it, will not come: why, where it was asked.
    func talkLost(_ why: String) {
        let wasAnswer = model.answering
        if model.talking { endTalk(wanted: false) }
        dictating = ""; model.understanding = false; model.talkWords = ""
        model.answering = false; answering = ""
        if wasAnswer { model.draft.heardNote = why } else { model.talkNote = why }
    }

    func awaitWords(_ id: String) {
        dictating = id
        model.understanding = true
        giveUp(id, after: 45)
    }

    /// The Mac answers within seconds; when it does not, the button is free again. Not while
    /// the Mac is away: the answer comes once it is back (or the recording is `lost`).
    func giveUp(_ id: String, after seconds: Double) {
        DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { [weak self] in
            guard let self, self.dictating == id else { return }
            if !self.model.there { self.giveUp(id, after: 10); return }
            self.dictating = ""; self.model.understanding = false
            if self.model.answering { self.model.draft.heardNote = "The Mac did not answer. Try again." } else { self.model.talkNote = "The Mac did not answer. Try again." }
            self.model.answering = false; self.answering = ""
        }
    }
}
