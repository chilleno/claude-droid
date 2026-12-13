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
    public var sessionsOpen = false { didSet { if sessionsOpen != oldValue { lines = []; onOpen(sessionsOpen ? picked ?? "" : "") } } }
    /// The session the Talk button of the home screen talks to: the one marked with the mic
    /// (`chosen`), else the home session when the Mac keeps one. None: what is said there
    /// starts a new session.
    public var talkTarget: DeviceSession? { sessions.first { $0.chosen } ?? sessions.first { $0.home } }
    /// The session picked in the list, by its id.
    public var picked: String? { didSet { if picked != oldValue { lines = []; onOpen(sessionsOpen ? picked ?? "" : "") } } }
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
    public var writing = "" { didSet { if writing.isEmpty { writingSpoken = false } } }
    /// What is in the writing box came by voice: it is shown, not edited, until it is tapped
    /// (so no keyboard comes up by itself). The same for a new session's first message.
    public var writingSpoken = false
    public var firstSpoken = false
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
    public var startNote = ""
    public var startFailed = false
    /// The session just started: picked as soon as the Mac lists it.
    public var awaitedSession: String?
    /// For pictures: the time the clock shows, so that two drawings are the same.
    public var pretendTime: Date?

    @ObservationIgnored public var onPair: () -> Void = {}
    @ObservationIgnored public var onUnpair: () -> Void = {}
    @ObservationIgnored public var onSwitches: () -> Void = {}
    @ObservationIgnored public var onAnswer: (AskItem, AskReply) -> Void = { _, _ in }
    @ObservationIgnored public var onDismissShown: () -> Void = {}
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
    @ObservationIgnored public var onLookAtVoice: () -> Void = {}
    @ObservationIgnored public var onTryVoice: () -> Void = {}
    /// Send what is written to the session picked.
    @ObservationIgnored public var onTell: () -> Void = {}
    /// The page for a new session opens: the Mac's folders are asked for.
    @ObservationIgnored public var onNewSession: () -> Void = {}
    /// Start a new session in the folder picked, with the first message when there is one.
    @ObservationIgnored public var onStart: () -> Void = {}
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

/// What a session of the Mac is doing, as the home screen shows it: who needs the user.
public enum SessionState: String {
    /// A question or a permission of it waits for an answer.
    case waiting
    /// Its turn ended: it is at its prompt, waiting for the next message.
    case finished
    /// Claude is working there.
    case working
    /// Not known.
    case other
}

public extension DeviceSession {
    var state: SessionState {
        if waiting { return .waiting }
        switch status { case "idle": return .finished; case "busy": return .working; default: return .other }
    }

    /// "Working · 2 agents" while subagents of it run (it works then even when its own turn
    /// is over); empty when none does.
    var agentWords: String { agents == 0 ? "" : "Working · \(agents) agent\(agents == 1 ? "" : "s")" }

    /// What it does, then where: the line under its title in the sessions list.
    var statusLine: String {
        if agents > 0 { return [agentWords, line].filter { !$0.isEmpty }.joined(separator: " · ") }
        return status == "idle" ? line : "\(status) · \(line)"
    }

    /// What the home screen says of it.
    var doing: String {
        switch state {
        case .waiting: return "Waiting for your answer"
        case .finished: return "Finished — needs you"
        case .working: return agents > 0 ? [agentWords, line].filter { !$0.isEmpty }.joined(separator: " · ") : "working · \(line)"
        case .other: return line
        }
    }

    /// "just now", "4 min ago", "2 h ago": how long since its last change.
    func ago(_ now: Date) -> String {
        guard since > 0 else { return "" }
        let seconds = max(0, Int(now.timeIntervalSince1970 - since))
        if seconds < 60 { return "just now" }
        if seconds < 3600 { return "\(seconds / 60) min ago" }
        if seconds < 86400 { return "\(seconds / 3600) h ago" }
        return "\(seconds / 86400) d ago"
    }
}

/// The sessions in the order the home screen lists them: those that need the user first
/// (a question waiting, then finished ones, the latest first), working ones last.
public func byNeed(_ sessions: [DeviceSession]) -> [DeviceSession] {
    let rank: [SessionState: Int] = [.waiting: 0, .finished: 1, .working: 2, .other: 3]
    return sessions.enumerated().sorted { a, b in
        // The home session, which the user talks to, always first.
        if a.element.home != b.element.home { return a.element.home }
        let (x, y) = (rank[a.element.state] ?? 3, rank[b.element.state] ?? 3)
        if x != y { return x < y }
        if a.element.since != b.element.since { return a.element.since > b.element.since }
        return a.offset < b.offset
    }.map(\.element)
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
