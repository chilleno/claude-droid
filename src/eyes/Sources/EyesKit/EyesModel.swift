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

// MARK: the app's engine

/// Keeps the connection to the Mac and turns what it sends into what the screen shows, what
/// is said and what the camera does.
public final class Eyes: NSObject, NetServiceBrowserDelegate, NetServiceDelegate {
    public let model = EyesModel()
    let link: DeviceLink
    let platform: Platform
    let voice = Voice()
    let camera: Camera
    public let listening: Listening
    let finder: PersonFinder
    let viewCamera: ViewCamera
    private let store: UserDefaults
    private let browser = NetServiceBrowser()
    private var services: [NetService] = []
    private var timer: Timer?
    private var shownUntil: Date?
    private var lastStatus: DeviceStatus?
    /// The Talk button: the id being recorded, the one whose words are awaited, when the
    /// button went down, and whether that press began the recording.
    private var talkId = "", dictating = "", talkDown = Date.distantPast, talkBegan = false
    /// The id of what was last written for a session and is not answered yet.
    private var telling = ""
    /// Messages are wanted here: the switch is on and the device takes part.
    private var takesMessages: Bool { model.messagesOn && model.attending }
    /// False where no camera may be opened (the checks): following is then only pretended.
    public var findsPeople = true
    /// What to do when Claude wants to be heard: the app may play a sound of its own.
    public var onNotice: () -> Void = {}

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
        model.onUnpair = { [unowned self] in _ = link.unpair(); model.mac = nil; model.there = false; model.asks = []; model.shown = nil }
        model.onSwitches = { [unowned self] in keepSwitches() }
        model.onAnswer = { [unowned self] ask, reply in
            link.reply(id: ask.id, reply: reply)
            model.asks.removeAll { $0.id == ask.id }
        }
        // OK on what is shown also ends its being read aloud.
        model.onDismissShown = { [unowned self] in model.shown = nil; shownUntil = nil; voice.hush() }
        model.onStopFollowing = { [unowned self] in setFollowing(false); tick() }
        model.onLookAtVoice = { [unowned self] in
            let about = Voice.about(language: Locale.preferredLanguages.first ?? "en-US")
            model.voiceName = about.name; model.voiceNatural = about.natural
        }
        model.onTryVoice = { [unowned self] in voice.say(Locale.preferredLanguages.first?.hasPrefix("es") == true ? "Las pruebas pasan. No queda nada por hacer." : "The tests pass. Nothing is left to do.") }
        model.onAttend = { [unowned self] on in
            model.attending = on
            store.set(on, forKey: "attending")
            if !on {
                if model.talking { endTalk(wanted: false) }
                model.asks = []; model.shown = nil; model.sessions = []; model.sessionsOpen = false; model.words = ""; voice.hush()
            }
            applyListening()
            tick()
        }
        model.onOpen = { [unowned self] session in link.open(session: session) }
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
        // Stopped here: the Mac is told, so that it asks no more.
        model.onStopWatching = { [unowned self] in
            guard model.watched else { return }
            model.watched = false
            link.unwatch()
            applyWatching()
        }
        viewCamera.onView = { [weak self] picture in
            guard let self, self.model.watched, !self.model.following else { return }
            self.link.view(picture: picture, person: [])
        }
        listening.onStop = { [weak self] in if self?.model.following == true { self?.model.onStopFollowing() } }
        voice.onSpeaking = { [weak self] on in self?.model.speaking = on; self?.listening.muted = on }
        listening.onHeard = { [weak self] id in self?.link.heard(id: id); self?.model.listening = true; self?.model.words = "" }
        listening.onSound = { [weak self] id, samples in self?.link.sound(id: id, samples: samples) }
        listening.onEnd = { [weak self] id in self?.link.heardEnd(id: id); self?.model.listening = false }
        finder.onTarget = { [weak self] bearing, distance, sure in self?.link.target(bearing: bearing, distance: distance, sure: sure) }
        finder.onPose = { [weak self] x, y, heading, tilt in self?.link.pose(x: x, y: y, heading: heading, tilt: tilt) }
        finder.onView = { [weak self] picture, person in
            guard let self, self.model.watched else { return }
            self.link.view(picture: picture, person: person)
        }
    }

    public func start() {
        browser.delegate = self
        browser.searchForServices(ofType: "_claudedroid._tcp.", inDomain: "local.")
        timer = Timer.scheduledTimer(withTimeInterval: 0.2, repeats: true) { [weak self] _ in self?.tick() }
        tick()
    }

    public func stop() { timer?.invalidate(); link.stop(); listening.stop(); finder.stop(); viewCamera.stop() }

    /// Show what would be said without saying it (the checks run without a sound).
    public func setSilent(_ silent: Bool) { voice.silent = silent }

    /// For the checks, where no microphone and no camera are used: as if this had been said
    /// after the name, and as if the person to follow were there.
    public func pretendHeard(_ samples: [Float]) {
        let id = UUID().uuidString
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
    public func pretendTarget(bearing: Float, distance: Float, sure: Float) { link.target(bearing: bearing, distance: distance, sure: sure) }
    public func pretendPose(x: Float, y: Float, heading: Float, tilt: Float) { link.pose(x: x, y: y, heading: heading, tilt: tilt) }

    /// The names the phone answers to: told by the app (the same as Droid Ears' by default).
    public func setNames(_ names: [String]) { listening.names = names; applyListening() }

    private func keepSwitches() {
        store.set(model.name, forKey: "name")
        store.set(model.cameraOn, forKey: "camera")
        store.set(model.microphoneOn, forKey: "microphone")
        store.set(model.messagesOn, forKey: "messages")
        if !model.messagesOn { model.asks = []; model.shown = nil }
        if !model.cameraOn, model.following { setFollowing(false) }
        if !model.cameraOn { model.onStopWatching() }
        applyListening()
        tick()
    }

    /// The recording ends. `wanted`: its words are awaited; otherwise they are thrown away
    /// when they come.
    private func endTalk(wanted: Bool) {
        listening.endTalk()
        model.talking = false
        if wanted { awaitWords(talkId) } else { model.talkWords = "" }
        talkId = ""
    }

    private func awaitWords(_ id: String) {
        dictating = id
        model.understanding = true
        // The Mac answers within seconds; when it does not, the button is free again.
        DispatchQueue.main.asyncAfter(deadline: .now() + 45) { [weak self] in
            guard let self, self.dictating == id else { return }
            self.dictating = ""; self.model.understanding = false
            self.model.talkNote = "The Mac did not answer. Try again."
        }
    }

    private func applyListening() {
        if model.microphoneOn, model.attending, model.there, platform.front() { listening.start() } else { listening.stop() }
    }

    private func setFollowing(_ on: Bool) {
        let can = on && model.cameraOn && platform.front()
        model.following = can
        listening.watchForStop = can
        // One camera, one user at a time: the view's own camera lets go before the finder
        // takes it, and takes it back after.
        if can { applyWatching() }
        if can, findsPeople { finder.start() } else { finder.stop() }
        if !can { applyWatching() }
    }

    /// Who sends the pictures while the Mac watches: the person finder while following
    /// (it has the camera then), the view's own camera otherwise. Nobody while a photo is
    /// taken, the camera is off, or the app is not in front.
    private func applyWatching() {
        let can = model.watched && model.cameraOn && platform.front()
        finder.watched = can && model.following
        if can, !model.following, !model.looking { viewCamera.start() } else { viewCamera.stop() }
    }

    /// Five times a second: the phone's state to the Mac, and what the Mac sent.
    func tick() {
        let (battery, charging) = platform.battery()
        let status = DeviceStatus(model: platform.model, battery: battery, charging: charging, front: platform.front(),
                                  camera: model.cameraOn, microphone: model.microphoneOn && model.attending, messages: takesMessages, following: model.following)
        if status != lastStatus { lastStatus = status; link.setStatus(status: status); applyListening(); applyWatching() }
        if let until = shownUntil, Date() >= until { model.shown = nil; shownUntil = nil }
        for event in link.events() { take(event) }
        if model.there != link.there() { model.there = link.there(); applyListening() }
    }

    func take(_ event: DeviceEvent) {
        switch event {
        case .connected(let mac):
            model.mac = mac; model.there = true; model.note = ""
            // The camera is asked for now, while the user is at the phone: asked at the
            // first photo, the question would sit under the sign and the photo would be late.
            if model.cameraOn, findsPeople { camera.askOnce() }
            applyListening()
        case .disconnected(let why):
            model.there = false; model.note = why; model.asks = []; model.sessions = []; model.telling = false
            model.watched = false
            if model.following { setFollowing(false) }
            applyWatching()
            applyListening()
        case .ask(let ask):
            guard takesMessages else { return }
            if !model.asks.contains(where: { $0.id == ask.id }) { model.asks.append(ask); onNotice() }
        case .cancel(let id):
            model.asks.removeAll { $0.id == id }
        case .show(let id, let title, let text, let seconds):
            guard takesMessages else { link.done(id: id, problem: model.attending ? "Messages are switched off on the device." : "That device is not listening right now: someone has to press “Listen here” on it."); return }
            model.shown = ShownText(id: id, title: title, text: text)
            shownUntil = seconds > 0 ? Date().addingTimeInterval(TimeInterval(seconds)) : nil
            onNotice()
            link.done(id: id, problem: "")
        case .speak(let id, let text):
            guard takesMessages else { link.done(id: id, problem: model.attending ? "Messages are switched off on the device." : "That device is not listening right now: someone has to press “Listen here” on it."); return }
            voice.say(text)
            link.done(id: id, problem: "")
        case .look(let id, let which):
            look(id: id, which: which)
        case .words(_, let text):
            model.words = text
        case .follow(let on):
            setFollowing(on)
        case .watch(let on):
            // The screen says so for as long as it lasts.
            model.watched = on && model.cameraOn
            applyWatching()
        case .sessions(let sessions):
            model.sessions = takesMessages ? sessions : []
            if let picked = model.picked, !sessions.contains(where: { $0.id == picked }) { model.picked = nil }
        case .dictated(let id, let text, let problem):
            guard id == dictating else { return }
            dictating = ""; model.understanding = false; model.talkWords = ""
            guard !text.isEmpty else { model.talkNote = problem.isEmpty ? "Nothing was understood. Try again." : problem; return }
            // The words land where they are read before they are sent, as on the Mac.
            model.writing = model.writing.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? text : model.writing + " " + text
            if model.picked == nil { model.picked = model.sessions.first { $0.chosen }?.id ?? (model.sessions.count == 1 ? model.sessions.first?.id : nil) }
            model.toldNote = ""
            model.sessionsOpen = true
        case .lines(let session, let lines):
            if session == model.picked { model.lines = lines }
        case .told(let id, let session, let problem):
            guard id == telling else { return }
            telling = ""; model.telling = false
            model.toldFailed = !problem.isEmpty
            model.toldNote = problem.isEmpty ? "Sent to \(session)" : problem
            if problem.isEmpty { model.writing = "" }
        case .names(let names):
            model.names = names
            setNames(names)
        }
    }

    /// One photo, because the Mac asked. The screen says so before and while it is taken.
    private func look(id: String, which: String) {
        guard model.cameraOn else { link.done(id: id, problem: "The camera is switched off on the device."); return }
        guard platform.front() else { link.done(id: id, problem: "The device's app is not in front: its camera cannot be used."); return }
        model.looking = true
        // The photo needs the camera to itself.
        applyWatching()
        camera.take(which) { [weak self] picture, problem in
            DispatchQueue.main.async {
                guard let self else { return }
                // The sign stays a moment longer than the photo takes: long enough to be seen.
                DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) { self.model.looking = false; self.applyWatching() }
                if let picture { self.link.photo(id: id, picture: picture) }
                else { self.link.done(id: id, problem: problem ?? "The photo could not be taken.") }
            }
        }
    }

    // MARK: pairing

    private func pair() {
        let address: String
        if model.chosen == "typed" { address = model.typedAddress.trimmingCharacters(in: .whitespaces) }
        else if let mac = model.found.first(where: { $0.id == model.chosen }), !mac.address.isEmpty { address = mac.address }
        else { model.pairNote = "That Mac's address is not known yet; wait a moment or type it."; return }
        model.pairing = true
        model.pairNote = ""
        let (code, name) = (model.code, model.name)
        DispatchQueue.global().async { [weak self] in
            guard let self else { return }
            let result = self.link.pair(address: address, code: code, name: name)
            DispatchQueue.main.async {
                self.model.pairing = false
                self.model.code = ""
                self.model.pairNote = result.ok ? "" : "Not paired: \(result.text)"
                if result.ok { self.model.mac = result.text }
            }
        }
    }

    // MARK: finding Macs (Bonjour)

    public func netServiceBrowser(_ browser: NetServiceBrowser, didFind service: NetService, moreComing: Bool) {
        services.append(service)
        service.delegate = self
        service.resolve(withTimeout: 5)
        if !model.found.contains(where: { $0.id == service.name }) {
            model.found.append(FoundMac(id: service.name, name: service.name, address: ""))
        }
        if model.chosen == nil, model.found.count == 1 { model.chosen = service.name }
    }

    public func netServiceBrowser(_ browser: NetServiceBrowser, didRemove service: NetService, moreComing: Bool) {
        model.found.removeAll { $0.id == service.name }
        services.removeAll { $0 == service }
    }

    public func netServiceDidResolveAddress(_ sender: NetService) {
        guard let host = sender.hostName, let index = model.found.firstIndex(where: { $0.id == sender.name }) else { return }
        let trimmed = host.hasSuffix(".") ? String(host.dropLast()) : host
        model.found[index].address = "\(trimmed):\(sender.port)"
        // A Mac of the paired one's name: where to look when the kept address does not
        // answer. Whether it is the paired Mac, the connection finds out.
        if sender.name == model.mac { link.seenAt(host: trimmed, port: UInt16(sender.port)) }
    }
}
