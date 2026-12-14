import AppCore
import Foundation
import Observation

// MARK: what the phone shows
//
// The model holds everything the screen draws; `Eyes` (below) fills it from the connection
// to the Mac. The views only read it and call its closures, so the same screens can be
// drawn with made-up contents for pictures.

/// A Mac with Droid Ears found on the network.
public struct FoundMac: Identifiable, Equatable {
    public let id: String
    public let name: String
    /// "host.local:8378", once resolved.
    public var address: String
    public init(id: String, name: String, address: String) { self.id = id; self.name = name; self.address = address }
}

/// Text Claude asked to show.
public struct ShownText: Equatable {
    public var id: String
    public var title: String
    public var text: String
    public init(id: String, title: String, text: String) { self.id = id; self.title = title; self.text = text }
}

/// A passing notice ("Fix the login finished"): shown for a moment over the top of the
/// screen, never in place of what is there, and gone by itself. It asks nothing; a tap opens
/// the session it is about, a swipe up puts it away.
public struct Toast: Equatable {
    public var id: String
    /// What it tells of: "done", "idle", "error", "question", "permission" or "info".
    public var kind: String
    public var title: String
    /// The line under it: the session's folder and branch, or what was said.
    public var text: String
    /// Claude Code's id of the session it is about; empty: none.
    public var session: String
    /// The same notice came this many times while it was shown or waited.
    public var count: Int
    public init(id: String, kind: String, title: String, text: String, session: String, count: Int = 1) {
        self.id = id; self.kind = kind; self.title = title; self.text = text; self.session = session; self.count = count
    }
    /// The same notice again (another turn of the same session ended, say).
    func same(_ other: Toast) -> Bool { kind == other.kind && title == other.title && text == other.text && session == other.session }
    /// What VoiceOver says of it as it comes.
    public var spoken: String { [title, text].filter { !$0.isEmpty }.joined(separator: ". ") }
}

/// Two lenses, one of each row (their ids; "off": that row is off).
public struct LensPair: Equatable {
    public var language: String
    public var expert: String
    public init(language: String, expert: String) { self.language = language; self.expert = expert }
    /// "English · Software engineer"; empty when both are off.
    public var tag: String { lensTag(language: language, expert: expert) }
}

/// What the lenses made of what was written, shown before it is sent: the words as written,
/// after the language lens, and the text to send; or why nothing came of it.
public struct LensPreview: Equatable {
    /// The session it is for (the home session), by its id.
    public var session: String
    public var original: String
    public var language: String
    public var last: String
    public var lenses: LensPair
    public var error: String
    public init(session: String, original: String, language: String = "", last: String = "", lenses: LensPair, error: String = "") {
        self.session = session; self.original = original; self.language = language; self.last = last; self.lenses = lenses; self.error = error
    }
}

/// What is done with a preview: send what the lenses made, put it in the box to change it,
/// send the words as written, or neither.
public enum LensDecision { case send, edit, original, cancel }

/// An answer in the making: which of several questions is on, what was answered so far,
/// what is ticked and typed for this one.
@Observable public final class AskDraft {
    public init() {}
    public var at = 0
    public var answers: [String: String] = [:]
    public var picked: Set<String> = []
    public var own = ""
    /// What the Mac understood of an answer spoken for this question, waiting to be sent.
    public var heard = ""
    /// Why speaking an answer gave nothing, when it did not.
    public var heardNote = ""
}

@Observable public final class EyesModel {
    public init() {}

    // The Mac.
    public var mac: String?
    public var there = false
    /// Why it is not there, in words.
    public var note = ""
    public var fingerprint = ""

    // Pairing.
    public var found: [FoundMac] = []
    public var chosen: String?
    public var typedAddress = ""
    public var code = ""
    public var pairing = false
    public var pairNote = ""

    // What is on the screen.
    /// Every question and permission that waits, oldest first: the Mac sends all of them
    /// whenever the phone connects, and takes each off once it is answered anywhere.
    public var asks: [AskItem] = [] { didSet { freshDraft() } }
    /// The one tapped in the Pending list, by its id; none: the oldest.
    public var opened: String? { didSet { freshDraft() } }
    /// The user went from the card back to the home screen: the questions wait in its
    /// Pending list until one is tapped.
    public var asksAside = false { didSet { freshDraft() } }
    /// The question or permission on the screen, when one is.
    public var current: AskItem? { asksAside ? nil : (asks.first { $0.id == opened } ?? asks.first) }
    /// The answer being put together for the question on the screen.
    public var draft = AskDraft()
    @ObservationIgnored private var draftFor: String?
    /// Another ask on the screen: its answer begins afresh.
    private func freshDraft() {
        let now = current?.id
        if now != draftFor { draftFor = now; draft = AskDraft() }
    }
    public var shown: ShownText?
    /// The passing notice on the screen, and those that wait for it to go (a few at most).
    public var toast: Toast?
    public var toastsWaiting: [Toast] = []
    /// What the Mac understood while the user speaks; the line under it says what became of it.
    public var words = ""
    public var listening = false
    public var speaking = false
    /// A photo is being taken: the screen says so.
    public var looking = false
    public var following = false
    /// The Mac shows what the camera sees (a window there is open). The screen says so the
    /// whole time, and a touch here stops it.
    public var watched = false

    // The switches on the phone itself: off here wins over anything the Mac asks.
    public var name = ""
    /// The names it answers to, as the Mac said.
    public var names: [String] = []
    public var cameraOn = true
    public var microphoneOn = true
    public var messagesOn = true
    public var settingsOpen = false { didSet { if settingsOpen { onLookAtVoice() } } }
    /// The voice answers are read with, and whether it is one of the natural ones.
    public var voiceName = ""
    public var voiceNatural = false
    /// "Listen here": this device takes part. Off, it shows no question and no notice,
    /// hears no name and makes no sound: it stands idle until the button is pressed again.
    public var attending = true

    // Talking to Claude from here: the sessions on the Mac, the one picked, what is written.
    public var sessions: [DeviceSession] = []
    public var sessionsOpen = false { didSet { if sessionsOpen != oldValue { lines = []; relayTo = nil; lensPreview = nil; originalShown = nil; onOpen(sessionsOpen ? picked ?? "" : "") } } }
    /// The session the Talk button of the home screen talks to: the one marked with the mic
    /// (`chosen`), else the home session when the Mac keeps one. None: what is said there
    /// starts a new session.
    public var talkTarget: DeviceSession? { sessions.first { $0.chosen } ?? sessions.first { $0.home } }
    /// The home session's name while the Mac keeps one switched on, running or not; empty
    /// while it is off (or from an older Mac, which only marks it in the list).
    public var homeName = ""
    /// The home session, while it runs. It runs the other sessions, so it is shown apart, at
    /// the top, never among them.
    public var homeSession: DeviceSession? { sessions.first { $0.home } }
    /// The Mac keeps a home session: its card is shown, also while it is not running.
    public var hasHome: Bool { homeSession != nil || !homeName.isEmpty }
    /// What its card is headed with: its name.
    public var homeTitle: String { homeSession?.title ?? homeName }
    /// The sessions other than the home session: the regular list.
    public var otherSessions: [DeviceSession] { sessions.filter { !$0.home } }
    /// The session picked in the list, by its id.
    public var picked: String? { didSet { if picked != oldValue { lines = []; relayTo = nil; lensPreview = nil; originalShown = nil; onOpen(sessionsOpen ? picked ?? "" : "") } } }
    /// The Mac passes on what is written through the home session (false: an older Mac, and
    /// no other session is offered in the home session's conversation).
    public var relays = false
    /// In the home session's conversation: the session what is written there is for, by its
    /// id. It still goes to the home session, which passes it on word for word. None: for
    /// the home session itself. Back to none on leaving the conversation.
    public var relayTo: String?
    /// Its name, kept for the note should it stop running.
    public var relayName = ""
    /// The session picked to pass on to, while it runs.
    public var relayTarget: DeviceSession? { relayTo.flatMap { id in otherSessions.first { $0.id == id } } }
    /// The Mac runs the home session in a terminal of its own, which is shown here (false: an
    /// older Mac, and only its conversation is).
    public var homeTerminal = false
    /// In the home session's conversation: its terminal (true), or what was last said (false).
    public var showTerminal = false
    /// Its Claude runs, as its terminal last said.
    public var terminalRunning = true
    /// What its terminal sent, for the view that shows it.
    @ObservationIgnored public let terminal = TerminalSink()
    /// The home session's conversation is the one open.
    public var homeOpen: Bool { sessionsOpen && !newOpen && picked != nil && picked == homeSession?.id }
    /// Another session can be picked there.
    public var offersRelay: Bool { relays && homeOpen && !otherSessions.isEmpty }
    /// What was last said in the session picked, oldest first.
    public var lines: [DeviceLine] = []
    /// The Talk button: recording now; the words as the phone makes them out meanwhile;
    /// the Mac is understanding what was said; and what went wrong, when something did.
    public var talking = false
    public var talkWords = ""
    public var understanding = false
    public var talkNote = ""
    /// The recording (or the words awaited) is an answer to the question on the screen,
    /// not something to write: the words go to the question card.
    public var answering = false
    /// A finger is on the Talk button.
    @ObservationIgnored public var talkPressed = false
    public var writing = "" { didSet { if writing.isEmpty { writingSpoken = false; writingLensed = nil } } }
    /// What is in the writing box came by voice: it is shown, not edited, until it is tapped
    /// (so no keyboard comes up by itself). The same for a new session's first message.
    public var writingSpoken = false
    public var firstSpoken = false
    // Lenses, in the home session's conversation only, on a Mac that rewrites with them: one
    // choice in each row (their ids), kept on this phone until changed; whether what they make
    // is shown before it is sent.
    @ObservationIgnored public let lensKinds = lensCatalog()
    public var lensesOffered = false
    public var lenses = LensPair(language: "off", expert: "off")
    public var lensCheck = true
    /// The lens rows are shown: the home session's conversation, on a Mac that has them.
    public var lensesShown: Bool { lensesOffered && homeOpen }
    /// A lens is on there: Send has the Mac rewrite the words first.
    public var lensesOn: Bool { lensesShown && !lenses.tag.isEmpty }
    /// The Mac rewrites now; and what came of it, shown before it is sent.
    public var rewriting = false
    public var lensPreview: LensPreview?
    /// What is in the box was rewritten already (Edit on a preview): Send sends it as it is,
    /// noted with these lenses. The words as they were first written are kept with it.
    public var writingLensed: (lenses: LensPair, original: String)?
    /// The words as written of what the lenses rewrote, by the text that was sent (in memory
    /// only: gone when the app ends). A tap on a message's tag shows them.
    public var originals: [String: String] = [:]
    /// The message whose words as written are shown, by its place in `lines`.
    public var originalShown: Int?
    /// The key a sent text is known by in `originals`: its words, however they were wrapped.
    public static func originalKey(_ text: String) -> String { text.split(whereSeparator: \.isWhitespace).joined(separator: " ") }
    /// The words as written of a message the lenses rewrote, when this phone kept them.
    public func original(of line: DeviceLine) -> String? { line.lenses.isEmpty ? nil : originals[Self.originalKey(line.text)] }

    /// What became of the last thing written: where it went, or why it did not.
    public var toldNote = ""
    public var toldFailed = false
    public var telling = false
    /// Starting a new session: the page is open, the Mac's recent project folders (or why
    /// there are none), the one picked (its path), the first message, and what became of it.
    public var newOpen = false
    public var folders: [DeviceFolder] = []
    public var foldersNote = ""
    public var foldersLoading = false
    public var newFolder: String?
    public var firstMessage = "" { didSet { if firstMessage.isEmpty { firstSpoken = false } } }
    public var starting = false
    /// When Start was pressed, while the Mac has not answered: how long it has taken so far.
    public var startBegan: Date?
    public var startNote = ""
    public var startFailed = false
    /// What starting is at, as far as the phone can tell (the Mac says only how it ended):
    /// the tab is opened first, then Claude starts in it.
    public func startStage(_ now: Date) -> String {
        guard let began = startBegan else { return "" }
        return now.timeIntervalSince(began) < 4 ? "Opening a tab on \(mac ?? "the Mac")…" : "Waiting for Claude…"
    }
    /// How long starting has taken so far, in whole seconds.
    public func startSeconds(_ now: Date) -> Int { startBegan.map { max(0, Int(now.timeIntervalSince($0))) } ?? 0 }
    /// The session just started: picked as soon as the Mac lists it.
    public var awaitedSession: String?
    /// For pictures: the time the clock shows, so that two drawings are the same.
    public var pretendTime: Date?
    /// The Attention screen is shown: every session in its state, what waits answered there.
    public var attentionOpen = false { didSet { if !attentionOpen { attentionAsk = nil } } }
    /// The ask opened from the Attention screen: its card is shown there.
    public var attentionAsk: String?
    /// The rows of the Attention screen whose last report is shown whole, by their key.
    public var reportsOpen: Set<String> = []
    /// Show a row's whole report, or only its first line again.
    public func toggleReport(_ key: String) { if reportsOpen.contains(key) { reportsOpen.remove(key) } else { reportsOpen.insert(key) } }
    /// The Mac speaks another version than this app: which one to update, in a sentence.
    /// Empty when they speak alike.
    public var macBanner = ""

    // The home session's reminders and tasks, as the Mac keeps them.
    /// The Mac takes Done and Snooze from here, and ticked tasks (false: an older Mac).
    public var remindersKnown = false
    /// The next reminder: its text, and when (seconds since 1970; 0: none).
    public var nextReminder = ""
    public var nextReminderAt: Double = 0
    /// Those ringing now, the newest first; an alarm among them has a card that stays.
    public var ringing: [DeviceReminder] = []
    /// The alarm on the screen: the newest one ringing.
    public var alarm: DeviceReminder? { ringing.first { $0.alarm } }
    /// The open tasks of the home session's tasks.md.
    public var tasks: [String] = []
    /// The Tasks sheet, from the home session's conversation.
    public var tasksOpen = false
    /// The line under the home session's card: "Next: Stretch · 17:30"; empty: none.
    public func nextLine(_ now: Date) -> String {
        guard !nextReminder.isEmpty, nextReminderAt > 0 else { return "" }
        return "Next: \(nextReminder) · \(Self.when(Date(timeIntervalSince1970: nextReminderAt), now))"
    }
    /// "17:30" today, "tomorrow 09:00", "Mon 09:00" within a week, else "21 Dec 09:00".
    public static func when(_ at: Date, _ now: Date) -> String {
        let calendar = Calendar.current
        let time = String(format: "%02d:%02d", calendar.component(.hour, from: at), calendar.component(.minute, from: at))
        let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: now), to: calendar.startOfDay(for: at)).day ?? 0
        let names = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"], months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
        switch days {
        case 0: return time
        case 1: return "tomorrow \(time)"
        case 2..<7: return "\(names[calendar.component(.weekday, from: at) - 1]) \(time)"
        default: return "\(calendar.component(.day, from: at)) \(months[calendar.component(.month, from: at) - 1]) \(time)"
        }
    }
    /// Done, or Snooze for ten minutes, on a reminder that rings (by its id).
    @ObservationIgnored public var onReminderDone: (String) -> Void = { _ in }
    @ObservationIgnored public var onReminderSnooze: (String) -> Void = { _ in }
    /// An open task ticked in the Tasks sheet (by its text): the Mac marks it done.
    @ObservationIgnored public var onTaskDone: (String) -> Void = { _ in }

    @ObservationIgnored public var onPair: () -> Void = {}
    @ObservationIgnored public var onUnpair: () -> Void = {}
    @ObservationIgnored public var onSwitches: () -> Void = {}
    @ObservationIgnored public var onAnswer: (AskItem, AskReply) -> Void = { _, _ in }
    @ObservationIgnored public var onDismissShown: () -> Void = {}
    /// The passing notice is put away (swiped up, or tapped): the next one, if any, comes.
    @ObservationIgnored public var onDismissToast: () -> Void = {}
    @ObservationIgnored public var onStopFollowing: () -> Void = {}
    @ObservationIgnored public var onStopWatching: () -> Void = {}
    @ObservationIgnored public var onAttend: (Bool) -> Void = { _ in }
    /// The Talk button goes down, and comes up: a tap starts and the next tap ends; held,
    /// letting go ends.
    @ObservationIgnored public var onTalkDown: () -> Void = {}
    @ObservationIgnored public var onTalkUp: () -> Void = {}
    @ObservationIgnored public var onCancelTalk: () -> Void = {}
    /// "Speak an answer" on a question: the first press records, the next ends it.
    @ObservationIgnored public var onSpeakAnswer: () -> Void = {}
    /// The conversation of this session is shown now ("": none).
    @ObservationIgnored public var onOpen: (String) -> Void = { _ in }
    /// The home session's terminal shown (true, with the room it has in cells) or no longer.
    @ObservationIgnored public var onTerminal: (Bool, Int, Int) -> Void = { _, _, _ in }
    /// Keys typed into it here.
    @ObservationIgnored public var onTerminalInput: ([UInt8]) -> Void = { _ in }

    /// The view of the terminal has this room (again when it changes): shown, at that size.
    public func openTerminal(cols: Int, rows: Int) {
        guard cols > 0, rows > 0 else { return }
        if let open = terminal.open, open.cols == cols, open.rows == rows { return }
        terminal.open = (cols, rows)
        onTerminal(true, cols, rows)
    }
    /// The view of the terminal went.
    public func closeTerminal() {
        guard terminal.open != nil else { return }
        terminal.open = nil
        onTerminal(false, 0, 0)
    }
    @ObservationIgnored public var onLookAtVoice: () -> Void = {}
    @ObservationIgnored public var onTryVoice: () -> Void = {}
    /// Send what is written to the session picked.
    @ObservationIgnored public var onTell: () -> Void = {}
    /// The lenses or "Check before sending" were changed: they are kept on this phone.
    @ObservationIgnored public var onLensChoose: () -> Void = {}
    /// What is done with the preview of what the lenses made.
    @ObservationIgnored public var onLensDecide: (LensDecision) -> Void = { _ in }
    /// The page for a new session opens: the Mac's folders are asked for.
    @ObservationIgnored public var onNewSession: () -> Void = {}
    /// Start a new session in the folder picked, with the first message when there is one.
    @ObservationIgnored public var onStart: () -> Void = {}
    /// The start that failed, asked for again: the same folder and first message.
    @ObservationIgnored public var onRetry: () -> Void = {}
    /// What is said aloud here goes to this session ("": the Mac chooses).
    @ObservationIgnored public var onChoose: (String) -> Void = { _ in }

    /// The question on the screen is answered with `text`: the next one of the same ask
    /// comes, and after the last one all the answers go to the Mac together.
    public func give(_ text: String) {
        guard let ask = current, draft.at < ask.questions.count else { return }
        draft.answers[ask.questions[draft.at].question] = text
        draft.picked = []; draft.own = ""; draft.heard = ""; draft.heardNote = ""
        if draft.at + 1 < ask.questions.count { draft.at += 1 } else { onAnswer(ask, .answers(answers: draft.answers)) }
    }
}

// MARK: what a session is doing, at a glance

// Every session is in one of three states — needs you, working, done — decided by the core
// the same way on the phone and on the Mac, and said in the same words on both.

public extension DeviceSession {
    /// A question or permission of it waits: by the ids the Mac sends, or, from an older
    /// Mac, by its word alone.
    var needsYou: Bool { waiting || !asks.isEmpty }

    var state: AttentionState { attentionState(status: status, waiting: needsYou, agents: agents) }

    /// "Needs you", "Working · 2 agents", "Done · 4 min ago".
    func words(_ now: Date) -> String { attentionWords(state: state, agents: agents, since: since, now: now.timeIntervalSince1970) }

    /// What it does, then where: the line under its title in the sessions list.
    func statusLine(_ now: Date) -> String { [words(now), line].filter { !$0.isEmpty }.joined(separator: " · ") }

    /// As the Attention screen takes it.
    var attention: AttentionSession {
        AttentionSession(id: id, computerKey: "", title: title, line: line, status: status, agents: agents, since: since, home: home, waiting: waiting, asks: asks, report: report)
    }
}

public extension AttentionState {
    /// One word for the checks' lines.
    var word: String { switch self { case .needsYou: "needs"; case .working: "working"; case .done: "done" } }
}

public extension EyesModel {
    /// The Attention screen's rows: every session in its group, needs you first, and every
    /// question that waits, also one no listed session owns.
    func rows(_ now: Date) -> [AttentionRow] {
        attentionRows(sessions: sessions.map(\.attention), asks: asks, now: now.timeIntervalSince1970)
    }
    /// How many rows need the user: the count on the way to the Attention screen.
    func needsCount(_ now: Date) -> Int { rows(now).filter { $0.state == .needsYou }.count }
    /// The rows of one group.
    func rows(_ now: Date, _ state: AttentionState) -> [AttentionRow] { rows(now).filter { $0.state == state } }

    /// A tap on the passing notice opens the session it is about, while it is listed.
    var toastOpens: Bool { toast.map { toast in !toast.session.isEmpty && attending && sessions.contains { $0.id == toast.session } } ?? false }

    /// The passing notice was tapped: it goes, and what waits in its session opens on its
    /// card; with nothing to answer, its conversation opens.
    func openToast() {
        guard let toast else { return }
        let opens = toastOpens
        onDismissToast()
        guard opens, let session = sessions.first(where: { $0.id == toast.session }) else { return }
        attentionOpen = false; attentionAsk = nil
        if let ask = session.asks.first(where: { id in asks.contains { $0.id == id } }) {
            opened = ask; asksAside = false; sessionsOpen = false
        } else {
            picked = session.id; toldNote = ""; newOpen = false; sessionsOpen = true
        }
    }

    /// The session the home session's conversation writes to: another one, passed on by the
    /// home session, or (nil) the home session itself.
    func relay(to session: DeviceSession?) {
        relayTo = session?.id; relayName = session?.title ?? ""; toldNote = ""; toldFailed = false
    }

    /// The sessions were told afresh: a session picked to pass on to that no longer runs is
    /// let go, and the note says that what is written goes to the home session again.
    func keepRelay() {
        guard relayTo != nil, relayTarget == nil || !relays else { return }
        let name = relayName.isEmpty ? "That session" : relayName
        relayTo = nil
        toldFailed = true
        toldNote = relays ? "\(name) is no longer running: what you write goes to \(homeTitle) again." : "The Mac no longer passes messages on: what you write goes to \(homeTitle)."
    }

    /// The Attention screen's rows without the home session's, which has its own card.
    func regularRows(_ now: Date) -> [AttentionRow] { rows(now).filter { !$0.home } }
    /// The home session's row, while it runs.
    func homeRow(_ now: Date) -> AttentionRow? { rows(now).first { $0.home } }

    /// The home session's card was tapped: what it asks opens on its card; else its
    /// conversation opens, to read it and write or talk to it.
    func openHome(_ now: Date) {
        guard let home = homeSession else { return }
        if let row = homeRow(now), !row.ask.isEmpty, asks.contains(where: { $0.id == row.ask }) {
            if attentionOpen { openRow(row) } else { opened = row.ask; asksAside = false }
        } else {
            attentionOpen = false; attentionAsk = nil
            picked = home.id; toldNote = ""; sessionsOpen = true
        }
    }

    /// A row of the Attention screen was tapped: what waits there opens on its card, right
    /// there; with nothing to answer here, its conversation opens.
    func openRow(_ row: AttentionRow) {
        if !row.ask.isEmpty, asks.contains(where: { $0.id == row.ask }) {
            opened = row.ask; asksAside = false; attentionAsk = row.ask
        } else if !row.session.isEmpty {
            attentionOpen = false; attentionAsk = nil
            picked = row.session; toldNote = ""; sessionsOpen = true
        }
    }
}

// MARK: the phone's own things, different on an iPhone and on a Mac

/// What only the device knows: its battery, whether the app is in front.
public struct Platform {
    public var model: String
    public var defaultName: String
    /// 0 to 1, and charging; negative when not known.
    public var battery: () -> (Float, Bool)
    public var front: () -> Bool
    public init(model: String, defaultName: String, battery: @escaping () -> (Float, Bool), front: @escaping () -> Bool) {
        self.model = model; self.defaultName = defaultName; self.battery = battery; self.front = front
    }
}
