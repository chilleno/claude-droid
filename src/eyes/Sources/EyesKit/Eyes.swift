import AppCore
import Foundation


// MARK: the app's engine

/// Keeps the connection to the Mac and turns what it sends into what the screen shows, what
/// is said and what the camera does.
public final class Eyes: NSObject {
    public let model = EyesModel()
    let link: DeviceLink
    let platform: Platform
    let voice = Voice()
    let camera: Camera
    public let listening: Listening
    let finder: PersonFinder
    let viewCamera: ViewCamera
    let store: UserDefaults
    let browser = NetServiceBrowser()
    var services: [NetService] = []
    var timer: Timer?
    /// Takes what came from the Mac often, while the home session's terminal is shown.
    var terminalTimer: Timer?
    var shownUntil: Date?
    /// When the passing notice on the screen goes.
    var toastUntil: Date?
    var lastStatus: DeviceStatus?
    /// The Talk button: the id being recorded, the one whose words are awaited, when the
    /// button went down, and whether that press began the recording.
    var talkId = "", dictating = "", talkDown = Date.distantPast, talkBegan = false
    /// The ask whose question is being answered by voice ("": the recording is for writing).
    var answering = ""
    /// The last few recordings made after the name: the Mac's words for them are shown.
    var wakeIds: [String] = []
    /// The id of what was last written for a session and is not answered yet.
    var telling = ""
    /// The session what is being sent is passed on to by the home session ("": none).
    var tellingVia = ""
    /// What the Mac is rewriting with lenses, while it is: its id, the session, the words as
    /// written and the lenses.
    var rewritingFor: (id: String, session: String, text: String, lenses: LensPair)?
    /// The id of the new session being started, while the Mac has not answered. Kept over a
    /// lost connection: the Mac sends the outcome on the next one, and the Start itself is
    /// never sent again (a second one could open a second tab).
    var starting = ""
    /// The last start asked for: its outcome is still taken after the phone gave up waiting.
    var lastStart: (id: String, folder: String, text: String)?
    /// How long the phone waits for Claude to start: longer than the Mac does (a minute), so
    /// that the Mac's own words on why come first.
    public var startWait: TimeInterval = 75
    /// How long the phone waits for the Mac's folders, and which asking is the last one.
    public var foldersWait: TimeInterval = 12
    var foldersAsked = 0
    /// Messages are wanted here: the switch is on and the device takes part.
    var takesMessages: Bool { model.messagesOn && model.attending }
    /// False where no camera may be opened (the checks): following is then only pretended.
    public var findsPeople = true
    /// What to do when Claude wants to be heard: the app may play a sound of its own.
    public var onNotice: () -> Void = {}
    /// An alarm of the home session rings: louder than a notice, and again now and then
    /// while its card is on the screen (the app may play a sound and buzz).
    public var onAlarm: () -> Void = {}
    /// The alarms already rung here ("id@rang"), when the one on the screen last sounded, and
    /// how many times more it may.
    var alarmsRung: Set<String> = []
    var alarmSounded = Date.distantPast
    var alarmSoundsLeft = 0
    /// The moment to ask for notifications (once paired, and when "Listen here" is
    /// pressed): the user has just shown that this phone is to hear from the Mac.
    public var onWantsNotifications: () -> Void = {}
    /// The question a tapped notification was about, and when it was tapped: it comes on
    /// the card once the Mac has sent it.
    var tappedAsk: (String, Date)?

    /// `home`: the app's own folder. `store`: where the switches are kept.
    public init(home: String, platform: Platform, store: UserDefaults = .standard, camera: Camera = Camera(), viewCamera: ViewCamera = ViewCamera()) {
        self.platform = platform
        self.store = store
        self.camera = camera
        self.viewCamera = viewCamera
        model.name = store.string(forKey: "name") ?? platform.defaultName
        model.cameraOn = store.object(forKey: "camera") as? Bool ?? true
        model.microphoneOn = store.object(forKey: "microphone") as? Bool ?? true
        model.messagesOn = store.object(forKey: "messages") as? Bool ?? true
        // Idle until someone here says "listen here": a phone in every room does not ring.
        model.attending = store.object(forKey: "attending") as? Bool ?? false
        // The lenses chosen here, until they are changed.
        model.lenses = LensPair(language: store.string(forKey: "lensLanguage") ?? "off", expert: store.string(forKey: "lensExpert") ?? "off")
        model.lensCheck = store.object(forKey: "lensCheck") as? Bool ?? true
        let (battery, charging) = platform.battery()
        let first = DeviceStatus(model: platform.model, battery: battery, charging: charging, front: platform.front(),
                                 camera: model.cameraOn, microphone: model.microphoneOn && model.attending, messages: model.messagesOn && model.attending, following: false)
        link = DeviceLink(home: home, name: model.name, status: first)
        listening = Listening()
        finder = PersonFinder()
        super.init()
        lastStatus = first
        model.mac = link.mac()
        model.fingerprint = link.fingerprint()
        model.onPair = { [unowned self] in pair() }
        model.onUnpair = { [unowned self] in _ = link.unpair(); model.mac = nil; model.there = false; model.asks = []; model.shown = nil; clearToasts(); model.attentionOpen = false; model.macBanner = "" }
        model.onSwitches = { [unowned self] in keepSwitches() }
        model.onAnswer = { [unowned self] ask, reply in
            link.reply(id: ask.id, reply: reply)
            // Answered here: gone from here at once; the Mac takes it off the other phones,
            // the notch and the lists.
            model.asks.removeAll { $0.id == ask.id }
            if model.opened == ask.id { model.opened = nil }
            // Answered on the Attention screen: back to its groups, where the others wait.
            if model.attentionAsk == ask.id { model.attentionAsk = nil; model.asksAside = true }
        }
        // OK on what is shown also ends its being read aloud.
        model.onDismissShown = { [unowned self] in model.shown = nil; shownUntil = nil; voice.hush() }
        model.onDismissToast = { [unowned self] in nextToast() }
        model.onStopFollowing = { [unowned self] in setFollowing(false); tick() }
        model.onLookAtVoice = { [unowned self] in
            let about = Voice.about(language: Locale.preferredLanguages.first ?? "en-US")
            model.voiceName = about.name; model.voiceNatural = about.natural
        }
        model.onTryVoice = { [unowned self] in voice.say(Locale.preferredLanguages.first?.hasPrefix("es") == true ? "Las pruebas pasan. No queda nada por hacer." : "The tests pass. Nothing is left to do.") }
        model.onAttend = { [unowned self] on in
            model.attending = on
            store.set(on, forKey: "attending")
            if on { onWantsNotifications() }
            if !on {
                if model.talking { endTalk(wanted: false) }
                model.asks = []; model.shown = nil; clearToasts(); model.sessions = []; model.homeName = ""; model.sessionsOpen = false; model.attentionOpen = false; model.words = ""; voice.hush()
                model.ringing = []; model.nextReminder = ""; model.nextReminderAt = 0; model.tasks = []
            }
            applyListening()
            tick()
        }
        model.onOpen = { [unowned self] session in link.open(session: session) }
        // Answered here: gone from here at once; the Mac takes it away from the notch and the other phones.
        model.onReminderDone = { [unowned self] id in link.reminderDone(id: id); model.ringing.removeAll { $0.id == id } }
        model.onReminderSnooze = { [unowned self] id in link.reminderSnooze(id: id, minutes: 10); model.ringing.removeAll { $0.id == id } }
        model.onTaskDone = { [unowned self] task in link.taskDone(task: task); model.tasks.removeAll { $0 == task } }
        model.onTerminal = { [unowned self] open, cols, rows in
            if open { link.terminalOpen(cols: UInt16(clamping: cols), rows: UInt16(clamping: rows)) } else { link.terminalClose() }
            // While it is shown, what it writes is taken often: typing shows at once.
            terminalTimer?.invalidate(); terminalTimer = nil
            if open { terminalTimer = Timer.scheduledTimer(withTimeInterval: 0.04, repeats: true) { [weak self] _ in self?.takeEvents() } }
        }
        model.onTerminalInput = { [unowned self] bytes in link.terminalInput(data: Data(bytes)) }
        wireTalk()
        wireSight()
        listening.onStop = { [weak self] in if self?.model.following == true { self?.model.onStopFollowing() } }
        voice.onSpeaking = { [weak self] on in self?.model.speaking = on; self?.listening.muted = on }
        listening.onHeard = { [weak self] id in self?.heardName(id) }
        listening.onSound = { [weak self] id, samples in self?.link.sound(id: id, samples: samples) }
        listening.onEnd = { [weak self] id in self?.link.heardEnd(id: id); self?.model.listening = false }
    }

    public func start() {
        browser.delegate = self
        browser.searchForServices(ofType: "_claudedroid._tcp.", inDomain: "local.")
        timer = Timer.scheduledTimer(withTimeInterval: 0.2, repeats: true) { [weak self] _ in self?.tick() }
        tick()
    }

    public func stop() { timer?.invalidate(); terminalTimer?.invalidate(); link.stop(); listening.stop(); finder.stop(); viewCamera.stop() }

    /// Show what would be said without saying it (the checks run without a sound).
    public func setSilent(_ silent: Bool) { voice.silent = silent }

    /// For the checks: each piece of the Mac's voice as it plays (id, index, samples), and
    /// each text said with the phone's own voice.
    public func onVoice(played: @escaping (String, UInt32, Int) -> Void, said: @escaping (String) -> Void) {
        voice.onPlayed = played; voice.onSaid = said
    }

    /// For the checks, where no microphone and no camera are used: as if this had been said
    /// after the name, and as if the person to follow were there.
    public func pretendHeard(_ samples: [Float]) {
        let id = UUID().uuidString
        wakeIds = Array((wakeIds + [id]).suffix(5))
        link.heard(id: id)
        link.sound(id: id, samples: samples)
        link.heardEnd(id: id)
    }
    /// As if this had been said with the Talk button.
    public func pretendTalk(_ samples: [Float]) {
        let id = UUID().uuidString
        link.dictate(id: id)
        link.sound(id: id, samples: samples)
        link.heardEnd(id: id)
        awaitWords(id)
    }
    /// As if `samples` were said with the Talk button, sent as a phone sends them: in pieces
    /// as they are said (`pace` times as fast), the button pressed `pressAt` seconds in, and
    /// what was heard just before the press in front, as `Listening` puts it there. `done`
    /// hears how many samples went.
    public func pretendStream(_ samples: [Float], pressAt: Double, pace: Double, done: @escaping (Int) -> Void) {
        let press = min(samples.count, max(0, Int(pressAt * 16_000)))
        let before = Listening.preRoll(of: Array(samples[..<press]))
        let id = UUID().uuidString
        talkId = id; model.talking = true; model.talkWords = ""; model.talkNote = ""
        link.dictate(id: id)
        link.sound(id: id, samples: before)
        var at = press, sent = before.count
        Timer.scheduledTimer(withTimeInterval: 0.1 / pace, repeats: true) { [weak self] timer in
            guard let self else { timer.invalidate(); return }
            let piece = Array(samples[at..<min(samples.count, at + 1600)])
            at += piece.count; sent += piece.count
            if !piece.isEmpty { self.link.sound(id: id, samples: piece) }
            guard at >= samples.count else { return }
            timer.invalidate()
            self.link.heardEnd(id: id)
            self.model.talking = false; self.talkId = ""
            self.awaitWords(id)
            done(sent)
        }
    }
    /// As if this had been said with "Speak an answer" on the question shown.
    public func pretendSpeakAnswer(_ samples: [Float]) {
        guard let ask = model.current, ask.kind == .question else { return }
        let id = UUID().uuidString
        answering = ask.id; model.answering = true
        model.draft.heard = ""; model.draft.heardNote = ""
        link.dictate(id: id)
        link.sound(id: id, samples: samples)
        link.heardEnd(id: id)
        awaitWords(id)
    }
    /// The checks: the last start sent again, as a phone that sent it twice would.
    public func pretendRepeatStart() {
        guard let last = lastStart else { return }
        link.startSession(id: last.id, folder: last.folder, text: last.text)
    }
    public func pretendTarget(bearing: Float, distance: Float, sure: Float) { link.target(bearing: bearing, distance: distance, sure: sure) }
    public func pretendPose(x: Float, y: Float, heading: Float, tilt: Float) { link.pose(x: x, y: y, heading: heading, tilt: tilt) }

    /// The names the phone answers to: told by the app (the same as Droid Ears' by default).
    public func setNames(_ names: [String]) { listening.names = names; applyListening() }

    /// The name was heard: what follows goes to the Mac, and its words are shown here.
    func heardName(_ id: String) {
        wakeIds = Array((wakeIds + [id]).suffix(5))
        link.heard(id: id); model.listening = true; model.words = ""
    }

    func keepSwitches() {
        store.set(model.name, forKey: "name")
        store.set(model.cameraOn, forKey: "camera")
        store.set(model.microphoneOn, forKey: "microphone")
        store.set(model.messagesOn, forKey: "messages")
        if !model.messagesOn { model.asks = []; model.shown = nil; clearToasts() }
        if !model.cameraOn, model.following { setFollowing(false) }
        if !model.cameraOn { model.onStopWatching() }
        applyListening()
        tick()
    }



    func applyListening() {
        // A Talk recording goes on while the Mac is away for a moment: what is said is kept
        // and sent once it is back.
        if model.microphoneOn, model.attending, model.there || model.talking, platform.front() { listening.start() } else { listening.stop() }
    }



    /// Five times a second: the phone's state to the Mac, and what the Mac sent.
    func tick() {
        let (battery, charging) = platform.battery()
        let status = DeviceStatus(model: platform.model, battery: battery, charging: charging, front: platform.front(),
                                  camera: model.cameraOn, microphone: model.microphoneOn && model.attending, messages: takesMessages, following: model.following)
        if status != lastStatus { lastStatus = status; link.setStatus(status: status); applyListening(); applyWatching() }
        if let until = shownUntil, Date() >= until { model.shown = nil; shownUntil = nil }
        if let until = toastUntil, Date() >= until { nextToast() }
        takeEvents()
        // An alarm on the screen sounds again every half minute, a few times, while the app is in front.
        if model.alarm != nil, alarmSoundsLeft > 0, Date().timeIntervalSince(alarmSounded) >= 30, platform.front() {
            alarmSoundsLeft -= 1; alarmSounded = Date(); onAlarm()
        }
        // The question being answered by voice went (answered on the Mac, or cancelled): the
        // recording is not for anything any more.
        if model.answering, model.current?.id != answering {
            if model.talking { endTalk(wanted: false) } else { model.answering = false; answering = ""; dictating = ""; model.understanding = false; model.talkWords = "" }
        }
        if model.there != link.there() { model.there = link.there(); applyListening() }
    }

    /// The words of the Talk button land where they are read before they are sent, as on the
    /// Mac: on the page that is open (a session's, or a new session's first message), and
    /// from the home screen with the session the button names (the one chosen, else the home
    /// session) — or, with neither, as the first message of a new session. (They used to open the list with nothing picked when
    /// several sessions ran and none was chosen: the words were then nowhere to be seen.)
    func land(_ text: String) {
        func joined(_ was: String) -> String { was.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? text : was + " " + text }
        if model.sessionsOpen, model.newOpen { model.firstMessage = joined(model.firstMessage); model.firstSpoken = true; return }
        if model.sessionsOpen, model.picked != nil { model.writing = joined(model.writing); model.writingSpoken = true; model.toldNote = ""; return }
        if let target = model.talkTarget {
            model.picked = target.id
            model.writing = joined(model.writing); model.writingSpoken = true; model.toldNote = ""
            model.sessionsOpen = true
        } else {
            model.firstMessage = joined(model.firstMessage); model.firstSpoken = true
            model.sessionsOpen = true
            model.onNewSession()
        }
    }

    /// Something is being written, said or started in the sessions sheet: it stays open.
    var busyInSessions: Bool {
        let written = !model.writing.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        let first = model.newOpen && (!model.firstMessage.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || model.newFolder != nil)
        return written || first || model.talking || model.understanding || model.telling || model.starting
    }

    /// The checks: as if the Mac had understood `text` of a Talk recording.
    public func pretendDictated(_ text: String) {
        let id = UUID().uuidString
        dictating = id; model.understanding = true
        take(.dictated(id: id, text: text, problem: ""))
    }

    // MARK: passing notices

    /// How long a passing notice stays: long enough to read across a room, an error longer.
    static func toastSeconds(_ kind: String) -> TimeInterval { kind == "error" ? 6 : 4 }

    /// A passing notice came. The same one again is counted on the one shown or waiting, not
    /// added; a different one waits for the one shown, which then goes sooner. Never more
    /// than three wait: the oldest gives way.
    func toast(_ toast: Toast) {
        if var now = model.toast, now.same(toast) {
            now.count += 1; model.toast = now
            toastUntil = Date().addingTimeInterval(Self.toastSeconds(now.kind))
            return
        }
        if let at = model.toastsWaiting.firstIndex(where: { $0.same(toast) }) { model.toastsWaiting[at].count += 1; return }
        guard model.toast != nil else { return showToast(toast) }
        model.toastsWaiting.append(toast)
        if model.toastsWaiting.count > 3 { model.toastsWaiting.removeFirst() }
        let sooner = Date().addingTimeInterval(1.5)
        if let until = toastUntil, until > sooner { toastUntil = sooner }
    }

    private func showToast(_ toast: Toast) {
        model.toast = toast
        toastUntil = Date().addingTimeInterval(Self.toastSeconds(toast.kind))
    }

    /// The notice shown goes (its time is up, or it was put away); the next one comes.
    func nextToast() {
        model.toast = nil; toastUntil = nil
        if !model.toastsWaiting.isEmpty { showToast(model.toastsWaiting.removeFirst()) }
    }

    func clearToasts() { model.toast = nil; model.toastsWaiting = []; toastUntil = nil }

    func takeEvents() { for event in link.events() { take(event) } }

    func take(_ event: DeviceEvent) {
        switch event {
        case .terminal(let reset, let data, let running, let cols, let rows):
            if model.terminalRunning != running { model.terminalRunning = running }
            model.terminal.take(reset: reset, data: [UInt8](data), cols: Int(cols), rows: Int(rows))
        case .connected(let mac):
            model.mac = mac; model.there = true; model.note = ""
            // The home session's terminal, still shown here: asked for again.
            if let open = model.terminal.open { link.terminalOpen(cols: UInt16(clamping: open.cols), rows: UInt16(clamping: open.rows)) }
            // The Mac says what it speaks next (or, an older one, nothing): told afresh.
            model.macBanner = ""
            // The Mac sends every question that waits as the connection begins: what was
            // shown before is not kept (it may have been answered elsewhere meanwhile).
            model.asks = []; model.opened = nil
            // The camera is asked for now, while the user is at the phone: asked at the
            // first photo, the question would sit under the sign and the photo would be late.
            if model.cameraOn, findsPeople { camera.askOnce() }
            applyListening()
        case .disconnected(let why):
            // A recording, and the words awaited for one, are not lost with the connection:
            // the phone keeps what was said and sends it once the Mac is back, and the Mac
            // keeps its answer. Only when that cannot be (`lost`) is it said.
            model.there = false; model.note = why; model.asks = []; model.sessions = []; model.homeName = ""; model.telling = false
            model.ringing = []; model.nextReminder = ""; model.nextReminderAt = 0; model.tasks = []; model.tasksOpen = false
            model.foldersLoading = false
            model.watched = false
            if model.following { setFollowing(false) }
            applyWatching()
            applyListening()
        case .ask(let ask):
            guard takesMessages else { return }
            if !model.asks.contains(where: { $0.id == ask.id }) {
                // The first to come takes the screen, as before; while the user looks at the
                // home screen with others waiting, a new one joins the Pending list there.
                if model.asks.isEmpty { model.asksAside = false }
                model.asks.append(ask); onNotice()
                // The sessions sheet covers the card: a question that came while it was open
                // was not seen at all. It gives way, unless something is being written,
                // said or started there; then its banner says a question waits.
                if model.sessionsOpen, !model.asksAside, !busyInSessions { model.sessionsOpen = false }
            }
            showTappedAsk()
        case .cancel(let id):
            // Answered somewhere (the notch, another phone, Pending, the terminal): gone here too.
            model.asks.removeAll { $0.id == id }
            if model.opened == id { model.opened = nil }
            if model.attentionAsk == id { model.attentionAsk = nil; model.asksAside = true }
            if model.asks.isEmpty { model.asksAside = false }
        case .show(let id, let title, let text, let seconds, let notice, let session):
            guard takesMessages else { link.done(id: id, problem: model.attending ? "Messages are switched off on the device." : "That device is not listening right now: someone has to press “Listen here” on it."); return }
            // What Claude did ("Fix the login finished"): a passing notice over the screen,
            // which neither takes the screen nor waits for an OK.
            // An alarm, from a Mac that tells of reminders: its card shows it (and sounds), not a passing notice.
            if notice == "alarm", model.remindersKnown { link.done(id: id, problem: ""); return }
            if !notice.isEmpty {
                toast(Toast(id: id, kind: notice, title: title, text: text, session: session))
                onNotice()
                link.done(id: id, problem: "")
                return
            }
            model.shown = ShownText(id: id, title: title, text: text)
            shownUntil = seconds > 0 ? Date().addingTimeInterval(TimeInterval(seconds)) : nil
            onNotice()
            link.done(id: id, problem: "")
        case .speak(let id, let text):
            guard takesMessages else { link.done(id: id, problem: model.attending ? "Messages are switched off on the device." : "That device is not listening right now: someone has to press “Listen here” on it."); return }
            voice.say(text)
            link.done(id: id, problem: "")
        case .voice(let id, let index, let last, let rate, let sound):
            // The Mac's voice for what is said: begun, for whoever waits on the Mac, with the
            // first piece; refused then too.
            guard takesMessages else {
                if index == 0 { link.done(id: id, problem: model.attending ? "Messages are switched off on the device." : "That device is not listening right now: someone has to press “Listen here” on it.") }
                return
            }
            voice.play(id: id, index: index, last: last, rate: rate, sound: sound)
            if index == 0 { link.done(id: id, problem: "") }
        case .look(let id, let which):
            look(id: id, which: which)
        case .words(let id, let text):
            // The Mac's words so far, for the Talk recording (or the one it is making words
            // of), or for what was said after the name.
            if !id.isEmpty, id == talkId || id == dictating { if model.talking || model.understanding { model.talkWords = text } }
            else if wakeIds.contains(id) { model.words = text }
        case .lost(let id, let why):
            // Kept while the Mac was away, and let go: it never reaches the Mac.
            if !id.isEmpty, id == talkId || id == dictating { talkLost("What was said could not be sent: \(why) Try again.") }
            else if wakeIds.contains(id) {
                model.listening = false; model.words = ""
                model.shown = ShownText(id: id, title: "Not sent", text: why); shownUntil = Date().addingTimeInterval(8)
            }
        case .follow(let on):
            setFollowing(on)
        case .watch(let on):
            // The screen says so for as long as it lasts.
            model.watched = on && model.cameraOn
            applyWatching()
        case .reminders(let next, let nextAt, let ringing, let tasks):
            guard takesMessages else { return }
            model.nextReminder = next; model.nextReminderAt = nextAt
            if model.ringing != ringing { model.ringing = ringing }
            if model.tasks != tasks { model.tasks = tasks }
            // A new alarm: it sounds now, and again while its card stays.
            let keys = Set(ringing.filter(\.alarm).map { "\($0.id)@\(Int($0.rang))" })
            if !keys.subtracting(alarmsRung).isEmpty { alarmSoundsLeft = 9; alarmSounded = Date(); onAlarm() }
            alarmsRung = keys
        case .sessions(let sessions, let home, let relays, let terminal, let lenses, let reminders):
            if model.remindersKnown != reminders { model.remindersKnown = reminders }
            model.sessions = takesMessages ? sessions : []
            model.homeName = takesMessages ? home : ""
            model.relays = relays
            if model.lensesOffered != lenses { model.lensesOffered = lenses }
            if model.homeTerminal != terminal { model.homeTerminal = terminal }
            model.keepRelay()
            if let picked = model.picked, !sessions.contains(where: { $0.id == picked }) { model.picked = nil }
            // The session started here is listed now: its conversation is shown.
            if let awaited = model.awaitedSession, sessions.contains(where: { $0.id == awaited }) {
                model.awaitedSession = nil
                if model.sessionsOpen, !model.newOpen { model.picked = awaited; model.toldNote = "" }
            }
        case .dictated(let id, let text, let problem):
            guard id == dictating else { return }
            dictating = ""; model.understanding = false; model.talkWords = ""
            // Spoken as an answer: the words wait on the question card to be read and sent.
            if model.answering {
                model.answering = false; answering = ""
                if text.isEmpty { model.draft.heardNote = problem.isEmpty ? "Nothing was understood. Try again." : problem } else { model.draft.heard = text }
                return
            }
            guard !text.isEmpty else { model.talkNote = problem.isEmpty ? "Nothing was understood. Try again." : problem; return }
            land(text)
        case .rewritten(let id, let language, let last, let error):
            rewritten(id: id, language: language, last: last, error: error)
        case .lines(let session, let lines):
            if session == model.picked { model.lines = lines }
        case .told(let id, let session, let problem, let waits):
            guard id == telling else { return }
            telling = ""; model.telling = false
            model.toldFailed = !problem.isEmpty
            // Claude was working there: the Mac keeps it and types it in once it is idle.
            let via = tellingVia; tellingVia = ""
            model.toldNote = !problem.isEmpty ? problem
                : !via.isEmpty ? (waits ? "\(session) is working: it gets this once idle, to pass on to \(via)" : "Sent to \(session), to pass on to \(via)")
                : waits ? "Claude is working in \(session): it goes once Claude is idle" : "Sent to \(session)"
            if problem.isEmpty { model.writing = "" }
        case .folders(let folders, let problem):
            model.folders = folders; model.foldersNote = problem; model.foldersLoading = false
            if let picked = model.newFolder, !folders.contains(where: { $0.path == picked }) { model.newFolder = nil }
        case .started(let id, let session, let title, let problem):
            guard id == starting || (starting.isEmpty && id == lastStart?.id) else { return }
            starting = ""; model.starting = false; model.startBegan = nil
            model.startFailed = !problem.isEmpty
            if problem.isEmpty {
                model.startNote = "Started in \(title)"
                model.firstMessage = ""; model.newFolder = nil; model.newOpen = false
                if !session.isEmpty { model.awaitedSession = session }
            } else { model.startNote = problem }
        case .mac(_, _, let banner):
            // An older or newer Mac: said on the screen until the next connection.
            model.macBanner = banner
        case .names(let names, let pause):
            model.names = names
            setNames(names)
            listening.setPause(Double(pause))
        }
    }


}
