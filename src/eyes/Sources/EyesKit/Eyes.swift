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
    var shownUntil: Date?
    var lastStatus: DeviceStatus?
    /// The Talk button: the id being recorded, the one whose words are awaited, when the
    /// button went down, and whether that press began the recording.
    var talkId = "", dictating = "", talkDown = Date.distantPast, talkBegan = false
    /// The id of what was last written for a session and is not answered yet.
    var telling = ""
    /// Messages are wanted here: the switch is on and the device takes part.
    var takesMessages: Bool { model.messagesOn && model.attending }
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
        wireTalk()
        wireSight()
        listening.onStop = { [weak self] in if self?.model.following == true { self?.model.onStopFollowing() } }
        voice.onSpeaking = { [weak self] on in self?.model.speaking = on; self?.listening.muted = on }
        listening.onHeard = { [weak self] id in self?.link.heard(id: id); self?.model.listening = true; self?.model.words = "" }
        listening.onSound = { [weak self] id, samples in self?.link.sound(id: id, samples: samples) }
        listening.onEnd = { [weak self] id in self?.link.heardEnd(id: id); self?.model.listening = false }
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

    func keepSwitches() {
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



    func applyListening() {
        if model.microphoneOn, model.attending, model.there, platform.front() { listening.start() } else { listening.stop() }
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


}
