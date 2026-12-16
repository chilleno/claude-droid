import AppKit
import AppCore
import Observation
import SwiftUI

// MARK: answering Claude at the top of the screen
//
// When Claude asks a question or wants a permission while another app is in front, the
// plugin's hook hands it to this app (core: asks.rs). It is shown where the small droid
// looks out, and what is picked here goes back to Claude through the hook. Nothing is typed
// into a terminal and no key is pressed. There is no time limit: an ask stays until it is
// answered — here, on a phone, in the Pending window or in the terminal — or sent to the
// terminal with its button. Several asks wait in a line; the first is shown here.

/// What the panel shows.
@Observable final class AskModel {
    var item: AskItem?
    /// Which of the item's questions is being asked.
    var index = 0
    /// How many more asks wait behind this one.
    var waiting = 0
    /// The pull request of the asking session's branch, once it is known ("#42").
    var pr = ""
    /// The choices ticked so far, when several may be picked.
    var picked: Set<String> = []
    /// A recording for a spoken answer is running.
    var speaking = false
    /// What was understood from it; empty: nothing yet.
    var heard = ""
    /// The words so far, while the recording runs, and how loud it is: what shows that the
    /// microphone is listening.
    var live = ""
    let meter = LevelMeter()
    /// Seconds before Claude Code takes the question back and asks in its own window; shown
    /// near the end. nil: no such clock (another computer's, or one shown in a terminal too).
    var left: Int?
    /// Shown a moment after the question went to the terminal, so that a late click is not
    /// taken for an answer.
    var goneNote = ""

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
struct AskButton: ButtonStyle {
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

/// What differs from one screen to the next: how far down its notch reaches.
@Observable final class AskPlace {
    var inset: CGFloat = 32
}

struct AskView: View {
    static let width: CGFloat = 500
    @Bindable var model: AskModel
    var place = AskPlace()

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let item = model.item {
                HStack(spacing: 12) {
                    LittleDroid(mood: 1)
                    VStack(alignment: .leading, spacing: 1) {
                        // Which session asks: its title next to what it wants, and on the
                        // line below its folder, branch, model, profile and pull request.
                        HStack(spacing: 6) {
                            Text(title(item)).font(Theme.rowTitle).foregroundStyle(Theme.notchText).lineLimit(1).layoutPriority(1)
                            if !item.session.title.isEmpty {
                                Text("· " + item.session.title).font(Theme.rowTitle).foregroundStyle(Theme.notchText.opacity(0.75)).lineLimit(1)
                            }
                        }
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
                if let left = model.left {
                    Text("Goes to Claude's own window in \(left) s — a click here keeps it")
                        .font(Theme.tiny).foregroundStyle(Theme.boxAccent)
                }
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
            } else if !model.goneNote.isEmpty {
                HStack(spacing: 12) {
                    LittleDroid(mood: 1)
                    Text(model.goneNote).font(Theme.rowTitle).foregroundStyle(Theme.notchText)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
        }
        .padding(.horizontal, 20)
        .padding(.top, place.inset + 8)
        .padding(.bottom, 16)
        .frame(width: AskView.width, alignment: .leading)
        .background(UnevenRoundedRectangle(bottomLeadingRadius: 22, bottomTrailingRadius: 22).fill(Theme.notch))
    }

    private func title(_ item: AskItem) -> String {
        item.kind == .permission ? "Claude wants to use \(item.tool)" : "Claude has a question"
    }

    private func subtitle(_ item: AskItem) -> String {
        var parts: [String] = []
        if !item.session.line.isEmpty { parts.append(item.session.line) } else if !item.place.isEmpty { parts.append("in \(item.place)") }
        if !model.pr.isEmpty { parts.append(model.pr) }
        return parts.isEmpty ? " " : parts.joined(separator: " · ")
    }

    /// Above the question: which of several it is, and its short header.
    private func counter(_ item: AskItem) -> String {
        var parts: [String] = []
        if item.questions.count > 1 { parts.append("Question \(model.index + 1) of \(item.questions.count)") }
        if let header = model.question?.header, !header.isEmpty { parts.append(header) }
        return parts.joined(separator: " · ")
    }

    @ViewBuilder private func ask(_ question: AskQuestion) -> some View {
        if let item = model.item, !counter(item).isEmpty {
            Text(counter(item).uppercased()).font(Theme.tiny).foregroundStyle(Theme.boxAccent).padding(.bottom, -6)
        }
        // A long question shows its first lines, so that the options stay on the screen; all of
        // it, scrolling past a height, with "Show more".
        LongText(text: question.question, font: Theme.words, lines: 6, most: 240)
            .id("\(model.item?.id ?? "") \(model.index)")
        if !model.heard.isEmpty || model.speaking {
            // The spoken answer: shown first, sent only when the user says so.
            VStack(alignment: .leading, spacing: 8) {
                if model.speaking {
                    // The bars move with the voice and the words appear as they are understood.
                    HStack(alignment: .top, spacing: 10) {
                        LevelBarsView(meter: model.meter)
                        Text(model.live.isEmpty ? "Listening… speak, then press Stop." : model.live)
                            .font(Theme.note).foregroundStyle(Theme.notchText.opacity(model.live.isEmpty ? 0.6 : 1))
                            .lineLimit(6).truncationMode(.head)
                            .fixedSize(horizontal: false, vertical: true)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                } else {
                    Text("“\(model.heard)”")
                        .font(Theme.note).foregroundStyle(Theme.notchText)
                        .lineLimit(8)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if !model.speaking {
                    Button("Send this answer") { model.onSendHeard() }.buttonStyle(AskButton(strong: true)).fixedSize()
                }
            }
            .padding(10)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: 9).stroke(Theme.notchText.opacity(0.25)))
        }
        // Many options, or long ones, scroll past a height: the panel never runs off the screen,
        // and the button that sends the ticked ones stays below them.
        VStack(spacing: 6) {
            Capped(most: 340) {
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
                }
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
            // All of what it would run: a long command scrolls in its box, Allow and Deny below.
            Capped(most: 220) {
                Text(item.detail)
                    .font(Theme.code).foregroundStyle(Theme.notchText)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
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

/// Its content as it is, up to `most` points tall; taller, in a box of that height that scrolls.
struct Capped<Content: View>: View {
    let most: CGFloat
    @ViewBuilder let content: Content
    @State private var height: CGFloat = 0
    var body: some View {
        if height > most {
            ScrollView { measured }.frame(height: most)
        } else { measured }
    }
    private var measured: some View {
        content.onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
    }
}

/// A long text: its first `lines` and "Show more"; opened, all of it (scrolling past `most`
/// points) and "Show less".
struct LongText: View {
    let text: String
    let font: Font
    let lines: Int
    let most: CGFloat
    @State private var open = false
    @State private var whole: CGFloat = 0
    @State private var shown: CGFloat = 0
    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            if open {
                Capped(most: most) { words(nil) }
            } else {
                words(lines)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { shown = $0 }
                    .background(alignment: .topLeading) {
                        words(nil).hidden().accessibilityHidden(true)
                            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { whole = $0 }
                    }
            }
            if open || whole > shown + 1 {
                Button(open ? "Show less" : "Show more") { open.toggle() }
                    .buttonStyle(.plain).font(Theme.tiny.weight(.semibold)).foregroundStyle(Theme.boxAccent)
            }
        }
    }
    private func words(_ limit: Int?) -> some View {
        Text(text).font(font).foregroundStyle(Theme.notchText).lineLimit(limit)
            .fixedSize(horizontal: false, vertical: true).frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// The view takes a click also while another app has the keyboard — which is always.
final class ClickThroughHost<Content: View>: NSHostingView<Content> {
    required init(rootView: Content) { super.init(rootView: rootView) }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError("not from a file") }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}

/// One screen's panel.
private struct AskStage {
    let window: NotchWindow
    let host: NSView
    let place: AskPlace
}

/// The asks, one after another, at the top of the screen.
final class Asks {
    private let dir: String
    private var sweepTurn = 0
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
    /// Until when the "went to the terminal" note stays.
    private var goneUntil = Date.distantPast
    private let settings: SettingsFile

    var isShowing: Bool { stages.values.contains { $0.window.isVisible } }

    /// Every ask that waits for an answer, oldest first: what the folder holds, not only
    /// what this panel took on (the Pending window and the menu show it).
    func waiting() -> [AskItem] { FileManager.default.fileExists(atPath: dir) ? asksPending(dir: dir) : [] }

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
        let place = AskPlace()
        let view = ClickThroughHost(rootView: AskView(model: model, place: place))
        view.sizingOptions = [.intrinsicContentSize]   // the window is made as tall as the content wants
        let made = AskStage(window: NotchWindow(content: view, clicks: true, title: "Droid Ears — Claude asks"), host: view, place: place)
        stages[number] = made
        return made
    }

    /// Called a few times a second: take new asks, drop the ones nobody waits for any more.
    func poll() {
        guard FileManager.default.fileExists(atPath: dir) else { return }
        // Shown in a terminal too and answered or cancelled there: gone from here (about
        // once a second; a cancel runs no hook, so the session's record is looked at).
        sweepTurn += 1
        if sweepTurn % 4 == 0 { for id in asksSweep(dir: dir) { print("ASK: \(id) was settled in the terminal") } }
        let pending = asksPending(dir: dir)
        let new = pending.filter { item in !line.contains { $0.id == item.id } && !passed.contains(item.id) }
        let mode = new.isEmpty ? "on" : (settings.get(key: "mac_ask") ?? "on")
        // A phone that shows questions and listens: what is asked waits for it too.
        let phoneTakes = !new.isEmpty && devicesList(now: Date().timeIntervalSince1970).contains { $0.here && $0.asks && $0.status.messages }
        for item in new {
            // Asked while Claude's own window, a terminal or an editor is in front: answered
            // there, as always — unless a phone is there to answer it (`askPlace` says why).
            // ("always" as the setting shows every ask here.) From another computer: always
            // shown here (a Claude window in front here belongs to another session).
            let front = NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? ""
            switch askPlace(id: item.id, remote: item.remote, mode: mode, claudeInFront: isClaudeApp(bundle: front), phoneTakes: phoneTakes) {
            case .window:
                passed.insert(item.id)
                _ = askAnswer(dir: dir, id: item.id, reply: .terminal)
                print("ASK: \(item.kind == .permission ? "permission" : "question") left to the terminal — \(mode == "off" ? "switched off" : "\(front) is in front")")
                continue
            case .phones:
                // The terminal in front shows it; it stays for the phones, not at the notch.
                passed.insert(item.id)
                print("ASK: \(item.kind == .permission ? "permission" : "question") from \(item.place.isEmpty ? "a session" : item.place) on the phones and in the terminal — \(front) is in front")
                continue
            case .notch: break
            }
            askMarkSeen(dir: dir, id: item.id)
            line.append(item)
            // A question brings its own reaction along. A permission does not: say so here,
            // through the droid when one is connected, else with the Mac's own sound.
            if item.kind == .permission {
                ears.droid.react("permission")
                if ears.droid.state != "connected", ears.phase == .idle, (settings.get(key: "mac_sounds") ?? "on") == "on",
                   macEventsOn(setting: settings.get(key: "mac_events")).contains("permission") {
                    MacSound.play("permission", settings: settings)
                }
            }
            print("ASK: \(item.kind == .permission ? "permission for \(item.tool)" : "question") from \(item.place.isEmpty ? "a session" : item.place) (\(line.count) waiting)")
        }
        // An ask whose file went (answered in the terminal, handed over to it, or its other
        // computer's connection ended) or whose hook is gone (the session ended) is over.
        for item in line where !askExists(dir: dir, id: item.id) || (!item.remote && kill(pid_t(item.pid), 0) != 0 && errno == ESRCH) {
            print("ASK: nobody waits for \(item.id) any more")
            // The one shown ran out of time: say where it went instead of just vanishing.
            if item.id == model.item?.id, let left = model.left, left <= 2 {
                model.goneNote = "That question went to Claude's own window — answer it there."
                goneUntil = Date().addingTimeInterval(4)
            }
            askForget(dir: dir, id: item.id)
            line.removeAll { $0.id == item.id }
        }
        if passed.count > 200 { passed.removeAll() }
        // While an answer is spoken, the hook's hand-over to the terminal waits.
        if model.speaking { busy() }
        // A recording that ended with nothing understood: back to "Speak an answer".
        if model.speaking, let since = speakingSince, ears.phase == .idle, Date().timeIntervalSince(since) > 1.5 { stopSpeaking(recordingOver: true) }
        model.left = line.first.flatMap(secondsLeft)
        show()
    }

    /// The hook hands the question to the terminal after the hand-over time with nothing done
    /// here (each click starts it again). Its seconds left, in the last fifteen; nil otherwise.
    private func secondsLeft(_ item: AskItem) -> Int? {
        // Another computer's has its own clock; one shown in a terminal too is not held.
        guard !item.remote, !item.id.hasPrefix("typed-"), !item.id.hasPrefix("relay-") else { return nil }
        // No time set (the default): it waits until it is answered somewhere, with no clock.
        guard let handover = Int(settings.get(key: "ask_handover") ?? "never"), handover > 0 else { return nil }
        let files = FileManager.default
        func changed(_ name: String) -> Date? { (try? files.attributesOfItem(atPath: dir + "/" + name))?[.modificationDate] as? Date }
        guard let posted = changed(item.id + ".ask.json") else { return nil }
        let touched = max(posted, changed(item.id + ".seen") ?? posted)
        let left = handover - Int(Date().timeIntervalSince(touched))
        return left <= 15 ? max(0, left) : nil
    }

    /// Put the first of the line on the chosen screens, or let the panels go back into the
    /// notch when the line is empty.
    private func show() {
        guard let first = line.first else {
            if !model.goneNote.isEmpty, Date() < goneUntil {
                model.item = nil
                for screen in TopOfScreen.wanted(settings.get(key: "mac_screen")) {
                    let stage = stage(TopOfScreen.number(screen))
                    stage.place.inset = TopOfScreen.notch(screen).tall
                    stage.window.open(on: screen, size: NSSize(width: AskView.width, height: stage.place.inset + 70))
                }
                return
            }
            model.goneNote = ""
            if isShowing {
                for stage in stages.values { stage.window.close() }
                // What it showed stays until it is gone, so that it does not go blank on the way.
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) { [weak self] in
                    if self?.line.isEmpty == true { self?.model.item = nil }
                }
            }
            return
        }
        model.goneNote = ""
        if model.item?.id != first.id {
            model.item = first
            model.index = 0; model.picked = []; model.heard = ""; answers = [:]
            // The pull request is looked up in the session's folder: not here for another computer.
            model.pr = first.remote ? "" : PullRequests.number(cwd: first.session.cwd, branch: first.session.branch) { [weak self] found in
                if self?.model.item?.id == first.id { self?.model.pr = found; self?.show() }
            } ?? ""
            stopSpeaking()
        }
        model.waiting = line.count - 1
        let screens = TopOfScreen.wanted(settings.get(key: "mac_screen"))
        let numbers = Set(screens.map(TopOfScreen.number))
        // A screen that is no longer wanted (unplugged, or the setting changed) loses its panel.
        for (number, stage) in stages where !numbers.contains(number) { stage.window.close() }
        for screen in screens {
            let stage = stage(TopOfScreen.number(screen))
            stage.place.inset = TopOfScreen.notch(screen).tall
            stage.host.layoutSubtreeIfNeeded()
            let height = min(max(stage.host.fittingSize.height, stage.host.intrinsicContentSize.height, 120), screen.frame.height * 0.8)
            stage.window.open(on: screen, size: NSSize(width: AskView.width, height: height))
        }
    }

    /// The user works on the ask shown: the hook's hand-over time to the terminal starts again.
    private func busy() {
        if let item = model.item, !item.remote { askMarkSeen(dir: dir, id: item.id) }
    }

    private func pick(_ label: String) {
        guard let question = model.question else { return }
        busy()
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
        busy()
        stopSpeaking()
        model.picked = []; model.heard = ""
        if model.index + 1 < item.questions.count { model.index += 1; show() } else { finish(.answers(answers: answers)) }
    }

    /// Answered somewhere else in this app (the Pending window): the same as here. The one on
    /// the screen moves on at once; the hook, a phone and the folder learn it from the reply.
    func answer(_ item: AskItem, _ reply: AskReply) {
        if model.item?.id == item.id { return finish(reply) }
        let written = askAnswer(dir: dir, id: item.id, reply: reply)
        print("ASK: \(item.id) → \(reply) (Pending)\(written ? "" : " (could not be written)")")
        passed.insert(item.id)
        line.removeAll { $0.id == item.id }
        show()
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
        model.live = ""
        model.speaking = true
        speakingSince = Date()
        ears.onAskLevel = { [weak self] level in self?.model.meter.push(level) }
        // The words go into this panel while they are spoken, not into the box at the
        // bottom of the screen: this is where the user is looking.
        ears.onAskWords = { [weak self] text, dim in
            guard let self, self.model.speaking else { return false }
            if !dim { self.model.live = text }
            return true
        }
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
        model.live = ""
        ears.onAskLevel = nil
        ears.onAskWords = nil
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
