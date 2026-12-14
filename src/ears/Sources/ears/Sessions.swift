import AppKit
import AppCore
import Foundation
import Observation
import SwiftUI

// MARK: the Claude Code sessions that run now

extension SessionItem: Identifiable {
    /// The session on its computer: two computers could, in theory, name a session alike.
    public var key: String { computerKey + "/" + id }
    /// Runs where a message can reach it at all (a channel here or on a paired computer,
    /// or an iTerm2 tab on this Mac), busy or not.
    var reachable: Bool { !via.isEmpty }
}

/// One thing said, as the window shows it.
struct SaidLine: Identifiable, Equatable {
    let id: Int
    let fromUser: Bool
    let text: String
    /// The time of day; empty when the record has none.
    let when: String
    /// The lenses that rewrote the user's words before they were sent; empty: none.
    var lenses = ""
    /// Longer than the window shows at first.
    var long: Bool { text.count > 900 || text.split(separator: "\n", omittingEmptySubsequences: false).count > 12 }
}

/// What was said, with its Markdown shown as format instead of as signs: bold, italics,
/// code, headings, list items. One text, so selecting it and the line limit work as before.
/// A link stays plain words: what a session said is not something to click through.
func saidFormat(_ text: String) -> AttributedString {
    func inline(_ words: String) -> AttributedString {
        var made = (try? AttributedString(markdown: words, options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace)))
            ?? AttributedString(words)
        made.link = nil
        return made
    }
    func plain(_ words: String, _ intent: InlinePresentationIntent) -> AttributedString {
        var made = AttributedString(words)
        made.inlinePresentationIntent = intent
        return made
    }
    var pieces: [AttributedString] = []
    var fenced = false
    for raw in text.components(separatedBy: "\n") {
        let line = raw.trimmingCharacters(in: .whitespaces)
        if line.hasPrefix("```") { fenced.toggle(); continue }
        if fenced || line.hasPrefix("|") {
            // Code, and the rows of a table: as written, in the fixed-width face.
            pieces.append(plain(raw, .code))
        } else if line.hasPrefix("#"), let title = line.range(of: #"^#{1,6}\s+"#, options: .regularExpression) {
            var made = inline(String(line[title.upperBound...]))
            made.inlinePresentationIntent = .stronglyEmphasized
            pieces.append(made)
        } else if let mark = raw.range(of: #"^\s*[-*+]\s+"#, options: .regularExpression) {
            let indent = String(raw.prefix { $0 == " " || $0 == "\t" })
            pieces.append(AttributedString(indent + "•  ") + inline(String(raw[mark.upperBound...])))
        } else {
            pieces.append(inline(raw))
        }
    }
    var out = AttributedString()
    for (index, piece) in pieces.enumerated() {
        if index > 0 { out.append(AttributedString("\n")) }
        out.append(piece)
    }
    return out
}

/// A saved prompt as it is being written: a new one, or one that is changed.
struct PromptDraft: Identifiable, Equatable {
    let id = UUID()
    /// The name it is saved under now; empty for a new one.
    var was = ""
    var name = ""
    var text = ""
    /// Why it could not be saved.
    var problem = ""
}

/// Two lenses, one of each row (their ids): what rewrote, or rewrites, a message.
struct LensPair: Equatable {
    var language: String
    var expert: String
    var tag: String { lensTag(language: language, expert: expert) }
}

/// What the lenses made of a message, shown before it is sent: the words as written, after
/// the language lens, and the text to send; or why nothing came of it.
struct LensPreview: Identifiable, Equatable {
    let id = UUID()
    /// The session it is for, by its key.
    var session: String
    var original: String
    var language = ""
    var last = ""
    var lenses: LensPair
    var error = ""
    var seconds = 0.0
}

/// What is done with a preview.
enum LensDecision { case send, edit, original, cancel }

/// What the Sessions window shows. The sessions and their records are read by the core.
@Observable final class SessionsModel {
    /// How many things said are shown of a session.
    static let shown: UInt32 = 5

    var local: [SessionItem] = []
    var remote: [SessionItem] = []
    /// The paired computers that send here, by name: each has its place in the list even
    /// while it reports nothing.
    var computers: [String] = []
    var selected: String?
    var lines: [SaidLine] = []
    /// The lines shown in full.
    var expanded: Set<Int> = []
    var draft = "" { didSet { if draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { draftLenses = nil } } }
    var sending = false
    /// The last thing that happened: "Sent", or why it could not be.
    var status = ""
    /// A message is being dictated: its words so far, and how loud.
    var speaking = false
    var live = ""
    let meter = LevelMeter()
    /// False until the first look came back.
    var loaded = false

    /// The saved prompts: messages used again and again, each under a name.
    var prompts: [SavedPrompt] = []
    /// The one being written or changed; nil: none.
    var editing: PromptDraft?
    /// The name of the one the user is asked about deleting.
    var removing: String?

    // Lenses, in the home session's conversation only: one choice in each row (their ids),
    // kept in the settings until changed; whether what they make is shown before it is sent.
    @ObservationIgnored let lensKinds = lensCatalog()
    var lenses = LensPair(language: "off", expert: "off")
    var lensCheck = true
    /// A lens is on: Send has them rewrite the message first.
    var lensesOn: Bool { !lenses.tag.isEmpty }
    /// Rewriting now; and what came of it, shown before it is sent.
    var rewriting = false
    var lensPreview: LensPreview?
    /// What is in the box was rewritten already (Edit on a preview): Send sends it as it is,
    /// noted with these lenses. Nil again once the box is emptied or another session picked.
    var draftLenses: LensPair?

    @ObservationIgnored var onSend: (SessionItem, String) -> Void = { _, _ in }
    /// A preview's text goes (true: the rewritten one; false: the words as written).
    @ObservationIgnored var onDeliver: (LensPreview, Bool) -> Void = { _, _ in }
    /// The lenses or "Check before sending" were changed: they are kept.
    @ObservationIgnored var onLensChoose: () -> Void = {}
    /// Save a prompt (the name it had, its name, its text): "" or what stood in the way.
    @ObservationIgnored var onSavePrompt: (String, String, String) -> String = { _, _, _ in "" }
    @ObservationIgnored var onRemovePrompt: (String) -> Void = { _ in }
    @ObservationIgnored var onSpeak: () -> Void = {}
    @ObservationIgnored var onPick: () -> Void = {}

    @ObservationIgnored private let clock: DateFormatter = {
        let formatter = DateFormatter()
        formatter.dateFormat = "HH:mm"
        return formatter
    }()
    @ObservationIgnored private let stamp: ISO8601DateFormatter = {
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return formatter
    }()

    /// The home session as Settings has it: switched on, its name, how it stands. While it
    /// runs it is `homeSession`, shown apart at the top; while it does not, its place says so.
    var homeOn = false
    var homeLabel = ""
    var homeStatus = ""
    /// The home session while it runs (this Mac's only).
    var homeSession: SessionItem? { local.first { $0.home } }
    /// The home session's terminal in Droid Ears, shown when it is picked (one for the app).
    @ObservationIgnored let terminal = HomeTerminalFeed()
    /// Its Claude runs in that terminal.
    var terminalRunning = false
    /// Picked in the list while the home session is switched on but not (yet) known as a
    /// session: its terminal is shown, where Claude may ask something before it starts.
    static let homeTerminalKey = "~home"
    /// This Mac's other sessions: the home session runs them and is never listed among them.
    var others: [SessionItem] { local.filter { !$0.home } }

    /// In the home session's conversation: the session what is written there is for, by its
    /// key. It still goes to the home session, which passes it on word for word. Nil: for
    /// the home session itself. Back to nil when another session is picked or the window closes.
    var relayTo: String?
    /// Its name, for the note should it stop running.
    var relayName = ""
    /// The sessions the home session can pass a message on to: this Mac's others, then the
    /// paired computers'.
    var relayChoices: [SessionItem] { others + remote }
    /// The session picked to pass on to, while it runs.
    var relayTarget: SessionItem? { relayTo.flatMap { key in relayChoices.first { $0.key == key } } }

    func relay(to key: String?) {
        relayTo = key
        relayName = relayTarget?.title ?? ""
        status = ""
    }

    var all: [SessionItem] { local + remote }
    /// For pictures: the time the words are said at ("Done · 4 min ago").
    var pretendTime: Date?
    var now: Date { pretendTime ?? Date() }
    var picked: SessionItem? { all.first { $0.key == selected } }

    /// The other computers' sessions, one group per computer; a paired computer that
    /// reports nothing has an empty group.
    var groups: [(computer: String, sessions: [SessionItem])] {
        var names = computers
        for session in remote where !names.contains(session.computer) { names.append(session.computer) }
        return names.map { name in (name, remote.filter { $0.computer == name }) }
    }

    func take(home: HomeSettings) {
        if homeOn != home.on { homeOn = home.on }
        if homeLabel != home.label { homeLabel = home.label }
        if homeStatus != home.status { homeStatus = home.status }
    }

    func take(local: [SessionItem], remote: [SessionItem], computers: [String]) {
        if self.local != local { self.local = local }
        if self.remote != remote { self.remote = remote }
        if self.computers != computers { self.computers = computers }
        loaded = true
        // The session picked to pass on to no longer runs: what is written goes home again.
        if relayTo != nil, relayTarget == nil {
            relayTo = nil
            status = "\(relayName.isEmpty ? "That session" : relayName) is no longer running: messages go to \(homeSession?.title ?? homeLabel) again."
        }
        if selected == Self.homeTerminalKey, homeSession == nil, homeOn { return }
        if selected == nil || picked == nil { selected = all.first?.key; onPick() }
    }

    func take(lines said: [SessionLine], of key: String) {
        guard key == selected else { return }
        let shown = said.enumerated().map { index, line in
            SaidLine(id: index, fromUser: line.fromUser, text: line.text,
                     when: stamp.date(from: line.at).map(clock.string(from:)) ?? "", lenses: line.lenses)
        }
        if shown != lines {
            // Other words: what was opened in full belongs to the old ones.
            if shown.map(\.text) != lines.map(\.text) { expanded = [] }
            lines = shown
        }
    }

    /// Put a saved prompt into the message: after what is written there already, on a line
    /// of its own. Nothing is sent; Send stays the user's.
    func use(_ prompt: SavedPrompt) {
        let written = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        draft = written.isEmpty ? prompt.text : written + "\n" + prompt.text
        status = ""
    }

    /// Save what is being written. It stays open, with the reason, when it cannot be saved.
    func saveEditing() {
        guard var draft = editing else { return }
        draft.problem = onSavePrompt(draft.was, draft.name, draft.text)
        editing = draft.problem.isEmpty ? nil : draft
    }

    /// What is done with the preview of what the lenses made.
    func decide(_ how: LensDecision) {
        guard let preview = lensPreview else { return }
        lensPreview = nil
        switch how {
        case .cancel: status = ""
        case .edit:
            // The rewritten text in the box, to change; Send then sends it without rewriting it again.
            draft = preview.last; draftLenses = preview.lenses; status = ""
        case .send: onDeliver(preview, true)
        case .original: onDeliver(preview, false)
        }
    }

    func pick(_ key: String?) {
        // A click on a line that is no session (a computer's name) picks nothing new.
        guard let key, key != selected, all.contains(where: { $0.key == key }) || (key == Self.homeTerminalKey && homeOn) else { return }
        selected = key
        lines = []
        expanded = []
        status = ""
        relayTo = nil
        draftLenses = nil
        onPick()
    }
}

struct SessionsView: View {
    @Bindable var model: SessionsModel
    @FocusState private var writing: Bool

    var body: some View {
        HStack(spacing: 0) {
            list.frame(width: 300)
            Divider()
            detail.frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .frame(minWidth: 720, minHeight: 420)
        .sheet(item: $model.editing) { _ in PromptEditor(model: model) }
        .sheet(item: $model.lensPreview) { preview in LensPreviewView(model: model, preview: preview) }
        .confirmationDialog("Delete the prompt “\(model.removing ?? "")”?",
                            isPresented: Binding(get: { model.removing != nil }, set: { if !$0 { model.removing = nil } })) {
            Button("Delete", role: .destructive) {
                if let name = model.removing { model.onRemovePrompt(name) }
                model.removing = nil
            }
        }
    }

    // MARK: the list

    private var list: some View {
        List(selection: Binding(get: { model.selected }, set: { model.pick($0) })) {
            // The home session runs the others: its own place, above them.
            if let home = model.homeSession {
                Section("Home") { homeRow(home).tag(home.key) }
            } else if model.homeOn {
                Section("Home") { homeOff.tag(SessionsModel.homeTerminalKey) }
            }
            Section("On this Mac") {
                if model.others.isEmpty {
                    Text(!model.loaded ? "Looking…" : model.homeSession != nil ? "No other Claude Code session is running." : "No Claude Code session is running.")
                        .font(Theme.note).foregroundStyle(.secondary)
                }
                ForEach(model.others) { row($0).tag($0.key) }
            }
            Section("On other computers") {
                if model.groups.isEmpty {
                    Text("None. A Mac running Droid Link and paired with this one (Settings › Devices) shows its sessions here.")
                        .font(Theme.note).foregroundStyle(.secondary)
                }
                ForEach(model.groups, id: \.computer) { group in
                    Label(group.computer, systemImage: "desktopcomputer").font(Theme.label).foregroundStyle(.secondary)
                        .selectionDisabled()
                    if group.sessions.isEmpty {
                        Text("No sessions reported")
                            .font(Theme.tiny).foregroundStyle(.secondary)
                            .help("It needs a Droid Link newer than 0.12, running, and a Claude Code session there.")
                            .selectionDisabled()
                    }
                    ForEach(group.sessions) { row($0).tag($0.key) }
                }
            }
        }
        .listStyle(.sidebar)
    }

    /// The home session: larger, with its house, its name and its state; picked, it is
    /// written and talked to like any other.
    private func homeRow(_ session: SessionItem) -> some View {
        HStack(spacing: 10) {
            Image(systemName: "house.fill").font(.system(size: 15, weight: .semibold)).foregroundStyle(Theme.onAccent)
                .frame(width: 30, height: 30).background(Theme.accent, in: Circle())
            VStack(alignment: .leading, spacing: 2) {
                Text(session.title).font(Theme.rowTitle).lineLimit(1)
                Text(session.words(model.now)).font(Theme.tiny).foregroundStyle(session.state == .done ? Color.secondary : session.state.colour).lineLimit(1)
                Text("Runs your other sessions").font(Theme.tiny).foregroundStyle(.tertiary).lineLimit(1)
            }
        }
        .padding(.vertical, 4)
        .help(session.words(model.now))
    }

    /// Switched on, but not running: its place stays, and says why.
    private var homeOff: some View {
        HStack(spacing: 10) {
            Image(systemName: "house").font(.system(size: 15, weight: .semibold)).foregroundStyle(.secondary)
                .frame(width: 30, height: 30).background(Color.secondary.opacity(0.15), in: Circle())
            VStack(alignment: .leading, spacing: 2) {
                Text(model.homeLabel).font(Theme.rowTitle).foregroundStyle(.secondary).lineLimit(1)
                Text(model.terminalRunning ? "Starting in its terminal" : "Not running").font(Theme.tiny).foregroundStyle(.secondary)
                if !model.homeStatus.isEmpty { Text(model.homeStatus).font(Theme.tiny).foregroundStyle(.tertiary).lineLimit(2) }
            }
        }
        .padding(.vertical, 4)
    }

    private func row(_ session: SessionItem) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            // The same three states as the Attention window and the phone.
            Circle().fill(session.state.colour).frame(width: 8, height: 8)
                .help(session.words(model.now))
            VStack(alignment: .leading, spacing: 2) {
                // The home session: with a house, under the name the user gave it.
                if session.home { Label(session.title, systemImage: "house.fill").font(Theme.rowTitle).lineLimit(1) }
                else { Text(session.title).font(Theme.rowTitle).lineLimit(1) }
                if !session.line.isEmpty { Text(session.line).font(Theme.tiny).foregroundStyle(.secondary).lineLimit(1) }
                // Its own turn may be over: it still works while its subagents do.
                Text(session.words(model.now)).font(Theme.tiny).foregroundStyle(session.state == .done ? Color.secondary : session.state.colour).lineLimit(1)
                if !session.reachable {
                    Text(session.place == "app" ? "Claude app · view only" : session.computerKey.isEmpty ? "another terminal · view only" : "view only")
                        .font(Theme.tiny).foregroundStyle(.tertiary)
                }
            }
        }
        .padding(.vertical, 3)
    }

    // MARK: the picked session

    @ViewBuilder private var detail: some View {
        if model.selected == SessionsModel.homeTerminalKey, model.picked == nil {
            // Switched on, its Claude not known as a session yet: its terminal, where it may
            // be asking something before it starts (the folder's trust question, a sign-in).
            VStack(spacing: 0) {
                VStack(alignment: .leading, spacing: 3) {
                    Label(model.homeLabel, systemImage: "house.fill").font(Theme.rowTitle)
                    Text(model.homeStatus.isEmpty ? "Not running" : model.homeStatus).font(Theme.tiny).foregroundStyle(.secondary).lineLimit(2)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 16).padding(.vertical, 10)
                Divider()
                homeTerminal
            }
        } else if let session = model.picked {
            VStack(spacing: 0) {
                VStack(alignment: .leading, spacing: 3) {
                    if session.home { Label(session.title, systemImage: "house.fill").font(Theme.rowTitle) }
                    else { Text(session.title).font(Theme.rowTitle) }
                    Text(([session.computer, session.line].filter { !$0.isEmpty } + [session.words(model.now)])
                        .filter { !$0.isEmpty }.joined(separator: " · "))
                        .font(Theme.tiny).foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 16).padding(.vertical, 10)
                Divider()
                // The home session's conversation: what is written may be for another
                // session, which the home session passes on.
                if session.home, !model.relayChoices.isEmpty {
                    relayPicker(session)
                    Divider()
                }
                // The home session: its terminal, as Claude Code shows itself; the others,
                // what was last said in them.
                if session.home && session.via == "droid" { homeTerminal } else { said(session) }
                Divider()
                composer(session)
            }
        } else {
            ContentUnavailableView("No session picked", systemImage: "bubble.left.and.bubble.right",
                                   description: Text("Pick a session to see what was last said in it."))
        }
    }

    /// The home session's terminal: typed into like any terminal (click into it first).
    private var homeTerminal: some View {
        HomeTerminalPane(feed: model.terminal)
            .padding(.leading, 8).padding(.vertical, 4)
            .background(Color(nsColor: NSColor(calibratedRed: 0.11, green: 0.11, blue: 0.12, alpha: 1)))
            .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    /// Who what is written in the home session's conversation is for: the home session
    /// itself, or another session (this Mac's or a paired computer's) that it passes it on to.
    private func relayPicker(_ home: SessionItem) -> some View {
        let target = model.relayTarget
        return HStack(spacing: 8) {
            Text("To").font(Theme.hint).foregroundStyle(.secondary)
            Picker("To", selection: Binding(get: { model.relayTo ?? "" }, set: { model.relay(to: $0.isEmpty ? nil : $0) })) {
                Label("\(home.title) itself", systemImage: "house.fill").tag("")
                Divider()
                ForEach(model.relayChoices) { other in
                    Text("\(other.title) — \(other.computer.isEmpty ? "this Mac" : other.computer) · \(other.words(model.now))").tag(other.key)
                }
            }
            .labelsHidden().fixedSize()
            if let target {
                Circle().fill(target.state.colour).frame(width: 8, height: 8).help(target.words(model.now))
                Text("via \(home.title)").font(Theme.tiny).foregroundStyle(.secondary)
            }
            Spacer(minLength: 0)
            if target == nil {
                Text("Or pick a session for \(home.title) to pass the message on to.").font(Theme.tiny).foregroundStyle(.tertiary).lineLimit(1)
            }
        }
        .padding(.horizontal, 16).padding(.vertical, 7)
        .background(target == nil ? Color.clear : Theme.accent.opacity(0.10))
    }

    @ViewBuilder private func said(_ session: SessionItem) -> some View {
        if model.lines.isEmpty {
            ContentUnavailableView(session.computerKey.isEmpty ? "Nothing said yet" : "Waiting for \(session.computer)",
                                   systemImage: "text.bubble",
                                   description: Text(session.computerKey.isEmpty
                                        ? "This session's record holds no messages yet."
                                        : "It tells what was last said while this window is open; that can take a few seconds."))
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else {
            ScrollViewReader { scroll in
                ScrollView {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("The last \(model.lines.count) messages").font(Theme.tiny).foregroundStyle(.tertiary)
                            .frame(maxWidth: .infinity, alignment: .center)
                        ForEach(model.lines) { line in bubble(line).id(line.id) }
                    }
                    .padding(16)
                }
                .onChange(of: model.lines) { if let last = model.lines.last { scroll.scrollTo(last.id, anchor: .bottom) } }
                .onAppear { if let last = model.lines.last { scroll.scrollTo(last.id, anchor: .bottom) } }
            }
        }
    }

    private func bubble(_ line: SaidLine) -> some View {
        let open = model.expanded.contains(line.id)
        return VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 6) {
                Text(line.fromUser ? "You" : "Claude").font(Theme.hint)
                Text(line.when).font(Theme.tiny).foregroundStyle(.secondary)
                if !line.lenses.isEmpty {
                    Label(line.lenses, systemImage: "camera.filters").font(Theme.tiny).foregroundStyle(Theme.accent)
                        .help("Rewritten by \(model.lensKinds.name) before it was sent")
                }
                Spacer()
                if line.long {
                    Button(open ? "Show less" : "Show all") {
                        if open { model.expanded.remove(line.id) } else { model.expanded.insert(line.id) }
                    }
                    .buttonStyle(.link).font(Theme.tiny)
                }
            }
            Text(saidFormat(line.text))
                .font(Theme.words)
                .lineLimit(open ? nil : 12)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(10)
        .background(line.fromUser ? Theme.saidByUser : Theme.saidByClaude, in: RoundedRectangle(cornerRadius: 8))
    }

    // MARK: a message for it

    @ViewBuilder private func composer(_ session: SessionItem) -> some View {
        let via = session.home ? model.relayTarget : nil
        VStack(alignment: .leading, spacing: 8) {
            prompts(session)
            if session.home, session.reachable { lensRow }
            if let via {
                Label("To: \(via.title) via \(session.title)", systemImage: "arrow.turn.up.right")
                    .font(Theme.hint).foregroundStyle(Theme.accent).lineLimit(1)
            }
            if session.reachable {
                HStack(alignment: .bottom, spacing: 8) {
                    if model.speaking {
                        HStack(spacing: 10) {
                            LevelBarsView(meter: model.meter)
                            Text(model.live.isEmpty ? "Listening…" : model.live).font(Theme.words)
                                .foregroundStyle(model.live.isEmpty ? .secondary : .primary)
                                .frame(maxWidth: .infinity, alignment: .leading)
                        }
                        .padding(.vertical, 4)
                    } else {
                        TextField(via.map { "A message for \($0.title), passed on by \(session.title)" } ?? "A message for this session", text: $model.draft, axis: .vertical)
                            .textFieldStyle(.roundedBorder)
                            .lineLimit(1...6)
                            .focused($writing)
                            .onSubmit { send(session) }
                    }
                    Button { model.onSpeak() } label: {
                        Image(systemName: model.speaking ? "stop.circle.fill" : "mic")
                    }
                    .help(model.speaking ? "Stop: the words go into the message" : "Dictate the message")
                    // The lenses that rewrite it before it goes (or rewrote it: Edit on a preview).
                    if session.home, let tag = (model.draftLenses ?? (model.lensesOn ? model.lenses : nil))?.tag {
                        Text(tag).font(Theme.tiny).lineLimit(1).padding(.horizontal, 6).padding(.vertical, 2)
                            .background(Theme.accent.opacity(0.16), in: Capsule()).foregroundStyle(Theme.accent)
                            .help(model.draftLenses != nil ? "Rewritten by \(model.lensKinds.name): sent as it is" : "\(model.lensKinds.name) rewrite the message when you send it")
                    }
                    // Not for the home session's terminal: Return there is Claude's.
                    Button(model.rewriting ? "Rewriting…" : "Send") { send(session) }
                        .keyboardShortcut(session.via == "droid" ? nil : .defaultAction)
                        .disabled(!session.canSend || model.sending || model.speaking || model.rewriting
                                  || model.draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
                Text(!model.status.isEmpty ? model.status
                     : !session.canSend ? session.note
                     : session.home && model.draftLenses == nil && model.lensesOn
                        ? "Send has \(model.lensKinds.name) (\(model.lenses.tag)) rewrite the message first\(model.lensCheck ? ", and shows it to you before it goes" : ", then sends it")."
                     : via != nil ? "Send hands the message to \(session.title), which passes it on to \(via?.title ?? "") as a request: it works on it in a subagent and reports back to \(session.title)."
                     : session.via == "remote" ? "Send hands the message to \(session.computer), which gives it to this session through the plugin's channel. Nothing is typed."
                     : session.via == "remote-typed" ? "Send hands the message to \(session.computer), whose Droid Link types it into this session's iTerm2 tab there and presses Return."
                     : session.via == "channel" ? "Send hands the message to this session through the plugin's channel. Nothing is typed."
                     : session.via == "droid" ? "Send types the message into the terminal above and presses Return; or click into the terminal and type there."
                     : "Send types the message into this session's iTerm2 tab and presses Return.")
                    .font(Theme.tiny).foregroundStyle(.secondary)
            } else {
                Label(session.note, systemImage: "eye").font(Theme.note).foregroundStyle(.secondary)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 16).padding(.vertical, 12)
    }

    // MARK: lenses

    /// Above the home session's writing box: one language and one expert lens (each may be
    /// off), and whether what they make is shown before it is sent.
    private var lensRow: some View {
        HStack(spacing: 8) {
            Label(model.lensKinds.name, systemImage: "camera.filters").font(Theme.hint).foregroundStyle(.secondary)
            Picker("Language", selection: Binding(get: { model.lenses.language }, set: { model.lenses.language = $0; model.onLensChoose() })) {
                Text("Language: Off").tag(model.lensKinds.off)
                Divider()
                ForEach(model.lensKinds.languages, id: \.id) { lens in Text("Language: \(lens.label)").tag(lens.id) }
            }
            .labelsHidden().fixedSize()
            Picker("Expert", selection: Binding(get: { model.lenses.expert }, set: { model.lenses.expert = $0; model.onLensChoose() })) {
                Text("Expert: Off").tag(model.lensKinds.off)
                Divider()
                ForEach(model.lensKinds.experts, id: \.id) { lens in Text("Expert: \(lens.label)").tag(lens.id) }
            }
            .labelsHidden().fixedSize()
            Toggle("Check before sending", isOn: Binding(get: { model.lensCheck }, set: { model.lensCheck = $0; model.onLensChoose() }))
                .toggleStyle(.checkbox).font(Theme.tiny).disabled(!model.lensesOn)
            Spacer(minLength: 0)
        }
        .controlSize(.small)
        .disabled(model.rewriting)
    }

    // MARK: the saved prompts

    /// The saved prompts in a row: a click puts one into the message. A session that takes
    /// no message takes no prompt either; the line under the row says why.
    private func prompts(_ session: SessionItem) -> some View {
        HStack(spacing: 6) {
            if model.prompts.isEmpty {
                Text("No saved prompts yet.").font(Theme.tiny).foregroundStyle(.secondary)
            } else {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(model.prompts, id: \.name) { prompt in
                            Button(prompt.name) { model.use(prompt); writing = true }
                                .disabled(!session.reachable || model.speaking)
                                .help(session.reachable ? prompt.text : session.note)
                                .contextMenu {
                                    Button("Edit…") { edit(prompt) }
                                    Button("Delete…", role: .destructive) { model.removing = prompt.name }
                                }
                        }
                    }
                }
            }
            Spacer(minLength: 0)
            Menu {
                Button("New prompt…") { model.editing = PromptDraft() }
                Button("Save the message as a prompt…") {
                    model.editing = PromptDraft(text: model.draft.trimmingCharacters(in: .whitespacesAndNewlines))
                }
                .disabled(model.draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                if !model.prompts.isEmpty {
                    Divider()
                    ForEach(model.prompts, id: \.name) { prompt in
                        Menu(prompt.name) {
                            Button("Edit…") { edit(prompt) }
                            Button("Delete…", role: .destructive) { model.removing = prompt.name }
                        }
                    }
                }
            } label: {
                Label("Prompts", systemImage: "text.badge.plus")
            }
            .menuStyle(.borderlessButton)
            .fixedSize()
            .help("Saved prompts: add one, change one, delete one")
        }
        .controlSize(.small)
    }

    private func edit(_ prompt: SavedPrompt) {
        model.editing = PromptDraft(was: prompt.name, name: prompt.name, text: prompt.text)
    }

    private func send(_ session: SessionItem) {
        guard session.canSend, !model.sending, !model.speaking, !model.rewriting else { return }
        let text = model.draft.trimmingCharacters(in: .whitespacesAndNewlines)
        if !text.isEmpty { model.onSend(session, text) }
    }
}

/// What the lenses made of a message, before it is sent: the words as written (folded), the
/// text to send; Send, Edit (the text into the box), Send original. Or why nothing came of
/// it, and the words as written, to send as they are.
struct LensPreviewView: View {
    @Bindable var model: SessionsModel
    let preview: LensPreview
    @State private var original = false

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Label("\(model.lensKinds.name): \(preview.lenses.tag)", systemImage: "camera.filters").font(Theme.rowTitle)
            if !preview.error.isEmpty {
                Text("\(model.lensKinds.name) couldn’t run: \(preview.error).").font(Theme.note).foregroundStyle(Theme.danger)
                    .fixedSize(horizontal: false, vertical: true)
                Text("Nothing was sent. Your message, as you wrote it:").font(Theme.tiny).foregroundStyle(.secondary)
                box(preview.original, height: 140)
                HStack {
                    Spacer()
                    Button("Cancel") { model.decide(.cancel) }.keyboardShortcut(.cancelAction)
                    Button("Send original") { model.decide(.original) }.keyboardShortcut(.defaultAction)
                }
            } else {
                DisclosureGroup(isExpanded: $original) {
                    box(preview.original, height: 110)
                } label: {
                    Text("Original").font(Theme.hint).foregroundStyle(.secondary)
                }
                Text(preview.seconds > 0 ? String(format: "To send (rewritten in %.1f s)", preview.seconds) : "To send").font(Theme.hint).foregroundStyle(.secondary)
                box(preview.last, height: 260)
                HStack {
                    Button("Cancel") { model.decide(.cancel) }.keyboardShortcut(.cancelAction)
                    Spacer()
                    Button("Send original") { model.decide(.original) }
                    Button("Edit") { model.decide(.edit) }.help("Puts the rewritten text into the box, to change it before you send it")
                    Button("Send") { model.decide(.send) }.keyboardShortcut(.defaultAction)
                }
            }
        }
        .padding(16)
        .frame(width: 540)
    }

    private func box(_ text: String, height: CGFloat) -> some View {
        ScrollView {
            Text(saidFormat(text)).font(Theme.words).textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading).padding(8)
        }
        .frame(maxHeight: height).fixedSize(horizontal: false, vertical: true)
        .background(Theme.saidByClaude, in: RoundedRectangle(cornerRadius: 6))
    }
}

/// A saved prompt, written or changed: its name and its text.
struct PromptEditor: View {
    @Bindable var model: SessionsModel

    var body: some View {
        let draft = Binding(get: { model.editing ?? PromptDraft() }, set: { model.editing = $0 })
        VStack(alignment: .leading, spacing: 10) {
            Text(draft.wrappedValue.was.isEmpty ? "New prompt" : "Edit prompt").font(Theme.rowTitle)
            TextField("Name", text: draft.name).textFieldStyle(.roundedBorder)
            TextEditor(text: draft.text)
                .font(Theme.words)
                .frame(minHeight: 140)
                .overlay(RoundedRectangle(cornerRadius: 6).stroke(.quaternary))
            Text(draft.wrappedValue.problem.isEmpty
                 ? "A click on its name in the Sessions window puts this text into the message. It is sent when you press Send."
                 : draft.wrappedValue.problem)
                .font(Theme.tiny).foregroundStyle(draft.wrappedValue.problem.isEmpty ? Color.secondary : Theme.danger)
                .fixedSize(horizontal: false, vertical: true)
            HStack {
                if !draft.wrappedValue.was.isEmpty {
                    Button("Delete…", role: .destructive) {
                        let name = draft.wrappedValue.was
                        model.editing = nil
                        model.removing = name
                    }
                }
                Spacer()
                Button("Cancel") { model.editing = nil }.keyboardShortcut(.cancelAction)
                Button("Save") { model.saveEditing() }.keyboardShortcut(.defaultAction)
            }
        }
        .padding(16)
        .frame(width: 460)
    }
}

/// The window: the running sessions, what was last said in the picked one, and a message
/// for it. It looks again every few seconds while it is open, never while it is closed.
final class SessionsWindow: NSObject, NSWindowDelegate {
    let model = SessionsModel()
    private let window: NSWindow
    private unowned let ears: Ears
    private var timer: Timer?
    /// One look at a time; the looks run off the main thread (they ask `ps` and read files).
    private var looking = false
    private let work = DispatchQueue(label: "sessions", qos: .utility)

    init(ears: Ears) {
        self.ears = ears
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 960, height: 640),
                          styleMask: [.titled, .closable, .resizable, .miniaturizable],
                          backing: .buffered, defer: true)
        super.init()
        window.title = "Claude sessions"
        window.isReleasedWhenClosed = false
        window.minSize = NSSize(width: 720, height: 420)
        window.contentViewController = NSHostingController(rootView: SessionsView(model: model))
        window.setContentSize(NSSize(width: 960, height: 640))
        window.center()
        window.delegate = self
        model.onPick = { [unowned self] in look() }
        model.terminal.onRunning = { [weak model] running in model?.terminalRunning = running }
        model.onSpeak = { [unowned self] in speak() }
        model.onSend = { [unowned self] session, text in send(session, text) }
        model.onDeliver = { [unowned self] preview, rewritten in
            guard let session = model.all.first(where: { $0.key == preview.session }) else { model.status = "Not sent: that session is no longer running."; return }
            deliver(session, rewritten ? preview.last : preview.original, lenses: rewritten ? preview.lenses : nil)
        }
        model.onLensChoose = { [unowned self] in
            if !lensChoose(choice: LensChoice(language: model.lenses.language, expert: model.lenses.expert, check: model.lensCheck)) {
                model.status = "The lenses could not be kept in the settings."
            }
        }
        model.onSavePrompt = { [unowned self] was, name, text in
            let problem = promptSave(was: was, name: name, text: text)
            if problem.isEmpty { print("SESSIONS: a prompt was saved"); model.prompts = promptsList() }
            return problem
        }
        model.onRemovePrompt = { [unowned self] name in
            if !promptRemove(name: name) { model.status = "The prompt could not be deleted." }
            model.prompts = promptsList()
        }
    }

    /// The session to pick once the list has it (opened from the Attention window).
    private var wanted: String?
    private var wantsHome = false

    /// Open the window on one session, by its key ("COMPUTER/ID").
    func show(picking key: String) {
        wanted = key
        model.pick(key)
        show()
    }

    /// The home session's conversation (or its terminal, while it is not running), as soon
    /// as the sessions are read.
    func showHome() {
        wantsHome = true
        show()
    }

    func show() {
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        model.prompts = promptsList()
        let lenses = lensChoice()
        model.lenses = LensPair(language: lenses.language, expert: lenses.expert); model.lensCheck = lenses.check
        look()
        if timer == nil {
            let every = Timer(timeInterval: 3, repeats: true) { [weak self] _ in self?.look() }
            RunLoop.main.add(every, forMode: .common)
            timer = every
        }
    }

    func windowWillClose(_ notification: Notification) {
        timer?.invalidate()
        timer = nil
        // The pick of a session to pass on to is for this time only.
        model.relayTo = nil
        stopSpeaking()
    }

    /// Read the sessions and the picked one's last messages, and show them.
    private func look() {
        guard !looking else { return }
        looking = true
        let picked = model.picked
        work.async { [weak self] in
            let local = sessionsLocal()
            let remote = sessionsRemote(now: Date().timeIntervalSince1970)
            let computers = remotePeers().filter { !$0.receiver }.map(\.name)
            let home = homeSettings()
            let lines = picked.map { sessionLines(session: $0, count: SessionsModel.shown) }
            DispatchQueue.main.async {
                guard let self else { return }
                self.looking = false
                self.model.take(home: home)
                self.model.take(local: local, remote: remote, computers: computers)
                if let wanted = self.wanted, self.model.all.contains(where: { $0.key == wanted }) { self.wanted = nil; self.model.pick(wanted) }
                if self.wantsHome {
                    self.wantsHome = false
                    if let home = self.model.homeSession { self.model.pick(home.key) } else if self.model.homeOn { self.model.pick(SessionsModel.homeTerminalKey) }
                }
                if let picked, let lines { self.model.take(lines: lines, of: picked.key) }
                // Another one was picked meanwhile (or the first one just now): look at it.
                if self.model.picked?.key != picked?.key { self.look() }
            }
        }
    }

    private func send(_ session: SessionItem, _ text: String) {
        // In the home session's conversation with a lens on: rewritten first (unless it was
        // already, Edit on a preview), then shown, or sent, as "Check before sending" says.
        if session.home, model.lensesOn, model.draftLenses == nil { rewrite(session, text); return }
        deliver(session, text, lenses: session.home ? model.draftLenses : nil)
    }

    /// Rewrite with the lenses chosen, off the main thread and away from the looks (it takes
    /// a few seconds). Nothing is lost when it fails: the preview says why and offers the
    /// words as they were written.
    private func rewrite(_ session: SessionItem, _ text: String) {
        let lenses = model.lenses
        model.rewriting = true
        model.status = "\(model.lensKinds.name) (\(lenses.tag)) are rewriting the message…"
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let made = lensRewrite(text: text, language: lenses.language, expert: lenses.expert)
            DispatchQueue.main.async {
                guard let self else { return }
                self.model.rewriting = false
                self.model.status = ""
                let preview = LensPreview(session: session.key, original: text, language: made.language, last: made.last,
                                          lenses: lenses, error: made.error, seconds: made.seconds)
                print("SESSIONS: \(self.model.lensKinds.name) rewrote a message in \(String(format: "%.1f", made.seconds)) s\(made.error.isEmpty ? "" : ", or could not: \(made.error)")")
                if made.error.isEmpty, !self.model.lensCheck { self.deliver(session, made.last, lenses: lenses) } else { self.model.lensPreview = preview }
            }
        }
    }

    /// Send it as it is; `lenses`: the ones that rewrote it, noted after it.
    private func deliver(_ session: SessionItem, _ written: String, lenses: LensPair?) {
        let text = lenses.map { lensMarked(text: written, language: $0.language, expert: $0.expert) } ?? written
        model.sending = true
        model.status = session.via.hasPrefix("remote") ? "Sending… waiting for \(session.computer) to take it." : "Sending…"
        // In the home session's conversation, for another session picked there: the home
        // session gets it, wrapped so that it passes it on word for word.
        let via = session.home ? model.relayTarget : nil
        work.async { [weak self] in
            let problem = via.map { sessionSendViaHome(home: session.id, target: $0.id, targetKey: $0.computerKey, text: text) }
                ?? sessionSend(id: session.id, computerKey: session.computerKey, text: text)
            DispatchQueue.main.async {
                guard let self else { return }
                self.model.sending = false
                if problem.isEmpty {
                    print("SESSIONS: a message was sent to \(session.title) (\(session.via))\(via == nil ? "" : ", to pass on")")
                    self.model.draft = ""
                    self.model.status = via.map { "Sent to \(session.title), to pass on to \($0.title)." } ?? "Sent to \(session.title)."
                    // Claude Code writes it into the record a moment later.
                    DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) { [weak self] in self?.look() }
                } else {
                    self.model.status = "Not sent. " + problem
                }
            }
        }
    }

    // MARK: a dictated message

    /// Start a recording whose words go into the message instead of being pasted; a second
    /// press stops it. The words are only put into the field: Send is still the user's.
    private func speak() {
        if model.speaking { ears.toggleFromMenu(); return }
        guard ears.phase == .idle, ears.capture == nil else {
            model.status = "The microphone is in use for something else right now."
            return
        }
        model.live = ""
        model.status = ""
        model.speaking = true
        ears.onAskLevel = { [weak self] level in self?.model.meter.push(level) }
        ears.onAskWords = { [weak self] text, dim in
            guard let self, self.model.speaking else { return false }
            if !dim { self.model.live = text }
            return true
        }
        ears.capture = { [weak self] text in
            guard let self else { return false }
            let heard = text.trimmingCharacters(in: .whitespacesAndNewlines)
            if !heard.isEmpty { self.model.draft = self.model.draft.isEmpty ? heard : self.model.draft + " " + heard }
            DispatchQueue.main.async { self.stopSpeaking(recordingOver: true) }
            return true
        }
        ears.toggleFromMenu()
    }

    /// The dictation is over. When the window closes while the recording still runs, the
    /// recording is ended and its words are thrown away — never pasted somewhere.
    private func stopSpeaking(recordingOver: Bool = false) {
        guard model.speaking else { return }
        model.speaking = false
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
