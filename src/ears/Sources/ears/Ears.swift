import AVFoundation
import AppKit
import Carbon.HIToolbox
import CoreAudio
import FluidAudio
import AppCore
import Foundation

// MARK: the ears

/// The ears' shell. Every decision — when a recording starts and ends, what Esc means, what
/// is pasted where — is taken by the Rust core (`EarsCore`, core/droid-core/src/ears). This
/// class owns what only macOS hands out: the microphone, the key, the speech model, the
/// sound, the pasting, the windows. It reports what happens to the core and carries out the
/// effects the core answers with, in order, and does nothing else.
final class Ears {
    let core: EarsCore
    let handler: String
    let port: Int
    let mode: String
    let droid: DroidService
    /// The update check; only as an app.
    var updates: Updates?

    /// Name of the push-to-talk key the hotkey watches.
    var keyName = "right_option"
    var keyWatched = false             // macOS lets us see the key
    /// Perl script and library of the media helper, for pausing what plays while recording.
    var mediaHelper: [String] = []
    var pausedMedia = false
    /// Changes each time the sound is quieted or brought back, so a slow pause knows it is stale.
    var quietToken = 0
    var menuBar: MenuBar?
    var historyWindow: HistoryWindow?
    lazy var sessionsWindow = SessionsWindow(ears: self)
    lazy var pendingWindow = PendingWindow(ears: self)
    lazy var attentionWindow = AttentionWindow(ears: self)
    lazy var droidViewWindow = DroidViewWindow()
    lazy var devicesWindow = DevicesWindow(pair: { [unowned self] in openSettings(tab: SettingsTab.devices) })
    /// The first-run setup window, and what it needs from the ears while it is open.
    var setup: SetupWindow?
    var settingsWindow: SettingsWindow?
    /// The Mac's own reactions when Claude finishes or needs you. No beep while recording:
    /// the microphone would hear it.
    lazy var macReactions: MacReactions = {
        let reactions = MacReactions(dataHome: dataHome)
        // The Mac's own sound is for when no droid makes one: with the droid switched on and
        // linked to this app, it reacts itself (its own hook tells it).
        reactions.maySound = { [unowned self] in phase == .idle && !(EarsPlugins.droidOn && droid.state == "connected") }
        reactions.mayLook = { [unowned self] in !asks.isShowing && !reminders.isShowing }
        return reactions
    }()
    /// The home session's reminders and alarms, when they ring: at the top of the screen.
    lazy var reminders: ReminderPanels = {
        let panels = ReminderPanels(dataHome: dataHome)
        panels.maySound = { [unowned self] in phase == .idle }
        panels.mayLook = { [unowned self] in !asks.isShowing }
        panels.onOpenHome = { [unowned self] in sessionsWindow.showHome() }
        return panels
    }()
    /// Claude's questions and permissions, answered at the top of the screen.
    lazy var asks = Asks(dataHome: dataHome, ears: self)
    /// Questions and notices from other computers (Droid Link), when switched on.
    lazy var remote = RemoteReceiving()
    /// Phones with Droid Eyes: what they hear after the name is understood here.
    lazy var devices = Devices(ears: self)
    var started = false
    var onLevel: ((Double) -> Void)?
    /// While an answer is being spoken into the question panel: the loudness goes there
    /// too, and so do the words as they are understood — true when it showed them, and the
    /// box at the bottom of the screen then stays away.
    var onAskLevel: ((Double) -> Void)?
    var onAskWords: ((String, Bool) -> Bool)?
    /// Takes a finished transcription instead of pasting it (the setup window's try-out).
    var capture: ((String) -> Bool)? { didSet { core.setCapture(on: capture != nil) } }
    private var canTranscribe = true

    var engine = AVAudioEngine()
    var engineObserver: NSObjectProtocol?
    var lastSound = Date()             // when the microphone last delivered anything
    var micWorking = true
    var micOn = false                  // the microphone is open (macOS shows it in use)
    var micTriedAt = Date.distantPast
    var micNeededAt = Date.distantPast
    /// The input the microphone was opened on, and its format: a "devices changed" that
    /// changed neither (headphones switching their own mode as the microphone opens) only
    /// needs the same engine started again, not a new one.
    var micDevice = AudioObjectID(0)
    var micFormat = (rate: 0.0, channels: AVAudioChannelCount(0))
    var micChanges = 0
    var micWatchdog: DispatchSourceTimer?
    let wanted = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 16000, channels: 1, interleaved: false)!
    var speechModel: SpeechModel
    lazy var transcriber = Transcriber(model: speechModel)
    let panel = PreviewPanel()
    var hotkey: Hotkey?
    var timers: [DispatchSourceTimer] = []

    // What the menu and the setup window show. The core holds the values.
    var names: [String] { core.settings().names }
    var wake: Bool { core.settings().wake }
    var pause: Double { core.settings().pause }
    var quietMode: String {
        switch core.settings().quiet { case .mute: return "mute"; case .pause: return "pause"; case .off: return "off" }
    }
    var phase: EarsPhase { core.phase() }
    var listening: Bool { core.listening() }
    var history: HistoryFile { core.history() }

    /// Seconds on a clock that never jumps: what the core measures time with.
    var now: Double { ProcessInfo.processInfo.systemUptime }

    init(options: EarsOptions, handler: String, port: Int) {
        self.handler = handler
        self.port = port
        mode = options.press
        keyName = options.key
        speechModel = SpeechModel.named(options.model)
        droid = DroidService(port: port)
        core = EarsCore(options: options)
    }

    func openSettings(tab: Int? = nil) {
        if settingsWindow == nil { settingsWindow = SettingsWindow(ears: self) }
        settingsWindow?.show(tab: tab)
    }

    func openSetup(step: Int? = nil) {
        if setup == nil { setup = SetupWindow(ears: self) }
        setup?.show(step: step)
    }

    /// Start listening, unless that already happened (the setup window may get there first).
    /// A saved prompt was picked in the box: it goes where the words would have gone.
    func usePrompt(_ prompt: SavedPrompt) {
        let front = NSWorkspace.shared.frontmostApplication?.bundleIdentifier
        apply(core.instead(text: prompt.text, frontApp: front, now: now))
    }

    func startOnce() {
        guard !started else { return }
        start(keyName: keyName)
    }

    func start(keyName: String) {
        started = true
        // Phones that can play it read answers in the voice made here (Settings › Devices).
        voiceMakerSet(maker: MacVoice.shared)
        panel.onPrompt = { [unowned self] prompt in usePrompt(prompt) }
        if micNeeded, !startMicrophone() {
            print("ERROR: cannot start the microphone (no input, or macOS refused it)")
            exit(3)
        }
        let watchdog = DispatchSource.makeTimerSource(queue: .main)
        watchdog.schedule(deadline: .now() + 3, repeating: 3)
        watchdog.setEventHandler { [unowned self] in
            if micOn, Date().timeIntervalSince(lastSound) > 3 { restartMicrophone("no sound arriving") }
            // The key could not be watched yet (Accessibility just granted?): try again.
            if keyWatched != Hotkey.allowed {
                keyWatched = hotkey?.start() ?? false
                print(keyWatched ? "keyboard: allowed now — key \(keyName) works"
                                 : "KEY_BLOCKED: macOS no longer lets this app see the keyboard")
            }
        }
        watchdog.resume()
        micWatchdog = watchdog

        self.keyName = keyName
        let key = Hotkey(name: keyName) ?? Hotkey(name: "none")!
        if key.keyCode == -1, keyName != "none" { print("ERROR: unknown key \(keyName)"); self.keyName = "none" }
        key.onDown = { [unowned self] in openMicrophone(); apply(core.keyDown(now: now)) }
        key.onUp = { [unowned self] in apply(core.keyUp(now: now)) }
        key.onEscape = { [unowned self] in escapePressed() }
        hotkey = key
        keyWatched = key.start()
        if !keyWatched {
            print("KEY_BLOCKED: macOS does not let this app see the keyboard, so the key and Esc do nothing. Allow \(appMode ? "Droid Ears" : "the app that started the ears") under System Settings > Privacy & Security > Accessibility (if it is listed and already on, remove it with the minus button and add it again). Voice start still works.")
        }

        // The core's clock: countdowns, the live preview and the settings file are looked at
        // ten times a second, whether sound arrives or not.
        let tick = DispatchSource.makeTimerSource(queue: .main)
        tick.schedule(deadline: .now() + 0.1, repeating: 0.1)
        tick.setEventHandler { [unowned self] in
            // During setup, before the model is downloaded, there is nothing to listen with.
            let can = !(setup?.isVisible == true && !speechModel.installed)
            if can != canTranscribe { canTranscribe = can; core.setCanTranscribe(on: can) }
            apply(core.tick(now: now))
            followMicrophone()
            // What the plugin's hook left for this Mac: a sound, the droid at the top of the screen.
            if appMode { asks.poll(); reminders.poll(); macReactions.poll(); devices.poll() }
        }
        tick.resume()
        // Give the model's memory back after a quiet while — unless the name must be spotted,
        // which needs it all the time.
        let idle = DispatchSource.makeTimerSource(queue: .main)
        idle.schedule(deadline: .now() + 60, repeating: 60)
        idle.setEventHandler { [unowned self] in
            if !listening, phase == .idle { Task { await transcriber.unloadIfIdle(300) } }
        }
        idle.resume()
        timers = [tick, idle]

        let window = HistoryWindow(history: history) { [unowned self] text in
            paste(text, into: NSWorkspace.shared.frontmostApplication?.localizedName ?? "the app in front", known: false)
        }
        historyWindow = window
        if appMode { updates = Updates(ears: self); updates?.start() }
        if appMode, SettingsFile(path: dataHome + "/config").get(key: "remote_receive") == "on" { remote.set(true) }
        // The home session: kept open in iTerm2 while it is switched on in Settings (off until
        // then); the core looks every few seconds.
        if appMode { homeKeep() }
        menuBar = MenuBar(history: history, window: window, ears: self)
        installMainMenu(ears: menuBar)
        if appMode, setup?.isVisible != true {
            // Ask for Accessibility under the app's own name (the key and the pasting need it),
            // and show a window so that opening the app visibly does something.
            window.show()
            if !accessibilityAllowed(prompt: false) { explainAccessibility() }
        }
        // During setup a missing model is downloaded by its own step, when the user says so.
        if listening, setup?.isVisible != true || speechModel.installed { Task { try? await transcriber.load() } }
        print("permissions — accessibility: \(AXIsProcessTrusted() ? "yes" : "NO") · input monitoring: \(CGPreflightListenEventAccess() ? "yes" : "no")")
        print("core: \(coreVersion())")
        print(scrubbedSession.isEmpty ? "environment: no Claude session variables"
              : "environment: removed \(scrubbedSession.count) inherited Claude variables (\(scrubbedSession.joined(separator: " ")))")
        print("EARS READY — key: \(keyWatched ? self.keyName : "none") (\(mode))"
              + (listening ? " · name: \(names.joined(separator: " / "))" : ""))
    }

    // MARK: carrying out what the core asks

    /// The core's answer to an event: things to do, in this order.
    func apply(_ effects: [EarsEffect]) {
        for effect in effects {
            switch effect {
            case .level(let level):
                panel.level(Double(level))
                onLevel?(Double(level))
                onAskLevel?(Double(level))
            case .showBox(let text, let dim):
                if onAskWords?(text, dim) != true { panel.show(text, dim: dim) }
            case .hideBox:
                panel.hide()
            case .boxCountdown(let remaining, let total, let kind):
                switch kind {
                case .silence: panel.countdown(remaining, of: total)
                case .escape: panel.countdown(remaining, of: total, text: "press Esc again to cancel — %.1f s")
                case .limit: panel.countdown(remaining, of: total, text: "recording limit — stops and pastes in %.0f s")
                }
            case .clearCountdown:
                panel.countdown(nil)
            case .holdEscape(let on):
                // Esc belongs to us only while recording; the rest of the time it is the apps' own.
                hotkey?.grabEscape(on)
            case .transcribe(let job, let samples):
                Task {
                    let text = await transcriber.transcribe(samples)
                    await MainActor.run {
                        let front = NSWorkspace.shared.frontmostApplication?.bundleIdentifier
                        self.apply(self.core.transcribed(job: job, text: text, frontApp: front, now: self.now))
                    }
                }
            case .translate(let job, let text, let from, let to):
                // The Mac's own translator; nothing comes back when the words are not in
                // the language to translate from, and they are then pasted as said.
                // The words stand still while this runs: say what is going on.
                let names = ["en": "English", "es": "Spanish"]
                panel.countdown(nil)
                // In the question panel when the answer is being spoken there, else in the box.
                if onAskWords?(text + "\n— translating into \(names[to] ?? to)…", false) != true {
                    panel.busy("Translating into \(names[to] ?? to)…")
                }
                Task {
                    let translation = await Translator.translate(text, from: from, to: to)
                    await MainActor.run {
                        self.panel.busy(nil)
                        let front = NSWorkspace.shared.frontmostApplication?.bundleIdentifier
                        self.apply(self.core.translated(job: job, text: translation, frontApp: front, now: self.now))
                    }
                }
            case .quietSound(let on, let how):
                quietToken += 1
                if on { quiet(how) } else { resumeMedia() }
            case .copy(let text):
                copyToClipboard(text)
            case .paste(let text, let app, let known):
                paste(text, into: app, known: known)
            case .runHandler(let job, let text):
                // "Own" mode: a separate Claude answers. The script that runs it takes a while.
                DispatchQueue.global().async { [self] in
                    let answer = run(handler, ["heard", text])
                    DispatchQueue.main.async { self.apply(self.core.handlerAnswered(job: job, answer: answer, now: self.now)) }
                }
            case .toHome(let text):
                // Said after the wake word: to the home session, whatever window is in front.
                // The box says where it went for a moment; the words are on the clipboard too.
                DispatchQueue.global().async {
                    let handed = homeSaid(text: text)
                    DispatchQueue.main.async { [self] in
                        let said = handed.problem.isEmpty ? (handed.waits ? "Goes to \(handed.session) once it is idle" : "Sent to \(handed.session)") : "Not sent: \(handed.problem)"
                        print("HOME: \(said)")
                        guard phase == .idle else { return }
                        panel.show(said + "\n" + text)
                        DispatchQueue.main.asyncAfter(deadline: .now() + 3) { [self] in if phase == .idle { panel.hide() } }
                    }
                }
            case .captured(let text):
                _ = capture?(text)
            case .historyChanged:
                historyWindow?.refreshIfVisible()
            case .applyKey(let name):
                if hotkey?.set(name: name) == true { keyName = name }
            case .applyModel(let id):
                useModel(id)
            case .settingsChanged:
                settingsWindow?.refreshIfVisible()   // the menu reads the settings when it opens
            case .log(let line):
                print(line)
            case .react(let event):
                // The droid reacts to being listened to, when there is one.
                if port > 0, SettingsFile(path: dataHome + "/config").get(key: "droid") == "on" { droid.host.notify(event: event) }
            }
        }
    }

    /// Esc. True when it was ours — a recording is running — so it is kept from the app in front.
    func escapePressed() -> Bool {
        let recording = phase == .recording
        apply(core.escape(now: now))
        return recording
    }

    /// Put the words on the clipboard and paste them into the window in front. Return is
    /// never pressed: sending is the user's.
    func paste(_ text: String, into app: String, known: Bool) {
        guard accessibilityAllowed(prompt: true) else {
            print("    ACCESSIBILITY_NEEDED: allow Droid Ears under System Settings > Privacy & Security > Accessibility. The text is on the clipboard.")
            return
        }
        copyToClipboard(text)
        usleep(80000)
        press(9, command: true)   // Cmd-V
        print("    pasted into \(app)\(known ? "" : " (not recognised as Claude)") — press Return to send")
    }

    /// A speech model chosen outside the app: load it, and stay with the old one if that fails.
    func useModel(_ id: String) {
        guard let model = SpeechModel.all.first(where: { $0.id == id }), model.id != speechModel.id else { return }
        let before = speechModel
        Task {
            await transcriber.use(model)
            do {
                try await transcriber.load()
                await MainActor.run {
                    self.speechModel = model
                    speechModelName = model.name + " · on this Mac"
                    print("speech model in use: \(model.name)")
                }
            } catch {
                await transcriber.use(before)
                print("speech model \(model.name) could not be loaded (\(error.localizedDescription)); keeping \(before.name)")
            }
        }
    }

    // MARK: the microphone

    /// The microphone is open only when something listens: a recording, starting by the name,
    /// or the setup window's meter. The rest of the time macOS shows it unused.
    var micNeeded: Bool { listening || phase != .idle || setup?.isVisible == true }

    /// Open or close the microphone to match what is needed; looked at ten times a second.
    func followMicrophone() {
        if micNeeded {
            micNeededAt = Date()
            // A microphone that would not open is tried again every 3 s, not every tick.
            if !micOn, Date().timeIntervalSince(micTriedAt) > 3 { openMicrophone() }
        } else if micOn, Date().timeIntervalSince(micNeededAt) > 30 {
            // Kept a while after the last use: each opening makes Bluetooth headphones change
            // their mode, which takes a moment and the first words with it.
            closeMicrophone()
        }
    }

    /// A recording is about to start: the sound must already be arriving.
    func openMicrophone() {
        guard !micOn else { return }
        micTriedAt = Date()
        restartMicrophone("needed")
    }

    func closeMicrophone() {
        if let engineObserver { NotificationCenter.default.removeObserver(engineObserver) }
        engineObserver = nil
        engine.inputNode.removeTap(onBus: 0)
        engine.stop()
        engine = AVAudioEngine()
        micOn = false
        print("microphone closed (nothing listens)")
    }

    /// (Re)connect to the current default microphone. False when it cannot be started.
    ///
    /// Every start uses a new engine and asks for the sound in the device's own format. An old
    /// engine can still describe a microphone that is gone or changed (headphones taken off,
    /// the Mac woke up), and putting a tap on it with that stale format makes AVFoundation
    /// raise an exception that ends the app.
    func startMicrophone() -> Bool {
        if let engineObserver { NotificationCenter.default.removeObserver(engineObserver) }
        engineObserver = nil
        engine.stop()   // the old engine and its tap are dropped whole
        micOn = false
        guard AVCaptureDevice.default(for: .audio) != nil else { return false }
        engine = AVAudioEngine()
        let input = engine.inputNode
        let hardware = input.inputFormat(forBus: 0)
        guard hardware.sampleRate > 0, hardware.channelCount > 0 else { return false }
        let wanted = self.wanted
        var converter: AVAudioConverter?     // used only by the tap, on its own thread
        input.installTap(onBus: 0, bufferSize: 2048, format: nil) { [weak self] buffer, _ in
            if converter == nil || converter?.inputFormat != buffer.format {
                converter = AVAudioConverter(from: buffer.format, to: wanted)
            }
            guard let converter, let samples = Ears.convert(buffer, with: converter, to: wanted) else { return }
            DispatchQueue.main.async { self?.lastSound = Date(); self?.take(samples) }
        }
        engine.prepare()
        do { try engine.start() } catch { return false }
        micOn = true
        lastSound = Date()
        micDevice = Ears.defaultInput()
        micFormat = (hardware.sampleRate, hardware.channelCount)
        // macOS stops the engine whenever the sound devices change. Without this the ears go
        // deaf for good.
        engineObserver = NotificationCenter.default.addObserver(
            forName: .AVAudioEngineConfigurationChange, object: engine, queue: .main
        ) { [weak self] _ in
            DispatchQueue.main.async { self?.soundDevicesChanged() }
        }
        return true
    }

    /// The sound devices changed. They come in bursts (Bluetooth headphones change their mode
    /// when a microphone opens, several times): look once the burst is over. The same input
    /// in the same format: start the same engine again. Anything else: a new engine. A new
    /// engine for every one of them made the microphone go on and off in a loop and lose
    /// what was said meanwhile.
    func soundDevicesChanged() {
        micChanges += 1
        let turn = micChanges
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak self] in
            guard let self, turn == self.micChanges, self.micOn else { return }
            let now = self.engine.inputNode.inputFormat(forBus: 0)
            let same = Ears.defaultInput() == self.micDevice && now.sampleRate == self.micFormat.rate && now.channelCount == self.micFormat.channels
            if same {
                if self.engine.isRunning { return }
                if (try? self.engine.start()) != nil { self.lastSound = Date(); return }
            }
            self.restartMicrophone("sound devices changed")
        }
    }

    /// The input macOS uses now.
    static func defaultInput() -> AudioObjectID {
        var device = AudioObjectID(0)
        var size = UInt32(MemoryLayout<AudioObjectID>.size)
        var address = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyDefaultInputDevice,
                                                 mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
        AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size, &device)
        return device
    }

    func restartMicrophone(_ why: String) {
        let ok = startMicrophone()
        if why == "needed" {
            if ok || micWorking { print(ok ? "microphone opened" : "microphone cannot be opened — retrying every 3 s") }
        } else if ok != micWorking || ok {
            print(ok ? "microphone restarted (\(why))" : "microphone lost (\(why)) — retrying every 3 s")
        }
        micWorking = ok
        if !ok { lastSound = .distantPast }
    }

    /// Any input format -> 16 kHz mono Float32.
    static func convert(_ buffer: AVAudioPCMBuffer, with converter: AVAudioConverter, to wanted: AVAudioFormat) -> [Float]? {
        guard buffer.frameLength > 0, buffer.format.sampleRate > 0 else { return nil }
        let capacity = AVAudioFrameCount(Double(buffer.frameLength) * 16000 / buffer.format.sampleRate) + 64
        guard let out = AVAudioPCMBuffer(pcmFormat: wanted, frameCapacity: capacity) else { return nil }
        var fed = false
        var error: NSError?
        converter.convert(to: out, error: &error) { _, status in
            if fed { status.pointee = .noDataNow; return nil }
            fed = true
            status.pointee = .haveData
            return buffer
        }
        guard error == nil, let channel = out.floatChannelData else { return nil }
        return Array(UnsafeBufferPointer(start: channel[0], count: Int(out.frameLength)))
    }

    /// Called on the main queue with each chunk of microphone sound.
    func take(_ samples: [Float]) {
        guard !samples.isEmpty else { return }
        apply(core.audio(samples: samples, now: now))
    }

    /// The key, Esc and the pasting need Accessibility. Say so in a window of our own, with a
    /// button that goes to the right place — the system's own prompt is easy to miss.
    func explainAccessibility() {
        let alert = NSAlert()
        alert.messageText = "Droid Ears needs Accessibility"
        alert.informativeText = """
            Without it the push-to-talk key, Esc and the pasting do nothing. Starting by voice still works.

            In System Settings > Privacy & Security > Accessibility:
            1. If "Droid Ears" is already in the list, select it and remove it with the − button.
            2. Press +, choose Droid Ears in your Applications folder, and switch it on.

            The key starts working a few seconds later, without a restart.
            """
        alert.addButton(withTitle: "Open Accessibility Settings")
        alert.addButton(withTitle: "Later")
        NSApp.activate(ignoringOtherApps: true)
        if alert.runModal() == .alertFirstButtonReturn {
            NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")!)
            NSWorkspace.shared.activateFileViewerSelecting([Bundle.main.bundleURL])
        }
    }

    // MARK: settings changed from the menu

    func setKey(_ name: String) {
        guard hotkey?.set(name: name) == true else { return }
        keyName = name
        apply(core.setKey(name: name))
    }

    func setPause(_ seconds: Double) { apply(core.setPause(seconds: seconds)) }

    func setQuiet(_ mode: String) { apply(core.setQuiet(mode: mode)) }

    /// A new main name. The other names stay only when the main one did not change.
    func setName(_ name: String) { apply(core.setName(name: name)) }

    func setWake(_ on: Bool) {
        apply(core.setWake(on: on))
        if listening { Task { try? await transcriber.load() } }
    }

    /// Another speech model is loaded and in use: remember it.
    func modelChanged(_ model: SpeechModel) {
        guard model.id != speechModel.id else { return }
        speechModel = model
        speechModelName = model.name + " · on this Mac"
        apply(core.setModel(id: model.id, name: model.name))
    }

    /// The menu's button: start a recording that runs until it is pressed again (or the key is).
    func toggleFromMenu() { openMicrophone(); apply(core.toggle(now: now)) }

    /// Keep a setting for the next start.
    func saveSetting(_ key: String, _ value: String) { core.saveSetting(key: key, value: value) }

    // MARK: the Mac's own sound while recording

    /// Recording started: keep other sound out of it, the way the user chose.
    func quiet(_ how: QuietHow) {
        switch how {
        case .off: break
        case .mute:
            let result = SystemSound.mute()
            if !result.isEmpty { print("    sound: \(result)") }
        case .pause: pauseMediaIfPlaying()
        }
    }

    /// Ask the media helper something ("get", "pause", "play") and return its answer.
    func media(_ command: String) -> String {
        guard mediaHelper.count == 2 else { return "" }
        return run("/usr/bin/perl", [mediaHelper[0], mediaHelper[1], command])
    }

    func mediaIsPlaying() -> Bool {
        media("get").range(of: #""isPlaying"\s*:\s*true"#, options: .regularExpression) != nil
    }

    /// Press the keyboard's Play/Pause media key (toggles whatever macOS has as "now playing").
    func pressMediaKey() {
        for down in [true, false] {
            let data1 = (16 << 16) | ((down ? 0xa : 0xb) << 8)   // 16 = play/pause key
            let event = NSEvent.otherEvent(
                with: .systemDefined, location: .zero,
                modifierFlags: NSEvent.ModifierFlags(rawValue: down ? 0xa00 : 0xb00),
                timestamp: 0, windowNumber: 0, context: nil, subtype: 8, data1: data1, data2: -1)
            event?.cgEvent?.post(tap: .cghidEventTap)
            usleep(20000)
        }
    }

    /// If music or a video is playing, pause it so it is not recorded. First the helper's
    /// pause command; players that ignore it get the media key instead.
    func pauseMediaIfPlaying() {
        guard mediaHelper.count == 2, !pausedMedia else { return }
        let token = quietToken
        DispatchQueue.global().async { [self] in
            guard mediaIsPlaying() else { return }
            var stillRecording = false
            DispatchQueue.main.sync {
                // Asking what plays takes a moment: the recording may be over by now.
                stillRecording = self.phase != .idle && self.quietToken == token && !self.pausedMedia
                if stillRecording { self.pausedMedia = true }
            }
            guard stillRecording else { return }
            _ = media("pause")
            usleep(350_000)
            if mediaIsPlaying() {
                pressMediaKey()
                usleep(350_000)
                print(mediaIsPlaying() ? "    media: could not pause what is playing"
                                       : "    media: paused (media key)")
            } else {
                print("    media: paused")
            }
        }
    }

    /// Recording is over: bring the sound back, and play again what was paused for it —
    /// unless it is already playing.
    func resumeMedia() {
        if SystemSound.muted != nil {
            SystemSound.restore()
            print("    sound: back on")
        }
        guard pausedMedia else { return }
        pausedMedia = false
        DispatchQueue.global().async { [self] in
            usleep(200_000)
            if mediaIsPlaying() { return }
            pressMediaKey()
            usleep(350_000)
            if !mediaIsPlaying() { _ = media("play") }
            print("    media: resumed")
        }
    }

    /// Run a program and return what it printed.
    func run(_ path: String, _ arguments: [String]) -> String {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: path)
        process.arguments = arguments
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = FileHandle.nullDevice
        do { try process.run() } catch {
            print("ERROR: cannot run \(path): \(error.localizedDescription)")
            return ""
        }
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        return String(data: data, encoding: .utf8) ?? ""
    }
}
