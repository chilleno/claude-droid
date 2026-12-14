import AVFoundation
import AppCore
import EyesKit
import Foundation

/// What the pretend phone says of itself that a real one finds out: the checks change it.
enum Pretend {
    /// The app is in front (a real phone: the app is open and the screen on).
    static var front = true
}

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
///   answer window                   "Answer in the window on the Mac"
///   aside                           back from the card to the home screen and its Pending list
///   pending ID                      tap that question in the Pending list
///   dictated TEXT                   as if the Mac had understood TEXT of a Talk recording
///   send                            the Send (or Start) button of the page open
///   home                            close the sessions sheet: back to the home screen
///   edit                            a tap on words that came by voice: they can be edited
///   sound FILE                      as if FILE (a sound file) had been said after the name
///   target BEARING DISTANCE SURE    as if the person to follow were there
///   pose X Y HEADING TILT
///   switch camera|microphone|messages on|off
///   touch                           a touch on the screen (stops following)
///   talk FILE                       as if FILE (a sound file) had been said with the Talk button
///   stream FILE SECONDS [PACE]      the same, sent as it is said, the button pressed SECONDS in
///   speak                           press "Speak an answer" on the question shown
///   speak FILE                      as if FILE had been said with "Speak an answer"
///   send-heard                      "Send this answer": the words understood answer the question shown
///   open SESSION                    show that session's conversation
///   attend on|off                   "Listen here" and "Stop listening"
///   tell SESSION TEXT               write TEXT to the session with that id
///   choose SESSION                  what is said aloud goes to that session
///   relay SESSION|-                 in the home session's conversation: write to that session through it ("-": to it)
///   lenses LANGUAGE EXPERT [check|nocheck]   the lenses there (ids, "off"), and "Check before sending"
///   lens send|edit|original|cancel  a button of the preview of what the lenses made
///   folders                         the New session button: the Mac's folders are asked for
///   start PATH [TEXT]               start a new session in that folder, TEXT said first
///   start-again                     the last start sent once more, with the same id
///   retry                           the Retry button of a start that failed
///   folders-wait SECONDS            how long the folders are waited for
///   unwatch                         the Stop button of the sign that the Mac watches
///   token HEX                       as if Apple had given this app HEX as its notification address
///   front on|off                    as if the app came to the front, or went to the back
///   tapped SESSION ASK              as if a notification about them had been tapped ("-": none)
///   attention                       the Attention button of the home screen
///   attention-tap ID                tap the row of that session, or "ask:ID" for a question of none listed
///   attention-close                 the Done button of the Attention screen
///   toast-tap                       a tap on the passing notice (opens its session, else puts it away)
///   toast-swipe                     a swipe up on the passing notice: it goes
///   reminder-done ID | reminder-snooze ID   Done or Snooze 10 min on a reminder that rings (the alarm card's buttons)
///   task-done TEXT                  tick that open task in the Tasks sheet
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
        // What is heard, in order: the Mac's voice piece by piece, or the phone's own.
        eyes.onVoice(played: { id, index, samples in print("PLAYED \(id) \(index) \(samples)") }, said: { text in print("SAID_HERE \(text)") })
        eyes.findsPeople = false
        // An alarm sounds on a phone: here a line says so.
        eyes.onAlarm = { print("ALARM_SOUND") }
        let model = eyes.model
        if model.mac == nil, let pair = ProcessInfo.processInfo.environment["EYES_PAIR"]?.split(separator: " "), pair.count == 2 {
            model.chosen = "typed"; model.typedAddress = String(pair[0]); model.code = String(pair[1])
            model.onPair()
        }
        eyes.start()
        // The home session's terminal, while it is open here: each line it shows, without its
        // colours and moves (a pretend screen, line by line), and when it starts over.
        var screenLine = [UInt8]()
        model.terminal.onBytes = { reset, bytes in
            if reset { screenLine = []; print("TERM_RESET \(model.terminal.cols)x\(model.terminal.rows)") }
            for byte in bytes {
                if byte == 0x0a {
                    let text = String(decoding: screenLine, as: UTF8.self)
                        .replacingOccurrences(of: "\u{1b}\\[[0-9;?]*[A-Za-z]", with: "", options: .regularExpression)
                        .replacingOccurrences(of: "\r", with: "").trimmingCharacters(in: .whitespaces)
                    if !text.isEmpty { print("TERM_LINE \(text)") }
                    screenLine = []
                } else { screenLine.append(byte) }
            }
        }
        var said: [String: String] = [:]
        func tell(_ key: String, _ line: String) { if said[key] != line { said[key] = line; if !line.isEmpty { print(line) } } }
        Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { _ in
            tell("pair", model.pairNote.isEmpty ? (model.mac.map { "PAIRED \($0)" } ?? "") : "PAIR_FAILED \(model.pairNote)")
            tell("there", model.mac == nil ? "" : (model.there ? "THERE \(model.mac ?? "")" : "AWAY \(model.note)"))
            tell("pending", model.mac == nil ? "" : "PENDING \(model.asks.count)\(model.asks.isEmpty ? "" : " " + model.asks.map(\.id).joined(separator: ","))")
            // What the home screen says of each session, in its order: the Attention screen's.
            let rows = model.rows(Date()).filter { !$0.session.isEmpty }
            tell("states", model.sessions.isEmpty ? "" : "STATES " + rows.map { "\($0.session):\($0.state.word)" }.joined(separator: " "))
            // And the words under each title there, with the subagents that run.
            tell("doing", model.sessions.isEmpty ? "" : "DOING " + rows.map { "\($0.session): \($0.words)" }.joined(separator: " ; "))
            // The Attention screen's three groups, each row by its session (or "ask:ID").
            let all = model.rows(Date())
            func group(_ state: AttentionState) -> String {
                let keys = all.filter { $0.state == state }.map { $0.session.isEmpty ? "ask:\($0.ask)" : $0.session }
                return "\(state.word):" + (keys.isEmpty ? "-" : keys.joined(separator: ","))
            }
            tell("attention", model.mac == nil ? "" : "ATTENTION " + [AttentionState.needsYou, .working, .done].map(group).joined(separator: " "))
            // Under each row of the Attention screen: what it is on, and its last report's line.
            tell("reports", all.contains { !$0.reportWords.isEmpty || !$0.report.request.isEmpty }
                 ? "REPORTS " + all.filter { !$0.reportWords.isEmpty || !$0.report.request.isEmpty }.map { "\($0.session): \($0.reportWords)\($0.report.request.isEmpty ? "" : " [on: \($0.report.request)]")" }.joined(separator: " ; ") : "")
            tell("attentionopen", model.attentionOpen ? "ATTENTION_OPEN\(model.attentionAsk.map { " card \($0)" } ?? "")" : (said["attentionopen"] == nil ? "" : "ATTENTION_CLOSED"))
            tell("version", model.macBanner.isEmpty ? "" : "VERSION_BANNER \(model.macBanner)")
            tell("talkto", model.there ? "TALK_TO \(model.talkTarget?.id ?? "new")" : "")
            // The home session: its card apart, at the top, under its name, in its state (or not
            // running while it is switched on), and never among the other sessions.
            tell("home", !model.hasHome ? "" : "HOME \(model.homeSession?.id ?? "-") \(model.homeTitle) \(model.homeSession?.state.word ?? "not-running")"
                 + " apart:\(!model.regularRows(Date()).contains { $0.home } && !model.otherSessions.contains { $0.home })")
            // In the home session's conversation: whom what is written goes to.
            tell("relay", !model.homeOpen ? "" : "RELAY_TO \(model.offersRelay ? model.relayTarget?.id ?? "home" : "none")")
            // The lenses in the home session's conversation, the Mac rewriting, and what it made.
            tell("lenses", !model.lensesShown ? "" : "LENSES \(model.lenses.tag.isEmpty ? "off" : model.lenses.tag) check:\(model.lensCheck)")
            tell("rewriting", model.rewriting ? "REWRITING" : "")
            tell("preview", model.lensPreview.map { $0.error.isEmpty ? "LENS_PREVIEW \($0.last)" : "LENS_FAILED \($0.error)" } ?? (said["preview"] == nil ? "" : "NO_PREVIEW"))
            tell("terminal", model.homeTerminal ? "TERMINAL_OFFERED running:\(model.terminalRunning)" : "")
            tell("first", model.firstMessage.isEmpty ? "" : "FIRST_MESSAGE \(model.firstMessage)")
            tell("ask", model.current.map { ask in
                ask.kind == .permission ? "ASK \(ask.id) permission \(ask.tool): \(ask.detail)"
                    : "ASK \(ask.id) question \(ask.questions.map { "\($0.question) [\($0.options.map(\.label).joined(separator: " | "))]" }.joined(separator: " ; "))"
            } ?? (said["ask"] == nil ? "" : "NO_ASK"))
            tell("shown", model.shown.map { "SHOWN \($0.title): \($0.text)" } ?? (said["shown"] == nil ? "" : "NOT_SHOWN"))
            // The passing notice over the screen: what it tells of, how often it came, which
            // session it opens ("-": none), and its words.
            tell("toast", model.toast.map { "TOAST \($0.kind)\($0.count > 1 ? " x\($0.count)" : "") [\($0.session.isEmpty ? "-" : $0.session)] \($0.title): \($0.text)" }
                 ?? (said["toast"] == nil ? "" : "NO_TOAST"))
            // The home session's reminders: the line under its card, an alarm's card that stays,
            // all those ringing, and its open tasks.
            tell("reminders", model.remindersKnown ? "REMINDERS_KNOWN" : "")
            tell("next", model.nextReminder.isEmpty ? (said["next"] == nil ? "" : "NO_NEXT") : "NEXT \(model.nextReminder)")
            tell("alarm", model.alarm.map { "ALARM_CARD \($0.id) \($0.text)\($0.missed.isEmpty ? "" : " (\($0.missed))")" } ?? (said["alarm"] == nil ? "" : "NO_ALARM"))
            tell("ringing", model.ringing.isEmpty ? (said["ringing"] == nil ? "" : "RINGING -") : "RINGING " + model.ringing.map { "\($0.id):\($0.alarm ? "alarm" : "reminder")" }.joined(separator: " "))
            tell("tasks", model.tasks.isEmpty ? "" : "TASKS " + model.tasks.joined(separator: " | "))
            tell("speaking", model.speaking ? "SPEAKING" : (said["speaking"] == nil ? "" : "QUIET"))
            tell("looking", model.looking ? "LOOKING" : "")
            tell("words", model.words.isEmpty ? "" : "WORDS \(model.words)")
            // The Mac's words so far, while the Talk button records or the Mac makes words of it.
            tell("talkwords", model.talkWords.isEmpty ? "" : "TALK_WORDS \(model.talkWords)")
            tell("names", model.names.isEmpty ? "" : "NAMES \(model.names.joined(separator: ","))")
            tell("sessions", model.attending ? "SESSIONS \(model.sessions.count)" : "")
            tell("writing", model.writing.isEmpty ? "" : "WRITING \(model.writing)")
            // Words that came by voice are shown, not edited, until they are tapped.
            tell("spoken", model.writingSpoken ? "WRITING_SPOKEN" : (model.firstSpoken ? "FIRST_SPOKEN" : ""))
            tell("sheet", model.mac == nil ? "" : (model.sessionsOpen ? "SHEET open" : "SHEET closed"))
            tell("heard", model.draft.heard.isEmpty ? "" : "HEARD_ANSWER \(model.draft.heard)")
            tell("heardnote", model.draft.heardNote.isEmpty ? "" : "ANSWER_FAILED \(model.draft.heardNote)")
            tell("question", model.current.map { $0.kind == .question && $0.questions.count > 1 ? "QUESTION \(model.draft.at + 1) of \($0.questions.count)" : "" } ?? "")
            tell("talknote", model.talkNote.isEmpty ? "" : "TALK_FAILED \(model.talkNote)")
            tell("lines", model.picked == nil ? "" : "LINES \(model.lines.count)")
            tell("told", model.toldNote.isEmpty ? "" : "TOLD \(model.toldFailed ? "failed" : "ok"): \(model.toldNote)")
            tell("folders", model.foldersLoading || !model.newOpen ? "" : "FOLDERS \(model.folders.count)\(model.foldersNote.isEmpty ? "" : " \(model.foldersNote)")" + model.folders.map { "\nFOLDER \($0.name)\($0.profile.isEmpty ? "" : " · \($0.profile)") \($0.path)" }.joined())
            tell("started", model.startNote.isEmpty ? "" : "STARTED \(model.startFailed ? "failed" : "ok"): \(model.startNote)")
            tell("watched", model.watched ? "WATCHED" : (said["watched"] == nil ? "" : "NOT_WATCHED"))
            tell("following", model.following ? "FOLLOWING" : (said["following"] == nil ? "" : "NOT_FOLLOWING"))
        }
        DispatchQueue.global().async {
            while let line = readLine() {
                let words = line.split(separator: " ").map(String.init)
                DispatchQueue.main.async {
                    switch words.first {
                    case "answer":
                        guard let ask = model.current else { print("NOTHING_TO_ANSWER"); return }
                        let given = words.dropFirst().joined(separator: " ")
                        if given == "window" { model.onAnswer(ask, .terminal) }
                        else if ask.kind == .permission { model.onAnswer(ask, given == "allow" ? .allow : .deny) }
                        // The question shown, as a tap on an option: the next one comes after it.
                        else { model.give(given) }
                        print("ANSWERED \(ask.id) \(given)")
                    case "aside":
                        model.asksAside = true; model.opened = nil
                    case "pending":
                        guard words.count > 1 else { return }
                        model.opened = words[1]; model.asksAside = false
                    case "dictated":
                        eyes.pretendDictated(words.dropFirst().joined(separator: " "))
                        print("DICTATED to \(model.newOpen ? "new" : (model.picked ?? "nothing"))")
                    case "edit":
                        model.writingSpoken = false; model.firstSpoken = false
                        print("EDITING")
                    case "home":
                        model.newOpen = false; model.picked = nil; model.sessionsOpen = false
                    case "send":
                        if model.newOpen { model.onStart() } else { model.onTell() }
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
                    case "stream":
                        guard words.count >= 3, let samples = sound(words[1]), let press = Double(words[2]) else { print("NO_SOUND"); return }
                        let pace = words.count > 3 ? Double(words[3]) ?? 1 : 1
                        eyes.pretendStream(samples, pressAt: press, pace: pace) { sent in
                            print("STREAMED \(sent) samples, \(min(Int(press * 16_000), Int(Listening.preRoll * 16_000))) of them from before the press")
                        }
                    case "speak":
                        guard words.count > 1 else { model.onSpeakAnswer(); return }
                        guard let samples = sound(words.dropFirst().joined(separator: " ")) else { print("NO_SOUND"); return }
                        eyes.pretendSpeakAnswer(samples)
                        print("SPOKE \(samples.count) samples")
                    case "send-heard":
                        guard !model.draft.heard.isEmpty else { print("NOTHING_HEARD"); return }
                        print("SENT_HEARD \(model.draft.heard)")
                        model.give(model.draft.heard)
                    case "open":
                        model.sessionsOpen = true
                        model.picked = words.count > 1 ? words[1] : nil
                    case "attend":
                        model.onAttend(words.last == "on")
                        print("ATTENDING \(words.last == "on" ? "on" : "off")")
                    case "tell":
                        guard words.count >= 3 else { return }
                        // No list to pick from in the checks: the session is named.
                        model.sessions.append(DeviceSession(id: words[1], title: words[1], line: "", status: "idle", whyNot: "", chosen: false, waiting: false, since: 0, agents: 0, home: false, asks: []))
                        model.picked = words[1]; model.writing = words.dropFirst(2).joined(separator: " ")
                        model.onTell()
                    case "folders":
                        model.sessionsOpen = true; model.picked = nil
                        model.onNewSession()
                    case "start":
                        guard words.count >= 2 else { return }
                        model.newOpen = true
                        model.newFolder = words[1]; model.firstMessage = words.dropFirst(2).joined(separator: " ")
                        model.onStart()
                    case "start-again": eyes.pretendRepeatStart(); print("STARTED_AGAIN")
                    case "retry": model.onRetry()
                    case "folders-wait":
                        guard words.count == 2, let seconds = TimeInterval(words[1]) else { return }
                        eyes.foldersWait = seconds; print("FOLDERS_WAIT \(words[1])")
                    case "relay":
                        let target = words.count > 1 ? model.otherSessions.first { $0.id == words[1] } : nil
                        model.relay(to: target); print("RELAY \(target?.id ?? "-")")
                    case "lenses":
                        guard words.count >= 3 else { return }
                        model.lenses = LensPair(language: words[1], expert: words[2])
                        if words.count > 3 { model.lensCheck = words[3] != "nocheck" }
                        model.onLensChoose(); print("LENSES_CHOSEN \(words.dropFirst().joined(separator: " "))")
                    case "lens":
                        guard model.lensPreview != nil else { print("NO_PREVIEW_TO_DECIDE"); return }
                        let how: LensDecision = switch words.last { case "send": .send; case "edit": .edit; case "original": .original; default: .cancel }
                        print("LENS_DECIDED \(words.last ?? "")"); model.onLensDecide(how)
                    case "choose": model.onChoose(words.count > 1 ? words[1] : ""); print("CHOSE \(words.count > 1 ? words[1] : "-")")
                    case "unwatch": model.onStopWatching(); print("STOPPED_WATCHING")
                    case "token":
                        guard words.count == 2 else { return }
                        eyes.setPushToken(words[1], sandbox: true); print("TOKEN_GIVEN")
                    case "front":
                        Pretend.front = words.last == "on"; print("FRONT \(Pretend.front ? "on" : "off")")
                    case "tapped":
                        guard words.count == 3 else { return }
                        let field = { (word: String) in word == "-" ? "" : word }
                        eyes.openFromNotification(session: field(words[1]), ask: field(words[2])); print("TAPPED")
                    case "attention": model.attentionOpen = true
                    case "attention-close": model.attentionOpen = false
                    case "attention-tap":
                        guard words.count == 2 else { return }
                        let row = model.rows(Date()).first { words[1].hasPrefix("ask:") ? "ask:\($0.ask)" == words[1] && $0.session.isEmpty : $0.session == words[1] }
                        guard let row else { print("NO_ROW \(words[1])"); return }
                        model.openRow(row); print("TAPPED_ROW \(words[1])")
                    case "toast-tap":
                        guard model.toast != nil else { print("NO_TOAST_TO_TAP"); return }
                        let opens = model.toastOpens
                        model.openToast(); print("TOAST_TAPPED \(opens ? "opens" : "dismissed")")
                    case "toast-swipe": model.onDismissToast()
                    case "touch": if model.following { model.onStopFollowing(); print("TOUCHED") }
                    case "terminal-open":
                        // As the terminal view does when it appears, or its room changes.
                        let size = words.dropFirst().compactMap { Int($0) }
                        model.openTerminal(cols: size.first ?? 48, rows: size.dropFirst().first ?? 30); print("TERMINAL_OPENED")
                    case "terminal-type":
                        // Typed on the phone's keyboard, then the Return of the quick keys.
                        model.onTerminalInput(Array(words.dropFirst().joined(separator: " ").utf8) + [0x0d]); print("TERMINAL_TYPED")
                    case "terminal-close": model.closeTerminal(); print("TERMINAL_CLOSED")
                    case "reminder-done", "reminder-snooze":
                        guard words.count == 2 else { return }
                        if words[0] == "reminder-done" { model.onReminderDone(words[1]) } else { model.onReminderSnooze(words[1]) }
                        print("\(words[0] == "reminder-done" ? "REMINDER_DONE" : "REMINDER_SNOOZED") \(words[1])")
                    case "task-done":
                        let task = words.dropFirst().joined(separator: " ")
                        model.onTaskDone(task); print("TASK_TICKED \(task)")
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
