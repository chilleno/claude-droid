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
    public var asks: [AskItem] = [] { didSet { if asks.first?.id != oldValue.first?.id { draft = AskDraft() } } }
    /// The answer being put together for the question on the screen.
    public var draft = AskDraft()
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
    /// A finger is on the Talk button.
    @ObservationIgnored public var talkPressed = false
    public var writing = ""
    /// What became of the last thing written: where it went, or why it did not.
    public var toldNote = ""
    public var toldFailed = false
    public var telling = false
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
    /// The conversation of this session is shown now ("": none).
    @ObservationIgnored public var onOpen: (String) -> Void = { _ in }
    @ObservationIgnored public var onLookAtVoice: () -> Void = {}
    @ObservationIgnored public var onTryVoice: () -> Void = {}
    /// Send what is written to the session picked.
    @ObservationIgnored public var onTell: () -> Void = {}
    /// What is said aloud here goes to this session ("": the Mac chooses).
    @ObservationIgnored public var onChoose: (String) -> Void = { _ in }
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
