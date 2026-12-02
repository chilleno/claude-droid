import DroidCore
import Foundation
import GameController

// MARK: driving the droid with a game controller

/// A control on the controller that can be given a job. The names follow Apple's layout,
/// which is by position: `b` is the right face button on every controller (○ on PlayStation,
/// B on Xbox, A on Switch).
enum PadInput: String, CaseIterable {
    case leftStick = "ls", rightStick = "rs"
    case a, b, x, y, l1, r1, l2, r2, l3, r3, up, right, down, left, menu, options

    var isStick: Bool { self == .leftStick || self == .rightStick }
    static let sticks: [PadInput] = [.leftStick, .rightStick]
    static let buttons: [PadInput] = allCases.filter { !$0.isStick }

    /// Its name when no controller is chosen, or the controller has no name for it.
    var generic: String {
        switch self {
        case .leftStick: return "Left stick"
        case .rightStick: return "Right stick"
        case .a: return "Bottom button (A, ✕)"
        case .b: return "Right button (B, ○)"
        case .x: return "Left button (X, □)"
        case .y: return "Top button (Y, △)"
        case .l1: return "Left shoulder (L1, LB, L)"
        case .r1: return "Right shoulder (R1, RB, R)"
        case .l2: return "Left trigger (L2, LT, ZL)"
        case .r2: return "Right trigger (R2, RT, ZR)"
        case .l3: return "Left stick click (L3)"
        case .r3: return "Right stick click (R3)"
        case .up: return "D-pad up"
        case .right: return "D-pad right"
        case .down: return "D-pad down"
        case .left: return "D-pad left"
        case .menu: return "Menu (Options, ≡, +)"
        case .options: return "View (Create, ⧉, −)"
        }
    }

    /// A label short enough for the controller picture, when macOS has no symbol for it.
    var short: String {
        switch self {
        case .leftStick: return "L"
        case .rightStick: return "R"
        case .up: return "▲"
        case .right: return "▶"
        case .down: return "▼"
        case .left: return "◀"
        case .menu: return "≡"
        case .options: return "⧉"
        default: return rawValue.uppercased()
        }
    }

    func element(_ pad: GCExtendedGamepad?) -> GCControllerElement? {
        switch self {
        case .leftStick: return pad?.leftThumbstick
        case .rightStick: return pad?.rightThumbstick
        default: return button(pad)
        }
    }

    func button(_ pad: GCExtendedGamepad?) -> GCControllerButtonInput? {
        guard let pad else { return nil }
        switch self {
        case .leftStick, .rightStick: return nil
        case .a: return pad.buttonA
        case .b: return pad.buttonB
        case .x: return pad.buttonX
        case .y: return pad.buttonY
        case .l1: return pad.leftShoulder
        case .r1: return pad.rightShoulder
        case .l2: return pad.leftTrigger
        case .r2: return pad.rightTrigger
        case .l3: return pad.leftThumbstickButton
        case .r3: return pad.rightThumbstickButton
        case .up: return pad.dpad.up
        case .right: return pad.dpad.right
        case .down: return pad.dpad.down
        case .left: return pad.dpad.left
        case .menu: return pad.buttonMenu
        case .options: return pad.buttonOptions
        }
    }

    func stick(_ pad: GCExtendedGamepad?) -> GCControllerDirectionPad? {
        switch self {
        case .leftStick: return pad?.leftThumbstick
        case .rightStick: return pad?.rightThumbstick
        default: return nil
        }
    }
}

/// What a control does. Sticks drive or turn the head; buttons do the rest.
enum PadJob: String, CaseIterable {
    case none, drive, head, stop, center, softer, louder
    case sound1, sound2, sound3, sound4, sound5, sound6, sound7, sound8, sound9

    static let stickJobs: [PadJob] = [.none, .drive, .head]
    /// The jobs as the Controller tab lists them.
    static let listed: [PadJob] = allCases.filter { $0 != .none }
    var isStickJob: Bool { self == .drive || self == .head }
    static let buttonJobs: [PadJob] = allCases.filter { !stickJobs.contains($0) || $0 == .none }

    /// 0 for sound 1: the first nine sounds, as the keys 1 to 9 play them.
    var soundIndex: Int? { rawValue.hasPrefix("sound") ? Int(rawValue.dropFirst(5)).map { $0 - 1 } : nil }

    var title: String {
        switch self {
        case .none: return "nothing"
        case .drive: return "drive (wheels)"
        case .head: return "head left / right"
        case .stop: return "STOP"
        case .center: return "center the head"
        case .softer: return "volume down"
        case .louder: return "volume up"
        default: return "sound \((soundIndex ?? 0) + 1)"
        }
    }
}

/// The jobs given to the controls: saved in the settings as `ls=drive,b=stop,…`.
struct PadMap: Equatable {
    var jobs: [PadInput: PadJob]

    subscript(input: PadInput) -> PadJob { jobs[input] ?? .none }

    /// The controls that do `job`, in the order of the controller.
    func inputs(for job: PadJob) -> [PadInput] { PadInput.allCases.filter { self[$0] == job } }

    static let standard = PadMap(jobs: [
        .leftStick: .drive, .rightStick: .head, .b: .stop, .y: .center, .r3: .center,
        .a: .sound1, .x: .sound2, .up: .sound3, .right: .sound4, .down: .sound5, .left: .sound6,
        .l1: .softer, .r1: .louder,
    ])

    var text: String {
        PadInput.allCases.compactMap { input in jobs[input].flatMap { $0 == .none ? nil : "\(input.rawValue)=\($0.rawValue)" } }
            .joined(separator: ",")
    }

    /// From the setting. Nothing readable: the standard map. Never without a STOP: if the text
    /// has none, the right face button is STOP.
    init(text: String?) {
        var jobs: [PadInput: PadJob] = [:]
        for pair in (text ?? "").split(separator: ",") {
            let parts = pair.split(separator: "=", maxSplits: 1).map(String.init)
            guard parts.count == 2, let input = PadInput(rawValue: parts[0]), let job = PadJob(rawValue: parts[1]),
                  (input.isStick ? PadJob.stickJobs : PadJob.buttonJobs).contains(job) else { continue }
            // One stick drives, one turns the head.
            if input.isStick, job != .none, jobs.values.contains(job) { continue }
            jobs[input] = job
        }
        if jobs.isEmpty { self = .standard; return }
        if !jobs.values.contains(.stop) { jobs[.b] = .stop }
        self.jobs = jobs
    }

    init(jobs: [PadInput: PadJob]) { self.jobs = jobs }

    /// Give `input` a new job. A stick job taken from the other stick swaps the two. Taking
    /// away the last STOP is refused: the answer then says why.
    func giving(_ job: PadJob, to input: PadInput) -> (map: PadMap, problem: String?) {
        var changed = self
        let old = self[input]
        if old == .stop, job != .stop, !jobs.contains(where: { $0.key != input && $0.value == .stop }) {
            return (self, "One button must stay STOP: make another button STOP first.")
        }
        if input.isStick, job != .none, let other = PadInput.sticks.first(where: { $0 != input && self[$0] == job }) {
            changed.jobs[other] = old
        }
        changed.jobs[input] = job
        return (changed, nil)
    }
}

/// One line of the controller's list: a control, by the controller's own name when it has one.
struct PadKey: Hashable {
    let input: PadInput
    /// The controller's own symbol for the control (SF Symbols), when macOS knows one.
    let symbol: String?
    let name: String
}

/// Drives the droid from the one game controller chosen in Droid Controls — any controller
/// macOS knows as a full gamepad: PlayStation, Xbox, Switch Pro, MFi. It uses the same calls
/// as the drive pad: `drive` repeated while the stick is pushed (the droid stops by itself
/// when the asking stops), `halt` for STOP. Only while the Droid Controls window is open.
/// What each control does is the user's choice (`PadMap`); one button is always STOP.
///
/// Safety: the driving stick back in the middle stops the droid; STOP stops it and the sticks
/// do nothing more until both are back in the middle; the chosen controller going away, or
/// another choice, stops the droid at once.
final class DroidGamepad {
    /// The setting that remembers the chosen controller, by name. Absent or empty: none.
    static let settingKey = "droid_controller"
    /// The setting that remembers what each control does (`PadMap.text`).
    static let mapKey = "droid_controller_map"
    /// Stick travel that counts as "not touched".
    private static let driveDeadZone: Float = 0.2
    private static let headDeadZone: Float = 0.3

    private let controls: DroidControls
    private let host: DroidHost
    private let work: DispatchQueue
    private let settings = SettingsFile(path: dataHome + "/config")
    /// Asks the window to look at the droid's state again.
    var refresh: () -> Void = {}
    /// Shows a line at the bottom of the window; true for a problem.
    var tell: (String, Bool) -> Void = { _, _ in }

    private var chosen: GCController?
    private var timer: Timer?
    private var open = false
    /// The direction this controller is driving now (w s a d q e), if any.
    private var moving: String?
    private var lastSpeeds: [UInt8]?
    private var lastSent = Date.distantPast
    /// The speeds of the sliders before the controller began to drive; put back when it stops.
    private var saved: (left: UInt8, right: UInt8, head: UInt8)?
    /// After STOP: nothing moves until both sticks are back in the middle.
    private var latched = false
    /// The controls that were down (a stick: pushed) at the last look, to act once per press.
    private var down: Set<PadInput> = []

    init(controls: DroidControls, host: DroidHost, work: DispatchQueue) {
        self.controls = controls
        self.host = host
        self.work = work
        // Droid Ears is a menu bar app: without this, macOS sends controller input only while
        // it is the app in front.
        GCController.shouldMonitorBackgroundEvents = true
        controls.pad = settings.get(key: DroidGamepad.settingKey) ?? ""
        let center = NotificationCenter.default
        center.addObserver(forName: .GCControllerDidConnect, object: nil, queue: .main) { [weak self] _ in self?.rescan() }
        center.addObserver(forName: .GCControllerDidDisconnect, object: nil, queue: .main) { [weak self] note in
            self?.rescan(gone: note.object as? GCController)
        }
        controls.padMap = PadMap(text: settings.get(key: DroidGamepad.mapKey))
        controls.onChoosePad = { [weak self] name in self?.choose(name) }
        controls.onMapPad = { [weak self] input, job in self?.give(job, to: input) }
        controls.onResetPad = { [weak self] in self?.use(.standard, saying: "controller back to the standard buttons") }
        controls.onListen = { [weak self] job in self?.listen(job) }
        rescan()
    }

    /// The Droid Controls window opened.
    func windowOpened() {
        open = true
        rescan()
    }

    /// The window closed: the controller drives no more.
    func windowClosed() {
        open = false
        if moving != nil { halt() }
        timer?.invalidate(); timer = nil
    }

    private func choose(_ name: String) {
        guard name != controls.pad else { return }
        print("DROID: controller chosen: \(name.isEmpty ? "none" : name)")
        controls.pad = name
        _ = settings.set(key: DroidGamepad.settingKey, value: name)
        rescan()
    }

    private func give(_ job: PadJob, to input: PadInput) {
        let (map, problem) = controls.padMap.giving(job, to: input)
        if let problem { tell(problem, true); return }
        use(map, saying: nil)
    }

    /// Wait for the next button pressed (or stick pushed, for a stick job) and give it `job`.
    /// Nil stops waiting. While it waits the controller does nothing else, and nothing moves.
    private func listen(_ job: PadJob?) {
        controls.padListening = job
        guard let job else { return }
        if moving != nil { halt() }
        // Given up after a while, so the controller is not left doing nothing.
        DispatchQueue.main.asyncAfter(deadline: .now() + 10) { [weak self] in
            guard let self, self.controls.padListening == job else { return }
            self.controls.padListening = nil
            self.tell("nothing pressed: \(job.title) not changed", false)
        }
    }

    private func use(_ map: PadMap, saying words: String?) {
        guard map != controls.padMap else { return }
        // A control that changes job mid-move must not leave the droid moving.
        if moving != nil { halt() }
        controls.padMap = map
        _ = settings.set(key: DroidGamepad.mapKey, value: map.text)
        print("DROID: controller map: \(map.text)")
        if let words { tell(words, false) }
    }

    /// The connected controllers by name, a number added when two have the same name.
    private static func named(without gone: GCController?) -> [(name: String, controller: GCController)] {
        var seen: [String: Int] = [:]
        return GCController.controllers().filter { $0.extendedGamepad != nil && $0 !== gone }.map { controller in
            let base = controller.vendorName ?? "Game controller"
            seen[base, default: 0] += 1
            return (seen[base]! == 1 ? base : "\(base) \(seen[base]!)", controller)
        }
    }

    /// A controller came or went (`gone`, which may still be listed), or another was chosen.
    private func rescan(gone: GCController? = nil) {
        let all = DroidGamepad.named(without: gone)
        controls.pads = all.map(\.name)
        let now = controls.pad.isEmpty ? nil : all.first { $0.name == controls.pad }?.controller
        if let chosen, now !== chosen {
            // The one that drove is gone or no longer chosen: stop at once, moving or not
            // (while the window is closed it drives nothing, and a macro is left alone).
            print("DROID: controller \(chosen.vendorName ?? "?") gone or not chosen: stop")
            halt(always: open)
        }
        if now !== chosen { down = []; controls.padDown = []; controls.padListening = nil; latched = false }
        chosen = now
        controls.padLive = now != nil
        controls.padLegend = DroidGamepad.legend(now?.extendedGamepad)
        if now == nil { say("") } else if controls.padDoing.isEmpty { say("ready") }
        let wanted = now != nil && open
        if wanted, timer == nil {
            // In the common modes, so that it runs while a menu or a mouse drag tracks.
            let timer = Timer(timeInterval: 0.1, repeats: true) { [weak self] _ in self?.look() }
            RunLoop.main.add(timer, forMode: .common)
            self.timer = timer
        } else if !wanted, timer != nil {
            if moving != nil { halt() }
            timer?.invalidate(); timer = nil
        }
    }

    private func say(_ text: String) { if controls.padDoing != text { controls.padDoing = text } }

    /// Ten times a second: the buttons, then the sticks.
    private func look() {
        guard let pad = chosen?.extendedGamepad else { return }
        let map = controls.padMap
        var now: Set<PadInput> = []
        for input in PadInput.buttons where input.button(pad)?.isPressed == true { now.insert(input) }
        for input in PadInput.sticks {
            if let stick = input.stick(pad), (stick.xAxis.value * stick.xAxis.value + stick.yAxis.value * stick.yAxis.value).squareRoot() >= DroidGamepad.driveDeadZone {
                now.insert(input)
            }
        }
        let pressed = now.subtracting(down)
        down = now
        // Lights the control's line in the Controller tab, to find which is which.
        if controls.padDown != now { controls.padDown = now }
        if let job = controls.padListening {
            // Waiting for a control: the first one pressed gets the job, and does nothing else.
            if moving != nil { halt() }
            let wanted = job.isStickJob ? PadInput.sticks : PadInput.buttons
            if let input = wanted.first(where: { pressed.contains($0) }) {
                controls.padListening = nil
                give(job, to: input)
                if controls.padMap[input] == job {
                    tell("\(controls.padLegend.first { $0.input == input }?.name ?? input.generic): \(job.title)", false)
                }
                // The stick that was just pushed to choose it does not drive off at once.
                latched = true
                say("let go of the sticks")
            }
            return
        }
        let jobs = PadInput.buttons.filter { pressed.contains($0) }.map { map[$0] }
        // STOP first, and always: also without a droid, also while latched.
        if jobs.contains(.stop) {
            latched = true
            moving = nil
            controls.onStop()
            putBackSpeeds()
            say("stopped — let go of the sticks")
            return
        }
        for job in jobs {
            switch job {
            case .center: controls.onCenter()
            case .louder: changeVolume(10)
            case .softer: changeVolume(-10)
            default:
                let sounds = controls.keySounds
                if let index = job.soundIndex, controls.connected, index < sounds.count { controls.onPlay(sounds[index]) }
            }
        }
        steer(pad, map)
    }

    private func changeVolume(_ step: Double) {
        guard controls.connected else { return }
        controls.volume = min(100, max(0, controls.volume + step))
        controls.onVolume()
    }

    /// Wheels from the stick that drives; the head from the other while the wheels rest.
    private func steer(_ pad: GCExtendedGamepad, _ map: PadMap) {
        let wheels = PadInput.sticks.first { map[$0] == .drive }?.stick(pad)
        let head = PadInput.sticks.first { map[$0] == .head }?.stick(pad)
        let x = wheels?.xAxis.value ?? 0, y = wheels?.yAxis.value ?? 0
        let turn = head?.xAxis.value ?? 0
        let reach = (x * x + y * y).squareRoot()
        if latched {
            guard reach < DroidGamepad.driveDeadZone, abs(turn) < DroidGamepad.headDeadZone else { return }
            latched = false
            say("ready")
        }
        guard let wanted = DroidGamepad.want(x: x, y: y, reach: reach, turn: turn) else {
            if moving != nil { halt(); say("ready") }
            return
        }
        let (direction, speeds, words) = wanted
        guard controls.connected else {
            if moving != nil { halt() }
            say("no droid connected")
            return
        }
        if saved == nil {
            saved = (UInt8(clamping: Int(controls.left)), UInt8(clamping: Int(controls.right)), UInt8(clamping: Int(controls.head)))
            controls.padDriving = true
        }
        let now = Date()
        let newSpeeds = speeds != lastSpeeds, newDirection = direction != moving
        guard newSpeeds || newDirection || now.timeIntervalSince(lastSent) >= 0.25 else { return }
        let host = host
        if newSpeeds {
            let head = direction == "q" || direction == "e"
            work.async {
                _ = head ? host.setSpeeds(left: nil, right: nil, head: speeds[0])
                         : host.setSpeeds(left: speeds[0], right: speeds[1], head: nil)
            }
        }
        work.async { _ = host.drive(direction: direction) }
        if newDirection { print("DROID: controller \(words)") }
        moving = direction
        lastSpeeds = speeds
        lastSent = now
        say(words)
    }

    /// What the sticks ask for: a direction key, its speeds (left and right wheel, or the
    /// head alone) and the same in words. Nil: rest.
    static func want(x: Float, y: Float, reach: Float, turn: Float) -> (String, [UInt8], String)? {
        if reach >= driveDeadZone {
            // Past the dead zone, from 0 to 1, in the stick's direction.
            let scale = min(1, (reach - driveDeadZone) / (1 - driveDeadZone)) / reach
            let forward = y * scale, side = x * scale
            let left = max(-1, min(1, forward + side)), right = max(-1, min(1, forward - side))
            if left >= 0, right >= 0 { return ("w", [speed(left), speed(right)], "driving forward") }
            if left <= 0, right <= 0 { return ("s", [speed(-left), speed(-right)], "driving backward") }
            let both = speed(max(abs(left), abs(right)))
            return left > 0 ? ("d", [both, both], "turning right") : ("a", [both, both], "turning left")
        }
        if abs(turn) >= headDeadZone {
            let head = speed((abs(turn) - headDeadZone) / (1 - headDeadZone))
            return turn < 0 ? ("q", [head], "head left") : ("e", [head], "head right")
        }
        return nil
    }

    /// 0 to 1 → the sliders' range, 40 to 255, in steps of 15 so a shaking thumb does not
    /// send a new speed ten times a second. Almost nothing is 0: that wheel rests.
    static func speed(_ amount: Float) -> UInt8 {
        guard amount > 0.05 else { return 0 }
        let raw = 40 + Double(min(1, amount)) * 215
        return UInt8(clamping: Int((raw / 15).rounded() * 15))
    }

    /// Stop the motors and put the sliders' speeds back. `always`: also when this controller
    /// was not driving.
    private func halt(always: Bool = false) {
        guard moving != nil || always else { return }
        moving = nil
        let host = host
        work.async { _ = host.halt() }
        putBackSpeeds()
    }

    private func putBackSpeeds() {
        lastSpeeds = nil
        guard let saved else { controls.padDriving = false; return }
        self.saved = nil
        let host = host
        work.async { [weak self] in
            _ = host.setSpeeds(left: saved.left, right: saved.right, head: saved.head)
            DispatchQueue.main.async {
                guard let self else { return }
                self.controls.padDriving = false
                self.refresh()
            }
        }
    }

    // MARK: the names

    /// Every control, with the chosen controller's own names when there is one.
    static func legend(_ pad: GCExtendedGamepad?) -> [PadKey] {
        PadInput.allCases.compactMap { input in
            let element = input.element(pad)
            // A controller without this control (no stick clicks, no View button): left out.
            if pad != nil, element == nil { return nil }
            let name = element?.localizedName ?? ""
            return PadKey(input: input, symbol: element?.sfSymbolsName, name: name.isEmpty ? input.generic : name)
        }
    }
}
