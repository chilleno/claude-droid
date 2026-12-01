import AppKit
import DroidCore
import Observation
import SwiftUI

// MARK: answering Claude at the top of the screen
//
// When Claude asks a question or wants a permission while another app is in front, the
// plugin's hook hands it to this app (core: asks.rs). It is shown where the small droid
// looks out, and what is picked here goes back to Claude through the hook. Nothing is typed
// into a terminal and no key is pressed. There is no time limit: an ask stays until it is
// answered, or sent to the terminal with its button. Several asks wait in a line.

/// What the panel shows.
@Observable final class AskModel {
    var item: AskItem?
    /// Which of the item's questions is being asked.
    var index = 0
    /// How many more asks wait behind this one.
    var waiting = 0
    /// The choices ticked so far, when several may be picked.
    var picked: Set<String> = []
    /// A recording for a spoken answer is running.
    var speaking = false
    /// What was understood from it; empty: nothing yet.
    var heard = ""
    /// False while it is still inside the notch: it grows out of it and goes back into it.
    var shown = true

    @ObservationIgnored var onPick: (String) -> Void = { _ in }
    @ObservationIgnored var onDonePicking: () -> Void = {}
    @ObservationIgnored var onSpeak: () -> Void = {}
    @ObservationIgnored var onSendHeard: () -> Void = {}
    @ObservationIgnored var onAllow: () -> Void = {}
    @ObservationIgnored var onDeny: () -> Void = {}
    @ObservationIgnored var onTerminal: () -> Void = {}

    var question: AskQuestion? {
        guard let item, item.kind == .question, item.questions.indices.contains(index) else { return nil }
        return item.questions[index]
    }
}

/// A button on the black panel.
private struct AskButton: ButtonStyle {
    var strong = false
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .padding(.horizontal, 12).padding(.vertical, 7)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: 9).fill(strong ? Theme.boxAccent.opacity(configuration.isPressed ? 0.7 : 1)
                                                                      : Theme.notchText.opacity(configuration.isPressed ? 0.24 : 0.13)))
            .foregroundStyle(strong ? Theme.onAccent : Theme.notchText)
            .contentShape(RoundedRectangle(cornerRadius: 9))
    }
}

/// What differs from one screen to the next: how far down its notch reaches, and how small
/// the panel is while still inside it (the notch's own size, as a part of the full size).
@Observable final class AskPlace {
    var inset: CGFloat = 32
    var startWide: CGFloat = 0.4
    var startTall: CGFloat = 0.12
}

struct AskView: View {
    static let width: CGFloat = 500
    @Bindable var model: AskModel
    var place = AskPlace()
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let item = model.item {
                HStack(spacing: 12) {
                    LittleDroid(mood: 1)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(title(item)).font(Theme.rowTitle).foregroundStyle(Theme.notchText).lineLimit(1)
                        Text(subtitle(item)).font(Theme.tiny).foregroundStyle(Theme.notchText.opacity(0.6)).lineLimit(1)
                    }
                    Spacer(minLength: 8)
                    if model.waiting > 0 {
                        Text("+\(model.waiting) waiting").font(Theme.tiny).foregroundStyle(Theme.onAccent)
                            .padding(.horizontal, 7).padding(.vertical, 3)
                            .background(Capsule().fill(Theme.boxAccent))
                    }
                }
                if item.kind == .permission { permission(item) } else if let question = model.question { ask(question) }
                HStack(spacing: 8) {
                    if item.kind == .question {
                        Button { model.onSpeak() } label: {
                            Label(model.speaking ? "Stop" : (model.heard.isEmpty ? "Speak an answer" : "Speak again"),
                                  systemImage: model.speaking ? "stop.fill" : "mic.fill")
                        }
                        .buttonStyle(AskButton()).fixedSize()
                    }
                    Spacer(minLength: 0)
                    Button("Answer in the terminal") { model.onTerminal() }
                        .buttonStyle(AskButton()).fixedSize()
                        .help("put this aside here; Claude then asks in its own window")
                }
                .font(Theme.note)
            }
        }
        .padding(.horizontal, 20)
        .padding(.top, place.inset + 8)
        .padding(.bottom, 16)
        .frame(width: AskView.width, alignment: .leading)
        .background(UnevenRoundedRectangle(bottomLeadingRadius: 22, bottomTrailingRadius: 22).fill(Theme.notch))
        // Out of the notch, and back into it: from the notch's own size, held at the top edge.
        .scaleEffect(x: model.shown ? 1 : place.startWide, y: model.shown ? 1 : place.startTall, anchor: .top)
        .opacity(model.shown ? 1 : 0)
        .animation(reduceMotion ? nil : .spring(duration: 0.45, bounce: 0.22), value: model.shown)
    }

    private func title(_ item: AskItem) -> String {
        item.kind == .permission ? "Claude wants to use \(item.tool)" : "Claude has a question"
    }

    private func subtitle(_ item: AskItem) -> String {
        var parts: [String] = []
        if !item.place.isEmpty { parts.append("in \(item.place)") }
        if item.kind == .question, item.questions.count > 1 { parts.append("question \(model.index + 1) of \(item.questions.count)") }
        if let header = model.question?.header, !header.isEmpty { parts.append(header) }
        return parts.isEmpty ? " " : parts.joined(separator: " · ")
    }

    @ViewBuilder private func ask(_ question: AskQuestion) -> some View {
        Text(question.question)
            .font(Theme.words).foregroundStyle(Theme.notchText)
            .fixedSize(horizontal: false, vertical: true)
        if !model.heard.isEmpty || model.speaking {
            // The spoken answer: shown first, sent only when the user says so.
            VStack(alignment: .leading, spacing: 8) {
                Text(model.speaking ? "Listening… speak, then press Stop." : "“\(model.heard)”")
                    .font(Theme.note).foregroundStyle(Theme.notchText.opacity(model.speaking ? 0.6 : 1))
                    .fixedSize(horizontal: false, vertical: true)
                if !model.speaking {
                    Button("Send this answer") { model.onSendHeard() }.buttonStyle(AskButton(strong: true)).fixedSize()
                }
            }
            .padding(10)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: 9).stroke(Theme.notchText.opacity(0.25)))
        }
        VStack(spacing: 6) {
            ForEach(Array(question.options.enumerated()), id: \.offset) { _, option in
                Button { model.onPick(option.label) } label: {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        if question.multi {
                            Image(systemName: model.picked.contains(option.label) ? "checkmark.square.fill" : "square")
                        }
                        VStack(alignment: .leading, spacing: 2) {
                            Text(option.label).font(Theme.rowTitle)
                            if !option.description.isEmpty {
                                Text(option.description).font(Theme.tiny).opacity(0.7)
                                    .fixedSize(horizontal: false, vertical: true).multilineTextAlignment(.leading)
                            }
                        }
                    }
                }
                .buttonStyle(AskButton())
                .accessibilityLabel(Text(option.label))
            }
            if question.multi {
                Button("Done — send the ticked ones") { model.onDonePicking() }
                    .buttonStyle(AskButton(strong: true))
                    .disabled(model.picked.isEmpty)
                    .opacity(model.picked.isEmpty ? 0.5 : 1)
            }
        }
    }

    @ViewBuilder private func permission(_ item: AskItem) -> some View {
        if !item.detail.isEmpty {
            Text(item.detail)
                .font(Theme.code).foregroundStyle(Theme.notchText)
                .lineLimit(8)
                .fixedSize(horizontal: false, vertical: true)
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: 9).fill(Theme.notchText.opacity(0.08)))
        }
        HStack(spacing: 8) {
            Button("Allow") { model.onAllow() }.buttonStyle(AskButton(strong: true))
            Button("Deny") { model.onDeny() }.buttonStyle(AskButton())
        }
        .font(Theme.rowTitle)
    }
}

/// The view takes a click also while another app has the keyboard — which is always.
private final class ClickThroughHost<Content: View>: NSHostingView<Content> {
    required init(rootView: Content) { super.init(rootView: rootView) }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError("not from a file") }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}

/// One screen's panel.
private struct AskStage {
    let panel: NSPanel
    let host: NSView
    let place: AskPlace
}

/// The asks, one after another, at the top of the screen.
final class Asks {
    private let dir: String
    private unowned let ears: Ears
    private let model = AskModel()
    /// One panel for each screen the asks are shown on; they all show the same ask.
    private var stages: [CGDirectDisplayID: AskStage] = [:]
    /// The asks taken on, oldest first; the first one is on screen.
    private var line: [AskItem] = []
    /// Asks already sent back to the terminal, so they are not looked at twice.
    private var passed: Set<String> = []
    private var answers: [String: String] = [:]
    private var speakingSince: Date?
    private let settings: SettingsFile

    var isShowing: Bool { stages.values.contains { $0.panel.isVisible } }

    init(dataHome: String, ears: Ears) {
        dir = dataHome + "/asks"
        settings = SettingsFile(path: dataHome + "/config")
        self.ears = ears

        model.onPick = { [unowned self] label in pick(label) }
        model.onDonePicking = { [unowned self] in
            guard let question = model.question, !model.picked.isEmpty else { return }
            // In the order the choices are listed, as Claude Code joins them.
            let labels = question.options.map(\.label).filter { model.picked.contains($0) }
            answered(question, labels.joined(separator: ", "))
        }
        model.onSpeak = { [unowned self] in speak() }
        model.onSendHeard = { [unowned self] in
            guard let question = model.question, !model.heard.isEmpty else { return }
            answered(question, model.heard)
        }
        model.onAllow = { [unowned self] in finish(.allow) }
        model.onDeny = { [unowned self] in finish(.deny) }
        model.onTerminal = { [unowned self] in finish(.terminal) }
    }

    private func stage(_ number: CGDirectDisplayID) -> AskStage {
        if let have = stages[number] { return have }
        let panel = NSPanel(contentRect: NSRect(x: 0, y: 0, width: AskView.width, height: 200),
                            styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
        panel.title = "Droid Ears — Claude asks"
        panel.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.mainMenuWindow)) + 2)
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary]
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = false   // a shadow would not follow the growing shape
        panel.hidesOnDeactivate = false
        panel.becomesKeyOnlyIfNeeded = true
        let place = AskPlace()
        let view = ClickThroughHost(rootView: AskView(model: model, place: place))
        view.sizingOptions = [.intrinsicContentSize]   // the panel is made as tall as the content wants
        panel.contentView = view
        let made = AskStage(panel: panel, host: view, place: place)
        stages[number] = made
        return made
    }

    /// Called a few times a second: take new asks, drop the ones nobody waits for any more.
    func poll() {
        guard FileManager.default.fileExists(atPath: dir) else { return }
        let pending = asksPending(dir: dir)
        let new = pending.filter { item in !line.contains { $0.id == item.id } && !passed.contains(item.id) }
        let mode = new.isEmpty ? "on" : (settings.get(key: "mac_ask") ?? "on")
        for item in new {
            // Asked while Claude's own window, a terminal or an editor is in front: answered
            // there, as always. ("always" as the setting shows every ask here.)
            let front = NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? ""
            if mode == "off" || (mode != "always" && isClaudeApp(bundle: front)) {
                passed.insert(item.id)
                _ = askAnswer(dir: dir, id: item.id, reply: .terminal)
                continue
            }
            askMarkSeen(dir: dir, id: item.id)
            line.append(item)
            // A question brings its own reaction along. A permission does not: say so here,
            // through the droid when one is connected, else with the Mac's own sound.
            if item.kind == .permission {
                ears.droid.react("permission")
                if ears.droid.state != "connected", ears.phase == .idle, (settings.get(key: "mac_sounds") ?? "on") == "on",
                   macEventsOn(setting: settings.get(key: "mac_events")).contains("permission") {
                    DroidBeeps.play("permission")
                }
            }
            print("ASK: \(item.kind == .permission ? "permission for \(item.tool)" : "question") from \(item.place.isEmpty ? "a session" : item.place) (\(line.count) waiting)")
        }
        // An ask whose hook is gone (the session ended, or Claude gave up waiting) is over.
        for item in line where kill(pid_t(item.pid), 0) != 0 && errno == ESRCH {
            print("ASK: nobody waits for \(item.id) any more")
            askForget(dir: dir, id: item.id)
            line.removeAll { $0.id == item.id }
        }
        if passed.count > 200 { passed.removeAll() }
        // A recording that ended with nothing understood: back to "Speak an answer".
        if model.speaking, let since = speakingSince, ears.phase == .idle, Date().timeIntervalSince(since) > 1.5 { stopSpeaking(recordingOver: true) }
        show()
    }

    /// Put the first of the line on the chosen screens, or take the panels away when the
    /// line is empty.
    private func show() {
        guard let first = line.first else {
            // Back into the notch, then away.
            if isShowing, model.shown {
                model.shown = false
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self] in
                    guard let self, self.line.isEmpty else { return }
                    for stage in self.stages.values { stage.panel.orderOut(nil) }
                    self.model.item = nil
                }
            }
            return
        }
        if model.item?.id != first.id {
            model.item = first
            model.index = 0; model.picked = []; model.heard = ""; answers = [:]
            stopSpeaking()
        }
        model.waiting = line.count - 1
        let screens = TopOfScreen.wanted(settings.get(key: "mac_screen"))
        let numbers = Set(screens.map(TopOfScreen.number))
        // A screen that is no longer wanted (unplugged, or the setting changed) loses its panel.
        for (number, stage) in stages where !numbers.contains(number) && stage.panel.isVisible { stage.panel.orderOut(nil) }
        var grow = !model.shown
        for screen in screens {
            let stage = stage(TopOfScreen.number(screen))
            let notch = TopOfScreen.notch(screen)
            stage.place.inset = notch.tall
            stage.host.layoutSubtreeIfNeeded()
            let height = min(max(stage.host.fittingSize.height, stage.host.intrinsicContentSize.height, 120), screen.frame.height * 0.8)
            // It grows out of the notch's own size, where the screen has one.
            stage.place.startWide = min(1, notch.wide / AskView.width)
            stage.place.startTall = min(1, notch.tall / height)
            let frame = NSRect(x: screen.frame.midX - AskView.width / 2, y: screen.frame.maxY - height, width: AskView.width, height: height)
            if stage.panel.frame != frame { stage.panel.setFrame(frame, display: true) }
            if !stage.panel.isVisible {
                if !isShowing { model.shown = false }
                stage.panel.orderFrontRegardless()
                grow = true
            }
        }
        // On the next turn of the run loop, so that it is seen growing.
        if grow { DispatchQueue.main.async { [weak self] in self?.model.shown = true } }
    }

    private func pick(_ label: String) {
        guard let question = model.question else { return }
        if question.multi {
            if model.picked.contains(label) { model.picked.remove(label) } else { model.picked.insert(label) }
        } else {
            answered(question, label)
        }
    }

    /// One question has its answer: on to the next, or hand all of them to Claude.
    private func answered(_ question: AskQuestion, _ answer: String) {
        guard let item = model.item else { return }
        answers[question.question] = answer
        stopSpeaking()
        model.picked = []; model.heard = ""
        if model.index + 1 < item.questions.count { model.index += 1; show() } else { finish(.answers(answers: answers)) }
    }

    private func finish(_ reply: AskReply) {
        guard let item = model.item else { return }
        stopSpeaking()
        let written = askAnswer(dir: dir, id: item.id, reply: reply)
        print("ASK: \(item.id) → \(reply)\(written ? "" : " (could not be written)")")
        passed.insert(item.id)
        line.removeAll { $0.id == item.id }
        show()
    }

    // MARK: a spoken answer

    /// Start a recording whose words become the answer instead of being pasted; a second
    /// press stops it.
    private func speak() {
        if model.speaking { ears.toggleFromMenu(); return }
        guard ears.phase == .idle, ears.capture == nil else { return }
        model.heard = ""
        model.speaking = true
        speakingSince = Date()
        ears.capture = { [weak self] text in
            guard let self else { return false }
            self.model.heard = text.trimmingCharacters(in: .whitespacesAndNewlines)
            DispatchQueue.main.async { self.stopSpeaking(recordingOver: true) }
            return true
        }
        ears.toggleFromMenu()
    }

    /// The spoken answer is over. When the ask goes away while the recording still runs,
    /// the recording is ended and its words are thrown away — never pasted somewhere.
    private func stopSpeaking(recordingOver: Bool = false) {
        guard model.speaking || speakingSince != nil else { return }
        model.speaking = false
        speakingSince = nil
        if recordingOver || ears.phase == .idle {
            ears.capture = nil
        } else {
            ears.capture = { [weak ears] _ in
                DispatchQueue.main.async { ears?.capture = nil }
                return true
            }
            if ears.phase == .recording { ears.toggleFromMenu() }
        }
    }
}
