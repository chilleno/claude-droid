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
            guard let session = model.picked, !text.isEmpty, !model.telling, !model.rewriting else { return }
            // In the home session's conversation with a lens on: the Mac rewrites it first
            // (unless it did already: Edit on a preview), and it is shown here, or sent, as
            // "Check before sending" says.
            if model.lensesOn, model.writingLensed == nil { rewrite(session, text); return }
            let lensed = model.homeOpen ? model.writingLensed : nil
            tell(session, text, lenses: lensed?.lenses, original: lensed?.original ?? "")
        }
        model.onLensChoose = { [unowned self] in
            store.set(model.lenses.language, forKey: "lensLanguage")
            store.set(model.lenses.expert, forKey: "lensExpert")
            store.set(model.lensCheck, forKey: "lensCheck")
        }
        model.onLensDecide = { [unowned self] how in
            guard let preview = model.lensPreview else { return }
            model.lensPreview = nil
            switch how {
            case .cancel: break
            case .edit:
                // The rewritten text in the box, to change; Send then sends it without
                // rewriting it again.
                model.writing = preview.last; model.writingSpoken = false
                model.writingLensed = (preview.lenses, preview.original)
            case .send, .original:
                guard model.sessions.contains(where: { $0.id == preview.session }) else {
                    model.toldFailed = true; model.toldNote = "Not sent: that session is no longer running."; return
                }
                if how == .send { tell(preview.session, preview.last, lenses: preview.lenses, original: preview.original) }
                else { tell(preview.session, preview.original, lenses: nil, original: "") }
            }
        }
        model.onNewSession = { [unowned self] in
            model.newOpen = true; model.foldersLoading = true; model.foldersNote = ""; model.folders = []
            if !model.starting { model.startNote = ""; model.startFailed = false }
            link.wantFolders()
            // A Mac that never answers (an older Droid Ears, or one that is stuck) must not
            // leave the page waiting: past this, it is said, and the button asks again.
            foldersAsked += 1
            let asked = foldersAsked
            DispatchQueue.main.asyncAfter(deadline: .now() + foldersWait) { [weak self] in
                guard let self, self.foldersAsked == asked, self.model.foldersLoading else { return }
                self.model.foldersLoading = false
                self.model.foldersNote = "\(self.model.mac ?? "The Mac") did not send its folders. Update Droid Ears or try again."
            }
        }
        model.onStart = { [unowned self] in
            guard let folder = model.newFolder, !model.starting else { return }
            guard model.there, starting.isEmpty else { return }
            model.starting = true; model.startNote = ""; model.startFailed = false
            model.startBegan = Date()
            starting = UUID().uuidString
            let text = model.firstMessage.trimmingCharacters(in: .whitespacesAndNewlines)
            lastStart = (starting, folder, text)
            // Sent once, also when the connection is lost meanwhile: the Mac keeps the outcome
            // for the next connection.
            link.startSession(id: starting, folder: folder, text: text)
            // The Mac waits a minute for Claude to start; past this it has given up too, or
            // its answer was lost. The button is free again, and the note says where to look.
            let id = starting
            DispatchQueue.main.asyncAfter(deadline: .now() + startWait) { [weak self] in
                guard let self, self.starting == id else { return }
                self.starting = ""; self.model.starting = false; self.model.startBegan = nil
                self.model.startFailed = true
                self.model.startNote = "\(self.model.mac ?? "The Mac") did not say whether Claude started. Look at iTerm2 on the Mac, or at the sessions list, before you try again."
            }
        }
        model.onRetry = { [unowned self] in
            guard !model.starting, let last = lastStart else { return }
            if model.newFolder == nil { model.newFolder = last.folder }
            if model.firstMessage.isEmpty { model.firstMessage = last.text }
            model.newOpen = true
            model.onStart()
        }
        model.onChoose = { [unowned self] session in
            link.choose(session: session)
            for index in model.sessions.indices { model.sessions[index].chosen = model.sessions[index].id == session }
        }
    }

    /// Send it to the session: in the home session's conversation, for another session picked
    /// there, the home session gets it and passes it on word for word. `lenses`: the ones that
    /// rewrote it (the Mac notes them after it), and the words as written (`original`), kept
    /// here to be shown on a tap.
    func tell(_ session: String, _ text: String, lenses: LensPair?, original: String) {
        model.telling = true; model.toldNote = ""; model.toldFailed = false
        telling = UUID().uuidString
        if let lenses, !original.isEmpty { model.originals[EyesModel.originalKey(text)] = original }
        let target = model.homeOpen && model.relays ? model.relayTarget : nil
        tellingVia = target?.title ?? ""
        if let lenses {
            link.tellLensed(id: telling, session: session, target: target?.id ?? "", text: text, language: lenses.language, expert: lenses.expert)
        } else if let target {
            link.tellViaHome(id: telling, home: session, target: target.id, text: text)
        } else {
            link.tell(id: telling, session: session, text: text)
        }
    }

    /// Have the Mac rewrite it with the lenses chosen. Nothing is lost when that fails: the
    /// preview says why and offers the words as they were written.
    func rewrite(_ session: String, _ text: String) {
        let lenses = model.lenses
        let id = UUID().uuidString
        rewritingFor = (id, session, text, lenses)
        model.rewriting = true; model.lensPreview = nil; model.toldNote = ""; model.toldFailed = false
        link.rewrite(id: id, text: text, language: lenses.language, expert: lenses.expert)
        // The Mac gives up after a minute; past that its answer was lost (or the connection).
        DispatchQueue.main.asyncAfter(deadline: .now() + 75) { [weak self] in
            guard let self, self.rewritingFor?.id == id else { return }
            self.rewritten(id: id, language: "", last: "", error: "the Mac did not answer")
        }
    }

    /// What came of a rewriting: shown before it is sent; sent at once when "Check before
    /// sending" is off and it worked.
    func rewritten(id: String, language: String, last: String, error: String) {
        guard let asked = rewritingFor, asked.id == id else { return }
        rewritingFor = nil
        model.rewriting = false
        let preview = LensPreview(session: asked.session, original: asked.text, language: language, last: last, lenses: asked.lenses, error: error)
        if error.isEmpty, !model.lensCheck { model.lensPreview = preview; model.onLensDecide(.send) } else { model.lensPreview = preview }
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
