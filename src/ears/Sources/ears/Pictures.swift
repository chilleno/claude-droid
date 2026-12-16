import AppKit
import AppCore
import ClaudeSetup
import Foundation
import SwiftUI

// MARK: pictures of the views

// `ears pictures OUT [--against KEPT]` draws every SwiftUI view of the app into a PNG, from
// fixed example data, without putting a window on the screen. It stands in for the previews
// Xcode would give, and lets a check notice when a change moved something it should not.
//
// Each view is put in a window that is never shown and asked to draw itself into a bitmap of
// a fixed size and scale, so the result does not depend on which screen is attached.

/// Pixels per point in the pictures.
private let pictureScale = 2

@MainActor private func draw(_ view: some View, width: Int, height: Int, dark: Bool) -> NSBitmapImageRep? {
    let size = NSSize(width: width, height: height)
    let host = NSHostingView(rootView: view
        .frame(width: size.width, height: size.height)
        .environment(\.colorScheme, dark ? .dark : .light))
    host.frame = NSRect(origin: .zero, size: size)
    let window = NSWindow(contentRect: host.frame, styleMask: [.borderless], backing: .buffered, defer: false)
    window.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
    window.isReleasedWhenClosed = false
    // The window sits at the screen's corner, never shown. Once a control that happened to
    // be under the mouse pointer was drawn as hovered; the window takes no mouse events so
    // that the picture does not depend on where the mouse is. (Moving it off every screen
    // is no way out: the text is then drawn for another kind of screen.)
    window.ignoresMouseEvents = true
    // That was not enough: a menu button under the pointer was still drawn as hovered now and
    // then. So the window goes to the side of the main screen that the pointer is not on.
    if let screen = NSScreen.main {
        let pointer = NSEvent.mouseLocation
        let left = pointer.x > screen.frame.midX
        window.setFrameOrigin(NSPoint(x: left ? screen.frame.minX : screen.frame.maxX - size.width, y: screen.frame.minY))
    }
    window.contentView = host
    host.layoutSubtreeIfNeeded()
    // SwiftUI lays out lists and grids over a few turns of the run loop.
    RunLoop.current.run(until: Date().addingTimeInterval(0.4))
    host.layoutSubtreeIfNeeded()
    guard let bitmap = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: width * pictureScale, pixelsHigh: height * pictureScale,
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
        colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0) else { return nil }
    bitmap.size = size
    host.cacheDisplay(in: host.bounds, to: bitmap)
    window.contentView = nil
    return bitmap
}

/// How many pixels of two pictures differ by more than a rendering wobble; nil when the
/// sizes differ or one cannot be read.
private func differing(_ a: NSBitmapImageRep, _ b: NSBitmapImageRep) -> Int? {
    guard a.pixelsWide == b.pixelsWide, a.pixelsHigh == b.pixelsHigh,
          a.samplesPerPixel == b.samplesPerPixel, a.bytesPerRow == b.bytesPerRow,
          let one = a.bitmapData, let two = b.bitmapData else { return nil }
    let samples = a.samplesPerPixel
    var count = 0
    for row in 0..<a.pixelsHigh {
        let base = row * a.bytesPerRow
        for column in 0..<a.pixelsWide {
            let at = base + column * samples
            for sample in 0..<samples where abs(Int(one[at + sample]) - Int(two[at + sample])) > 10 {
                count += 1
                break
            }
        }
    }
    return count
}

// MARK: the example data

private func exampleDate(_ day: Int, _ hour: Int, _ minute: Int) -> Double {
    // In this Mac's own time zone, so the time shown is the same everywhere.
    let parts = DateComponents(year: 2026, month: 11, day: day, hour: hour, minute: minute)
    return (Calendar.current.date(from: parts) ?? Date(timeIntervalSince1970: 0)).timeIntervalSince1970
}

private func exampleHistory() -> HistoryFile {
    let history = HistoryFile.open(path: nil)
    history.add(text: "Add a check that compares the pictures with the kept ones.", time: exampleDate(27, 9, 12))
    history.add(text: "The droid should look left, play the happy sound and come back to the centre. Then save it as a macro called greeting, and run it once so I can see it.", time: exampleDate(28, 14, 5))
    history.add(text: "Works now, Esc only affects the recording.", time: exampleDate(28, 18, 40))
    history.add(text: "Bump the version and build the disk image.", time: exampleDate(29, 11, 2))
    return history
}

private func exampleBank(_ index: UInt8, _ name: String, known: Int, extra: Int, named: [Int: String] = [:]) -> SoundBank {
    var sounds: [SoundButton] = []
    for track in 0..<(known + extra) {
        let isKnown = track < known
        sounds.append(SoundButton(bank: index, track: UInt8(track),
                                  label: named[track] ?? (isKnown ? "\(track + 1)" : "?"),
                                  known: isKnown, hint: ""))
    }
    return SoundBank(name: name, meta: "bank \(index) · \(known) sounds", sounds: sounds)
}

private func examplePanel(_ state: DroidState, running: String? = nil) -> DroidPanel {
    let connected = state == .connected
    return DroidPanel(
        state: state, here: true, chip: connected ? 3 : -1,
        personality: connected ? "Dark Blue chip · Scoundrel" : "",
        left: 150, right: 150, head: 150, volume: connected ? 60 : -1, flag: "00",
        bank: 0, track: 0, moving: false, macroName: running,
        banks: connected ? [
            exampleBank(0, "Chatter", known: 6, extra: 2, named: [0: "hello", 3: "laugh"]),
            exampleBank(1, "Alarm", known: 4, extra: 2),
            exampleBank(2, "Sad", known: 3, extra: 0, named: [1: "sigh"]),
        ] : [],
        macros: [
            DroidMacro(name: "greeting", steps: "hl:500@0,snd:0:0@0,hr:500@500,hc@1000", summary: "1.0 s · head, sound", reaction: false),
            DroidMacro(name: "happy spin", steps: "sl:800@0,snd:0:3@200", summary: "0.8 s · wheels, sound", reaction: false),
            DroidMacro(name: "notify-done", steps: "snd:0:0@0,hl:300@0,hc@300", summary: "0.3 s · head, sound", reaction: true),
            DroidMacro(name: "notify-question", steps: "snd:1:0@0", summary: "0.0 s · sound", reaction: true),
        ])
}

@MainActor private func exampleControls(_ state: DroidState, tab: Int = 0, timeline: String? = nil) -> DroidControls {
    let controls = DroidControls()
    controls.animates = false
    controls.panel = examplePanel(state, running: tab == 1 && timeline == nil ? "greeting" : nil)
    controls.tab = tab
    controls.volume = 60
    controls.lastPlayed = state == .connected ? "0:3" : nil
    controls.message = state == .connected ? "played sound 4 of bank 0" : ""
    if let timeline {
        controls.timeline = controls.editor.load(text: timeline)
        controls.selectedBlock = controls.timeline.blocks.first?.id
        controls.macroName = "greeting"
    }
    return controls
}

private func exampleSetup(_ fill: (SetupModel) -> Void) -> SetupModel {
    let model = SetupModel()
    model.showBack = true
    fill(model)
    return model
}

private func exampleBox(_ fill: (BoxModel) -> Void) -> BoxModel {
    let model = BoxModel()
    model.caption = "Parakeet v3 · on this Mac"
    for level in [0.01, 0.03, 0.05, 0.02, 0.04] { model.meter.push(level) }
    fill(model)
    return model
}

/// The box as its panel shows it: on a dark, rounded background.
private struct BoxOnGlass: View {
    let model: BoxModel
    var body: some View {
        BoxView(model: model)
            .background(RoundedRectangle(cornerRadius: 16).fill(Color(white: 0.16)))
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(Color(white: 0.5))
    }
}

private let examplePrompts = [
    SavedPrompt(name: "Run the tests", text: "Run the full test suite and tell me what failed, with the output of each failure."),
    SavedPrompt(name: "Review", text: "Review the changes of this branch for bugs. Findings only, the worst first."),
    SavedPrompt(name: "Commit message", text: "Suggest a commit title and body for the current changes. Do not commit."),
]

private let exampleSession = SessionLabel(title: "Checkout page", cwd: "/Users/me/work/shop",
                                         line: "shop · feature/checkout · Opus 5.5 · work", branch: "feature/checkout")

/// A question of Claude's (or a permission) as the panel at the top of the screen shows it.
@MainActor private func exampleAsk(permission: Bool = false, _ change: (AskModel) -> Void = { _ in }) -> AskModel {
    let model = AskModel()
    model.item = permission
        ? AskItem(id: "p", kind: .permission, pid: 0, place: "shop", questions: [], tool: "Bash", detail: "npm run build && rsync -a dist/ deploy@example.org:/var/www/shop/",
                  session: exampleSession, remote: false)
        : AskItem(id: "q", kind: .question, pid: 0, place: "shop", questions: [
            AskQuestion(question: "Which framework should the new checkout page use?", header: "Framework", options: [
                AskChoice(label: "React (Recommended)", description: "What the rest of the shop is written in."),
                AskChoice(label: "Vue", description: "Smaller, but a second framework to keep up."),
                AskChoice(label: "Plain HTML", description: "No build step; fewer moving parts.")], multi: false),
            AskQuestion(question: "Which checks should run before every deploy?", header: "Checks", options: [
                AskChoice(label: "Lint", description: ""), AskChoice(label: "Tests", description: ""),
                AskChoice(label: "Build", description: "")], multi: true)], tool: "", detail: "", session: exampleSession, remote: false)
    change(model)
    return model
}

/// The Pending window: a question, a permission of another computer's session, and a
/// question of several choices with one ticked; or nothing waiting.
@MainActor private func pending(empty: Bool) -> NSBitmapImageRep? {
    let model = PendingModel()
    if !empty {
        let question = exampleAsk().item!
        let permission = exampleAsk(permission: true).item!
        let far = AskItem(id: "r", kind: .permission, pid: 0, place: "render", questions: [], tool: "Edit", detail: "/Users/me/render/farm.py",
                          session: SessionLabel(title: "Render farm scripts", cwd: "/Users/me/render", line: "Mac mini · render · main · Sonnet 5.5", branch: "main"), remote: true)
        model.items = [question, far, permission]
        model.drafts["q"] = PendingDraft(at: 1, answers: ["Which framework should the new checkout page use?": "Vue"], picked: ["Tests"], own: "")
    }
    return draw(PendingView(model: model), width: 560, height: empty ? 300 : 660, dark: false)
}

/// The Attention window: every session of this Mac and of the Mac mini in its group — a
/// question and another computer's permission that need you, two working (one through its
/// subagents), two done, the home session first among them; with the permission's card
/// open to answer it there, or no session at all.
@MainActor private func attention(open: Bool, empty: Bool = false, reports: Bool = false, reportOpen: Bool = false) -> NSBitmapImageRep? {
    let model = AttentionModel()
    if !empty {
        let now = exampleDate(29, 12, 0)
        let question = exampleAsk().item!
        let far = AskItem(id: "r", kind: .permission, pid: 0, place: "render", questions: [], tool: "Bash", detail: "make deploy",
                          session: SessionLabel(title: "Render farm scripts", cwd: "/Users/me/render", line: "render · main · Sonnet 5.5", branch: "main"), remote: true)
        // With reports: what each session is on, and its last report under its row.
        let shown: [String: SessionReport] = !reports ? [:] : [
            "a": SessionReport(line: "One-page checkout, or keep the two steps?", at: now - 600, state: "needs a decision",
                               text: "One-page checkout, or keep the two steps?\n\n- Done: the cart and the address form are on one page behind a flag.\n- Open: the payment step still opens its own page.\n- Next: say which; both are a few lines from here.",
                               request: "Make the checkout one page"),
            "b": SessionReport(line: "", at: 0, state: "", text: "", request: "Find why the service restarts every night"),
            "c": SessionReport(line: "Buttons and sticks work; the triggers are next", at: now - 2 * 3600, state: "working",
                               text: "Buttons and sticks work; the triggers are next.\nState: in progress", request: "Add game controller support"),
            "e": SessionReport(line: "The pipeline deploys to staging in 4 minutes", at: now - 25 * 3600, state: "done",
                               text: "The pipeline deploys to staging in 4 minutes.\nState: done", request: ""),
        ]
        func session(_ id: String, _ title: String, _ line: String, _ status: String, agents: UInt32 = 0, ago: Double, computer: String = "", home: Bool = false, asks: [String] = []) -> AttentionSession {
            AttentionSession(id: id, computerKey: computer.isEmpty ? "" : "ab12", title: title, line: [computer, line].filter { !$0.isEmpty }.joined(separator: " · "),
                             status: status, agents: agents, since: now - ago, home: home, waiting: !asks.isEmpty, asks: asks, report: shown[id] ?? SessionReport())
        }
        model.pending.items = [question, far]
        model.homeLabel = "Jarvis"
        model.take(attentionRows(sessions: [
            session("a", "Checkout page", "shop · feature/checkout · Opus 5.5", "busy", ago: 90, asks: ["q"]),
            session("d", "Render farm scripts", "render · main · Sonnet 5.5", "busy", ago: 30, computer: "Mac mini", asks: ["r"]),
            session("b", "drvservice-51", "drvservice · main · Fable 5.2", "busy", ago: 20),
            session("e", "Deploy pipeline", "infra · main · Opus 5.5", "idle", agents: 2, ago: 400, computer: "Mac mini"),
            session("c", "Game controller support", "claude-droid · main · Opus 5.5", "idle", ago: 240),
            session("h", "Jarvis", "home · Opus 5.5", "idle", ago: 3600, home: true),
        ], asks: [question, far], now: now))
        if open { model.opened = "ab12/d" }
        if reportOpen { model.reportsOpen = ["/a"] }
    } else { model.take([]) }
    return draw(AttentionView(model: model), width: 560, height: empty ? 320 : reports ? 760 : 640, dark: false)
}

@MainActor private func reminder(_ item: RingingReminder, others: Int) -> NSBitmapImageRep? {
    let model = ReminderModel()
    model.item = item; model.others = others
    return draw(ReminderView(model: model).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top).background(Color(white: 0.5)),
                width: 500, height: 170, dark: true)
}

@MainActor private func ask(_ model: AskModel, height: Int) -> NSBitmapImageRep? {
    draw(AskView(model: model).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top).background(Color(white: 0.5)),
         width: 560, height: height, dark: true)
}

/// The droid at the top of the screen, as it looks once it has come out: on a grey that
/// stands for whatever is on the screen.
private struct NotchOnScreen: View {
    let model = NotchModel()
    init(event: String) {
        let words = NotchPanel.words(event)
        model.title = words.title; model.detail = words.detail; model.mood = words.mood
        model.session = "Checkout page"; model.where_ = "shop · feature/checkout · Opus 5.5"; model.pr = "#42"
    }
    var body: some View {
        NotchView(model: model)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            .background(Color(white: 0.5))
    }
}

/// Every picture: its name, its size in points, and how to draw it.
/// The home session's terminal as Claude Code draws itself there, made up for the pictures:
/// its box, a question, a command it ran and its answer, the prompt. `cols`: its width.
func pretendHomeScreen(cols: Int) -> [UInt8] {
    let width = max(cols - 2, 30)
    let orange = "\u{1b}[38;5;209m", grey = "\u{1b}[38;5;245m", bold = "\u{1b}[1m", green = "\u{1b}[38;5;114m", off = "\u{1b}[0m"
    func boxed(_ lines: [String], colour: String) -> [String] {
        func pad(_ s: String) -> String {
            let seen = s.replacingOccurrences(of: "\u{1b}\\[[0-9;]*m", with: "", options: .regularExpression).count
            return s + String(repeating: " ", count: max(0, width - 4 - seen))
        }
        return ["\(colour)╭" + String(repeating: "─", count: width - 2) + "╮\(off)"]
            + lines.map { "\(colour)│\(off) " + pad($0) + " \(colour)│\(off)" }
            + ["\(colour)╰" + String(repeating: "─", count: width - 2) + "╯\(off)"]
    }
    var lines = boxed(["\(orange)✻\(off) Welcome to \(bold)Claude Code\(off)!", "", "  /help for help, /status for your setup", "", "  cwd: /Users/you/.claude-droid/home"], colour: orange)
    lines += ["", "\(grey)>\(off) what is running now?", "",
              "\(green)⏺\(off) \(bold)Bash\(off)(claude-relay sessions)",
              "  \(grey)⎿  a1b2  idle  this Mac   Checkout page\(off)",
              "  \(grey)   c3d4  busy  this Mac   drvservice-51\(off)",
              "  \(grey)   e5f6  busy  Mac mini   Render farm scripts\(off)", "",
              "\(orange)⏺\(off) Three sessions run: \(bold)Checkout page\(off) is idle, drvservice-51",
              "  is working, and Render farm scripts on the Mac mini runs two", "  agents. Want a report from any of them?", ""]
    lines += boxed(["> "], colour: grey)
    lines += ["  \(grey)? for shortcuts\(off)"]
    return Array(lines.joined(separator: "\r\n").utf8)
}

@MainActor private func allPictures() -> [(name: String, make: () -> NSBitmapImageRep?)] {
    let words: (DroidState) -> String = { state in
        // As DroidService.words, without asking macOS about the Bluetooth permission.
        switch state {
        case .off: return "service off"
        case .connected: return "connected"
        case .looking: return "looking for the droid (droid on, remote off)"
        case .bluetoothOff: return "Bluetooth is off on this Mac"
        case .waitingForBluetooth: return "waiting for Bluetooth permission…"
        }
    }
    func droid(_ controls: DroidControls) -> NSBitmapImageRep? {
        draw(DroidView(controls: controls, words: words), width: 860, height: 600, dark: true)
    }
    func setup(_ model: SetupModel) -> NSBitmapImageRep? { draw(SetupView(model: model), width: 560, height: 480, dark: false) }
    func settings(_ tab: Int, height: CGFloat? = nil, receiving: Bool = false, more: String? = nil, droid: Bool = false) -> NSBitmapImageRep? {
        let model = SettingsModel()
        model.tab = tab
        model.version = "1.0.0"; model.feed = "https://example.org/droid-ears/latest.txt"
        model.key = "right_command"; model.names = "claudito, clato"; model.pause = 3.5; model.canPause = true
        model.modelName = "Parakeet v3"
        model.switches = settingSwitches()
        for item in model.switches { model.on[item.key] = item.defaultOn }
        model.events = reactionEvents()
        model.muted = ["prompt", "compact"]
        model.claudeProgram = "/usr/local/bin/claude"
        model.profiles = [ProfileRow(id: "a", name: "~/.claude", removable: false, link: .installed),
                          ProfileRow(id: "b", name: "~/.claude-work", removable: false, link: .missing),
                          ProfileRow(id: "c", name: "~/Projects/shop/.claude-profile", removable: true, link: .missing)]
        model.macAsk = "always"
        model.homeFolder = "/Users/you/.claude-droid/home"
        model.remindersNext = "Stretch your legs · today 17:30"
        model.myName = "MacBook Pro"
        if receiving {
            model.receiving = true
            model.senders = [RemotePeer(name: "Mac mini", fingerprint: "3fa9-c1e2", receiver: false, address: "", notices: true, asks: true),
                             RemotePeer(name: "Studio", fingerprint: "77b0-19de", receiver: false, address: "", notices: true, asks: false)]
            model.pairingCode = "482913"
            model.pairingNote = "On the other computer open Droid Link, or on a phone open Droid Eyes; choose MacBook Pro and type this code. It works once, for two minutes."
            let all = DeviceStatus(model: "iPhone", battery: 0.82, charging: true, front: true, camera: true, microphone: true, messages: true, following: false)
            var dark = all; dark.front = false; dark.camera = false; dark.battery = 0.41; dark.charging = false
            model.devices = [
                DeviceItem(key: "a", fingerprint: "51c2-0d9e", name: "Kitchen phone", place: "kitchen", here: true, status: all, asks: true, notices: true, look: true, listen: true, versionNote: ""),
                DeviceItem(key: "b", fingerprint: "9e07-44aa", name: "Old iPhone", place: "droid", here: true, status: dark, asks: false, notices: true, look: true, listen: false, versionNote: ""),
                DeviceItem(key: "c", fingerprint: "c310-7b2f", name: "Desk phone", place: "", here: false, status: all, asks: true, notices: true, look: false, listen: true, versionNote: "")]
        }
        model.macEvents = macSoundEvents()
        model.macOn = Set(macEventsOn(setting: nil))
        model.outputs = [SoundOutput(id: "speakers", name: "MacBook Pro Speakers"), SoundOutput(id: "phones", name: "Headphones")]
        model.rules = [RuleRow(id: 0, wrong: "clod", right: "Claude"), RuleRow(id: 1, wrong: "r two", right: "R2"),
                       RuleRow(id: 2, wrong: "droid depot", right: "Droid Depot")]
        model.rulesNote = "3 in use"
        if let more { model.more = [more] }
        // The voice on phones, as it is before Kokoro was downloaded.
        model.voiceEn = "af_heart"; model.voiceEs = "ef_dora"
        if droid { model.on["droid"] = true }
        // The droid page is drawn a little wider: at 620 the bytes of its picture happened
        // to spell something bin/guard takes for an e-mail address.
        return draw(SettingsView(model: model), width: droid ? 640 : 620, height: Int(height ?? 560), dark: false)
    }
    func history(_ search: String, empty: Bool = false) -> NSBitmapImageRep? {
        let model = HistoryModel(history: empty ? HistoryFile.open(path: nil) : exampleHistory())
        model.now = { Date(timeIntervalSince1970: exampleDate(29, 12, 0)) }
        model.search = search
        model.reload()
        return draw(HistoryView(model: model), width: 640, height: 420, dark: false)
    }
    /// The window that shows what the phone on the droid sees: following, with a drawn
    /// picture standing in for the camera's, and before following began.
    func droidView(following: Bool) -> NSBitmapImageRep? {
        let model = DroidViewModel()
        model.device = "Old iPhone"
        if following {
            model.state = "following"
            model.person = [0.36, 0.22, 0.26, 0.62]
            model.picture = NSImage(size: NSSize(width: 240, height: 320), flipped: false) { area in
                NSGradient(starting: NSColor(white: 0.55, alpha: 1), ending: NSColor(white: 0.25, alpha: 1))?.draw(in: area, angle: 90)
                NSColor(white: 0.18, alpha: 1).setFill()
                NSRect(x: 0, y: 0, width: 240, height: 60).fill()
                NSColor(white: 0.8, alpha: 1).setFill()
                NSBezierPath(ovalIn: NSRect(x: 102, y: 210, width: 36, height: 36)).fill()
                NSBezierPath(roundedRect: NSRect(x: 92, y: 60, width: 56, height: 150), xRadius: 16, yRadius: 16).fill()
                return true
            }
        } else {
            model.note = "Waiting for the picture…"
        }
        return draw(DroidViewView(model: model), width: 420, height: 640, dark: false)
    }

    /// My devices: nothing picked, one picked and live (a drawn picture stands in for the
    /// camera's), one whose camera is off on the phone, and no phone at all.
    func devices(_ picked: String?, empty: Bool = false, seeing: Bool = true, oldPhone: Bool = false) -> NSBitmapImageRep? {
        let model = DevicesModel()
        let all = DeviceStatus(model: "iPhone", battery: 0.82, charging: true, front: true, camera: true, microphone: true, messages: true, following: false)
        var dark = all; dark.front = false; dark.camera = false; dark.battery = 0.41; dark.charging = false
        if !empty {
            model.devices = [
                DeviceItem(key: "a", fingerprint: "51c2-0d9e", name: "Kitchen phone", place: "kitchen", here: true, status: all, asks: true, notices: true, look: true, listen: true, versionNote: ""),
                DeviceItem(key: "b", fingerprint: "9e07-44aa", name: "Old iPhone", place: "droid", here: true, status: dark, asks: false, notices: true, look: true, listen: false, versionNote: ""),
                DeviceItem(key: "c", fingerprint: "c310-7b2f", name: "Desk phone", place: "", here: false, status: all, asks: true, notices: true, look: false, listen: true, versionNote: "")]
        }
        // A phone whose Droid Eyes is older than this Droid Ears: it says which to update.
        if oldPhone, model.devices.count > 1 { model.devices[1].versionNote = deviceVersionNote(protocol: 0) }
        model.picked = picked
        if picked == "51c2-0d9e", seeing {
            model.seeing = true
            model.picture = NSImage(size: NSSize(width: 240, height: 320), flipped: false) { area in
                NSGradient(starting: NSColor(white: 0.6, alpha: 1), ending: NSColor(white: 0.3, alpha: 1))?.draw(in: area, angle: 90)
                NSColor(white: 0.2, alpha: 1).setFill()
                NSRect(x: 0, y: 0, width: 240, height: 90).fill()
                NSColor(white: 0.75, alpha: 1).setFill()
                NSRect(x: 30, y: 90, width: 70, height: 110).fill()
                NSBezierPath(ovalIn: NSRect(x: 150, y: 96, width: 44, height: 44)).fill()
                return true
            }
        }
        return draw(DevicesView(model: model), width: 760, height: 620, dark: false)
    }

    /// `home`: the home session runs (apart, at the top); `homeOn`: it is switched on.
    func sessions(home: Bool = false, homeOn: Bool = false, terminal: Bool = false, _ change: (SessionsModel) -> Void = { _ in }) -> NSBitmapImageRep? {
        func item(_ id: String, _ title: String, _ line: String, status: String = "idle", agents: UInt32 = 0, place: String = "iterm",
                  key: String = "", computer: String = "", via: String = "iterm", note: String = "", home: Bool = false, asks: [String] = []) -> SessionItem {
            SessionItem(id: id, computerKey: key, computer: computer, title: title, line: line, status: status, agents: agents, place: place,
                        via: via, canSend: note.isEmpty, note: note, transcript: "", home: home, since: 0, asks: asks)
        }
        let model = SessionsModel()
        model.take(home: HomeSettings(on: home || homeOn, name: "Jarvis", label: "Jarvis", folder: "/Users/you/.claude-droid/home",
                                      status: home ? "Running in /Users/you/.claude-droid/home (idle)." : "Started in Droid Ears' terminal (/dev/ttys012), in /Users/you/.claude-droid/home."))
        // The home session, when there is one, comes first, apart, under its name.
        model.take(local: (home ? [item("h", "Jarvis", "home · Opus 5.5", place: terminal ? "droid" : "iterm", via: terminal ? "droid" : "iterm", home: true)] : []) + [
            item("a", "Checkout page", "shop · feature/login · Opus 5.5"),
            item("b", "drvservice-51", "drvservice · main · Fable 5.2 · personal", status: "busy",
                 note: "Claude is working there. A message can be sent when it is idle."),
            item("c", "Game controller support", "claude-droid · main · Opus 5.5", place: "app", via: "",
                 note: "Runs in the Claude app, without this plugin's channel. View only: nothing can be typed there."),
        ], remote: [
            item("d", "Render farm scripts", "render · main · Sonnet 5.5", status: "busy", agents: 2, key: "ab12", computer: "Mac mini", via: "",
                 note: "On Mac mini, without this plugin's channel. View only: nothing is typed on another computer."),
            // A question of it waits: it needs you, as in the Attention window.
            item("e", "Deploy pipeline", "infra · main · Opus 5.5", key: "ab12", computer: "Mac mini", via: "remote", asks: ["r"]),
        ], computers: ["Mac mini", "Studio"])
        let stamp = ISO8601DateFormatter()
        stamp.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        func at(_ minute: Int) -> String { stamp.string(from: Date(timeIntervalSince1970: exampleDate(29, 11, minute))) }
        let said = [
            SessionLine(fromUser: true, text: "The login button does nothing on the checkout page. Can you look?", at: at(2), lenses: ""),
            SessionLine(fromUser: false, text: "I'll look at the button's handler first.", at: at(2), lenses: ""),
            SessionLine(fromUser: false, text: "**Found it.** The handler was attached *before* the form was drawn, so `onLogin` never ran.\n\n## What I changed\n" + (1...14).map { "- **step \($0)** of the fix, in one line" }.joined(separator: "\n"), at: at(6), lenses: ""),
            SessionLine(fromUser: true, text: "Good. Run the tests too.", at: at(7), lenses: ""),
            SessionLine(fromUser: false, text: "All 48 tests pass. The button now opens the login sheet.", at: at(9), lenses: ""),
        ]
        model.take(lines: said, of: "/a")
        model.prompts = examplePrompts
        change(model)
        if model.selected != "/a" { model.lines = [] }
        // The home session's terminal, with made-up output (as Claude Code draws itself).
        if terminal { model.terminal.pretend(pretendHomeScreen(cols: 76), cols: 76, rows: 26) }
        return draw(SessionsView(model: model), width: 900, height: 620, dark: false)
    }
    return [
        ("box-listening", { draw(BoxOnGlass(model: exampleBox {
            $0.text = "Listening…"; $0.dim = true; $0.height = 70
        }), width: 640, height: 110, dark: true) }),
        ("box-quick-prompt", { draw(BoxOnGlass(model: exampleBox {
            $0.text = "Listening…"; $0.dim = true; $0.height = 70; $0.prompts = examplePrompts
        }), width: 640, height: 110, dark: true) }),
        ("box-words-countdown", { draw(BoxOnGlass(model: exampleBox {
            $0.text = "The droid should look left, play the happy sound and come back to the centre. Then save it as a macro called greeting, and run it once so I can see it."
            $0.height = 96; $0.countdownText = "pastes in 2.1 s — speak to go on"; $0.countdownLeft = 0.6
        }), width: 640, height: 136, dark: true) }),
        ("box-translating", { draw(BoxOnGlass(model: exampleBox {
            $0.text = "Hola, necesito que revises por qué el servidor no está haciendo el despliegue automático."
            $0.height = 96; $0.busy = "Translating into English…"
        }), width: 640, height: 136, dark: true) }),
        ("notch-finished", { draw(NotchOnScreen(event: "done"), width: 440, height: 120, dark: true) }),
        ("notch-question", { draw(NotchOnScreen(event: "question"), width: 440, height: 120, dark: true) }),
        ("notch-no", { draw(NotchOnScreen(event: "no"), width: 440, height: 120, dark: true) }),
        // The home session's reminders as they ring: a reminder, and an alarm that rang late (the Mac slept).
        ("notch-reminder", { reminder(RingingReminder(id: "r3", text: "Stretch your legs and refill the water bottle", alarm: false, rang: 0, missed: ""), others: 0) }),
        ("notch-alarm", { reminder(RingingReminder(id: "r4", text: "Leave for the dentist (Calle Mayor 12)", alarm: true, rang: 0, missed: "missed at today 08:30"), others: 1) }),
        ("ask-question", { ask(exampleAsk(), height: 330) }),
        ("ask-several-choices", { ask(exampleAsk { $0.index = 1; $0.picked = ["Tests"]; $0.waiting = 2; $0.pr = "#42" }, height: 330) }),
        ("ask-spoken-answer", { ask(exampleAsk { $0.heard = "Use Vue, but keep the old router for now." }, height: 430) }),
        ("ask-speaking", { ask(exampleAsk {
            $0.speaking = true; $0.live = "Use Vue, but keep the old"
            for level in [0.02, 0.05, 0.03, 0.06, 0.01] { $0.meter.push(level) }
        }, height: 430) }),
        ("ask-permission", { ask(exampleAsk(permission: true), height: 250) }),
        // A long question: its first lines and "Show more", the options below on the screen;
        // and a long command, which scrolls in its box above Allow and Deny.
        ("ask-long-question", { ask(exampleAsk {
            $0.item?.questions[0].question = "The checkout page is half moved to the new design: the cart and the address form are done, the payment step still uses the old one, "
                + "and the order summary is shared with the account pages, which another team is rewriting this month. The old framework has to stay until their work is merged. "
                + "Which framework should the new checkout page use, knowing that whichever is picked the payment step is rewritten next and the summary waits for the other team?"
        }, height: 520) }),
        ("ask-long-permission", { ask(exampleAsk(permission: true) {
            // The first 600 characters, as the hook sends them.
            let command = (["set -euo pipefail", "npm ci && npm run build"]
                + (1...14).map { "rsync -a dist/part-\($0)/ staging.shop.test:/srv/shop/" }).joined(separator: "\n")
            $0.item?.detail = String(command.prefix(600)) + "…"
        }, height: 400) }),
        // Near the hand-over to Claude's own window, and the note once it went there.
        ("ask-handover", { ask(exampleAsk { $0.left = 9 }, height: 360) }),
        ("ask-gone", { ask(exampleAsk { $0.item = nil; $0.goneNote = "That question went to Claude's own window — answer it there." }, height: 110) }),
        ("pending", { pending(empty: false) }),
        ("pending-empty", { pending(empty: true) }),
        ("setup-1-welcome", { setup(exampleSetup {
            $0.counter = "STEP 1 OF 7"; $0.heading = "Welcome to Droid Ears"; $0.showBack = false
            $0.body = "Speak instead of typing: hold a key (or say a name), talk, and your words are pasted where the cursor is.\n\n• Everything is understood on this Mac. No sound and no text is sent anywhere.\n• The words are only pasted. Return is never pressed for you, so nothing is sent by mistake."
        }) }),
        ("setup-2-microphone", { setup(exampleSetup {
            $0.counter = "STEP 2 OF 7"; $0.heading = "Microphone"
            $0.body = "Droid Ears listens through the Mac's microphone. The sound stays on this Mac."
            $0.status = "✓ Microphone allowed. Say something — the bars should move."; $0.showBars = true
            for level in [0.02, 0.05, 0.03, 0.06, 0.01] { $0.meter.push(level) }
        }) }),
        ("setup-3-accessibility", { setup(exampleSetup {
            $0.counter = "STEP 3 OF 7"; $0.heading = "Accessibility"
            $0.body = "macOS asks for this permission before an app may notice the push-to-talk key and paste text into other windows."
            $0.status = "Not allowed yet."; $0.action = "Open Accessibility Settings"; $0.nextTitle = "Skip for now"
        }) }),
        ("setup-4-model-downloading", { setup(exampleSetup {
            $0.counter = "STEP 4 OF 7"; $0.heading = "Speech model"
            $0.body = "Droid Ears understands speech with a model that runs on this Mac. It is downloaded once and then works without internet."
            $0.showModels = true; $0.modelsEnabled = false
            $0.status = "25 European languages, about 500 MB.\nDownloading… 40 %  (file 3 of 7)"; $0.progress = 0.4; $0.nextEnabled = false
        }) }),
        ("setup-5-key-and-name", { setup(exampleSetup {
            $0.counter = "STEP 5 OF 7"; $0.heading = "How you start talking"
            $0.body = "Pick a key you do not use for anything else. Hold it while you speak and let go to paste — or tap it once to start and once more to stop."
            $0.showKeyAndName = true; $0.keyIndex = 1; $0.name = "claudito"; $0.wake = true
        }) }),
        ("setup-6-claude-code", { setup(exampleSetup {
            $0.counter = "STEP 6 OF 7"; $0.heading = "Claude Code — optional"
            $0.body = "Dictation is ready without this step. It is for people who use Claude Code: its questions and permissions then show at the top of the screen, and a sound tells you when Claude finishes or needs you.\n\nThe button adds this app's plugin to Claude Code. It comes from inside this app; nothing is downloaded. Nothing of a droid is added unless you say you have one (Settings › Droid)."
            $0.status = "Claude Code is here; the plugin is not in it yet."; $0.action = "Add the plugin to Claude Code"; $0.nextTitle = "Skip"
        }) }),
        ("setup-7-try", { setup(exampleSetup {
            $0.counter = "STEP 7 OF 7"; $0.heading = "Try it"
            $0.body = "Hold Right Command ⌘, say a sentence, and let go.\n\nHere the words land in the box below. After setup they are pasted wherever your cursor is."
            $0.action = "Start / stop recording"; $0.heard = "Hello, hello, it's working."; $0.nextTitle = "Finish"
        }) }),
        ("settings-talking", { settings(SettingsTab.talking, height: 700) }),
        ("settings-talking-more", { settings(SettingsTab.talking, height: 920, more: "talking") }),
        ("settings-claude", { settings(SettingsTab.claude) }),
        ("settings-claude-more", { settings(SettingsTab.claude, height: 900, more: "claude") }),
        ("settings-notices", { settings(SettingsTab.notices, height: 700) }),
        ("settings-devices", { settings(SettingsTab.devices, height: 640, receiving: true) }),
        ("settings-devices-off", { settings(SettingsTab.devices) }),
        ("settings-devices-more", { settings(SettingsTab.devices, height: 980, receiving: true, more: "devices") }),
        ("settings-droid", { settings(SettingsTab.droid, droid: true) }),
        ("settings-droid-none", { settings(SettingsTab.droid) }),
        ("settings-app", { settings(SettingsTab.app) }),
        ("history", { history("") }),
        ("history-search", { history("droid") }),
        ("history-nothing-found", { history("zebra") }),
        ("history-empty", { history("", empty: true) }),
        ("sessions", { sessions { $0.draft = "Also check it on the phone layout." } }),
        ("sessions-dictating", { sessions {
            $0.speaking = true; $0.live = "Also check it on the phone"
            for level in [0.02, 0.05, 0.03, 0.06, 0.01] { $0.meter.push(level) }
        } }),
        ("sessions-no-prompts", { sessions { $0.prompts = [] } }),
        ("sessions-home", { sessions(home: true) { $0.pick("/h"); $0.lines = [] } }),
        ("sessions-home-off", { sessions(homeOn: true) }),
        ("sessions-home-terminal", { sessions(home: true, terminal: true) { $0.pick("/h") } }),
        // The home session's conversation with another session picked at its top: what is
        // written goes to the home session, which passes it on.
        ("sessions-home-relay", { sessions(home: true) { $0.pick("/h"); $0.lines = []; $0.relay(to: "/a"); $0.draft = "Run the tests again and tell me what fails." } }),
        // Lenses in the home session's conversation: one language and one expert chosen, the
        // tag beside Send; then what they made, shown before it is sent; and when they failed.
        ("sessions-home-lenses", { sessions(home: true, terminal: true) {
            $0.pick("/h"); $0.lenses = LensPair(language: "en", expert: "software")
            $0.draft = "quiero que arregles el bug del login que no redirect bien despues de iniciar sesion"
        } }),
        ("sessions-lens-preview", {
            let model = SessionsModel()
            model.lensPreview = examplePreview
            return draw(LensPreviewView(model: model, preview: examplePreview), width: 540, height: 380, dark: false)
        }),
        ("sessions-lens-failed", {
            let model = SessionsModel()
            var failed = examplePreview
            failed.last = ""; failed.language = ""; failed.error = "it took longer than 60 s"
            return draw(LensPreviewView(model: model, preview: failed), width: 540, height: 240, dark: false)
        }),
        ("droid-view", { droidView(following: true) }),
        ("droid-view-idle", { droidView(following: false) }),
        ("devices", { devices(nil) }),
        ("devices-picked", { devices("51c2-0d9e", seeing: false) }),
        ("devices-live", { devices("51c2-0d9e") }),
        ("devices-camera-off", { devices("9e07-44aa") }),
        ("devices-none", { devices(nil, empty: true) }),
        ("devices-version", { devices("9e07-44aa", oldPhone: true) }),
        ("attention", { attention(open: false) }),
        ("attention-answer", { attention(open: true) }),
        ("attention-empty", { attention(open: false, empty: true) }),
        ("attention-reports", { attention(open: false, reports: true) }),
        ("attention-report-open", { attention(open: false, reports: true, reportOpen: true) }),
        ("sessions-prompt-edit", {
            let model = SessionsModel()
            model.editing = PromptDraft(was: "Run the tests", name: "Run the tests", text: examplePrompts[0].text)
            return draw(PromptEditor(model: model), width: 460, height: 330, dark: false)
        }),
        ("sessions-prompt-refused", {
            let model = SessionsModel()
            model.editing = PromptDraft(name: "Review", text: examplePrompts[1].text, problem: "Another prompt is already called “Review”.")
            return draw(PromptEditor(model: model), width: 460, height: 330, dark: false)
        }),
        ("sessions-view-only", { sessions { $0.pick("/c") } }),
        ("sessions-other-computer", { sessions { $0.pick("ab12/d") } }),
        ("sessions-other-computer-send", { sessions { $0.pick("ab12/e"); $0.draft = "Deploy to staging when the tests pass." } }),
        ("droid-service-off", { droid(exampleControls(.off)) }),
        ("droid-looking", { droid(exampleControls(.looking)) }),
        ("droid-bluetooth-off", { droid(exampleControls(.bluetoothOff)) }),
        ("droid-sounds", { droid(exampleControls(.connected)) }),
        ("droid-naming-sound", {
            let controls = exampleControls(.connected)
            if let sound = controls.panel?.banks.first?.sounds.dropFirst(3).first {
                controls.beginNaming(sound); controls.renameText = "hello there"
            }
            return droid(controls)
        }),
        ("droid-macros", { droid(exampleControls(.connected, tab: 1)) }),
        ("droid-controller", {
            let controls = exampleControls(.connected, tab: 2)
            controls.message = ""
            controls.pads = ["DualSense Wireless Controller", "Xbox Wireless Controller"]
            controls.pad = "DualSense Wireless Controller"
            controls.padLive = true
            controls.padDoing = "driving forward"
            controls.padDown = [.leftStick]
            return droid(controls)
        }),
        ("droid-controller-buttons", {
            let controls = exampleControls(.connected, tab: 2)
            controls.pads = ["Pro Controller"]
            controls.pad = "Pro Controller"
            controls.padLive = true
            controls.padDoing = "ready"
            controls.padMap = PadMap.standard.giving(.drive, to: .rightStick).map.giving(.stop, to: .r2).map
            controls.padDown = [.r2]
            controls.padFocus = .center
            controls.padHover = .y
            return draw(ControllerTab(controls: controls).padding(16).background(Theme.panel), width: 620, height: 880, dark: true)
        }),
        ("droid-controller-waiting", {
            let controls = exampleControls(.connected, tab: 2)
            controls.pads = ["Xbox Wireless Controller"]
            controls.pad = "Xbox Wireless Controller"
            controls.padLive = true
            controls.padDoing = "ready"
            controls.padListening = .stop
            return draw(ControllerTab(controls: controls).padding(16).background(Theme.panel), width: 620, height: 880, dark: true)
        }),
        ("droid-controller-none", {
            let controls = exampleControls(.connected, tab: 2)
            controls.message = ""
            return droid(controls)
        }),
        ("timeline-editor", { draw(
            MacroTimelineEditor(controls: exampleControls(.connected, tab: 1, timeline: "hl:500@0,snd:0:0@0,hr:500@500,hc@1000,sl:800@1200"))
                .padding(16).background(Theme.panel),
            width: 620, height: 540, dark: true) }),
        ("timeline-clash", { draw(
            MacroTimelineEditor(controls: exampleControls(.connected, tab: 1, timeline: "fw:800@0,sl:800@400,snd:0:1@0"))
                .padding(16).background(Theme.panel),
            width: 620, height: 540, dark: true) }),
    ]
}

/// Draw them all into `folder`. With `kept`: compare each with the picture of the same name
/// there. Answers the exit code: 0 all the same (or nothing to compare with), 1 something
/// differs, is new, or is gone.
@MainActor func makePictures(into folder: String, against kept: String?) -> Int32 {
    _ = NSApplication.shared   // views need an app object; it is never run or shown
    NSApp.setActivationPolicy(.prohibited)
    try? FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
    var bad = 0
    var names: Set<String> = []
    for (name, make) in allPictures() {
        names.insert(name + ".png")
        guard let bitmap = make(), let png = bitmap.representation(using: .png, properties: [:]) else {
            print("FAILED  \(name): could not be drawn"); bad += 1; continue
        }
        let path = folder + "/" + name + ".png"
        try? png.write(to: URL(fileURLWithPath: path))
        guard let kept else { print("drawn   \(name)  \(bitmap.pixelsWide)×\(bitmap.pixelsHigh)"); continue }
        // Compare what the two files hold, both read back the same way.
        guard let new = NSBitmapImageRep(data: png) else { print("FAILED  \(name)"); bad += 1; continue }
        guard let oldData = FileManager.default.contents(atPath: kept + "/" + name + ".png"),
              let old = NSBitmapImageRep(data: oldData) else {
            print("NEW     \(name): no kept picture"); bad += 1; continue
        }
        switch differing(old, new) {
        case nil: print("DIFFERS \(name): the size changed (\(old.pixelsWide)×\(old.pixelsHigh) → \(new.pixelsWide)×\(new.pixelsHigh))"); bad += 1
        case 0?: print("same    \(name)")
        case let count?:
            let share = Double(count) / Double(new.pixelsWide * new.pixelsHigh) * 100
            print(String(format: "DIFFERS %@: %d pixels (%.2f %%)", name, count, share)); bad += 1
        }
    }
    if let kept {
        for file in ((try? FileManager.default.contentsOfDirectory(atPath: kept)) ?? []).sorted()
        where file.hasSuffix(".png") && !names.contains(file) {
            print("GONE    \(file.dropLast(4)): kept, but no longer drawn"); bad += 1
        }
    }
    return bad == 0 ? 0 : 1
}

/// What the lenses made of a message, for the pictures: made-up words.
private let examplePreview = LensPreview(
    session: "/h", original: "quiero que arregles el bug del login que no redirect bien despues de iniciar sesion",
    language: "I want you to fix the login bug where it doesn't redirect properly after signing in.",
    last: "Fix the post-login redirect bug.\n\n- After a successful sign-in, the user is not redirected to the page they came from.\n- Find where the redirect target is set and read after authentication, and fix it.\n- Done when signing in returns the user to the original page, with a test covering it.",
    lenses: LensPair(language: "en", expert: "software"), seconds: 4.2)
