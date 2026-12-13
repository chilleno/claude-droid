import AppCore
import AppKit
import Observation
import SwiftUI

// MARK: everything Claude waits for, in one window
//
// The notch shows one question at a time. This window lists every question and permission
// that waits — of every session, this Mac's and the paired computers' — oldest first, and
// each can be answered right here. The asks folder is the truth: whatever is answered (here,
// at the notch, on a phone, in the terminal) is gone from it, and so from this list, the
// notch and the phones alike.

/// An answer in the making for one ask of the list.
struct PendingDraft: Equatable {
    /// Which of the ask's questions is on.
    var at = 0
    var answers: [String: String] = [:]
    var picked: Set<String> = []
    /// Typed instead of picking an option.
    var own = ""
}

@Observable final class PendingModel {
    var items: [AskItem] = [] {
        didSet { drafts = drafts.filter { id, _ in items.contains { $0.id == id } } }
    }
    var drafts: [String: PendingDraft] = [:]

    @ObservationIgnored var onAnswer: (AskItem, AskReply) -> Void = { _, _ in }

    func draft(_ id: String) -> PendingDraft { drafts[id] ?? PendingDraft() }

    /// One question of an ask has its answer: on to the next, or all of them to Claude.
    func give(_ item: AskItem, _ text: String) {
        var draft = draft(item.id)
        guard item.questions.indices.contains(draft.at) else { return }
        draft.answers[item.questions[draft.at].question] = text
        draft.picked = []; draft.own = ""
        if draft.at + 1 < item.questions.count { draft.at += 1; drafts[item.id] = draft }
        else { drafts[item.id] = nil; onAnswer(item, .answers(answers: draft.answers)) }
    }
}

struct PendingView: View {
    @Bindable var model: PendingModel

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text(model.items.isEmpty ? "Nothing waits for you" : "\(model.items.count) waiting for you")
                    .font(Theme.rowTitle)
                Spacer()
                Text("oldest first").font(Theme.tiny).foregroundStyle(.secondary)
            }
            .padding(.horizontal, 16).padding(.vertical, 10)
            Divider()
            if model.items.isEmpty {
                VStack(spacing: 8) {
                    Image(systemName: "checkmark.circle").font(.system(size: 34)).foregroundStyle(.secondary)
                    Text("Claude's questions and permissions show here, of every session, until they are answered — here, at the notch, on a phone or in the session's window.")
                        .font(Theme.note).foregroundStyle(.secondary).multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(30).frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ScrollView {
                    VStack(spacing: 12) {
                        ForEach(model.items, id: \.id) { item in PendingCard(model: model, item: item) }
                    }
                    .padding(14)
                }
            }
        }
        .frame(minWidth: 460, minHeight: 300)
    }
}

/// One question or permission, answerable in place (here and on the Attention screen).
struct PendingCard: View {
    @Bindable var model: PendingModel
    let item: AskItem

    private var draft: PendingDraft { model.draft(item.id) }
    private func change(_ edit: (inout PendingDraft) -> Void) {
        var draft = model.draft(item.id)
        edit(&draft)
        model.drafts[item.id] = draft
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .top, spacing: 10) {
                Image(systemName: item.kind == .permission ? "lock.shield" : "questionmark.bubble")
                    .font(.title2).foregroundStyle(Theme.accent).frame(width: 26)
                VStack(alignment: .leading, spacing: 2) {
                    Text(item.session.title.isEmpty ? (item.place.isEmpty ? "A session" : item.place) : item.session.title)
                        .font(Theme.rowTitle).lineLimit(1)
                    Text(item.session.line.isEmpty ? item.place : item.session.line)
                        .font(Theme.tiny).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: 8)
                Button("Answer in the window") { model.onAnswer(item, .terminal) }
                    .controlSize(.small)
                    .help("put it aside here; Claude then asks in the session's own window")
            }
            if item.kind == .permission { permission } else if item.questions.indices.contains(draft.at) { question(item.questions[draft.at]) }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 12).fill(Color(nsColor: .controlBackgroundColor)))
        .overlay(RoundedRectangle(cornerRadius: 12).stroke(Color.secondary.opacity(0.25)))
    }

    @ViewBuilder private var permission: some View {
        Text("Claude wants to use \(item.tool)").font(Theme.body)
        if !item.detail.isEmpty {
            Text(item.detail).font(Theme.code).lineLimit(6).textSelection(.enabled)
                .padding(8).frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: 8).fill(Color.secondary.opacity(0.1)))
        }
        HStack {
            Button("Allow") { model.onAnswer(item, .allow) }.buttonStyle(.borderedProminent).tint(Theme.accent)
            Button("Deny") { model.onAnswer(item, .deny) }
            Spacer()
        }
    }

    @ViewBuilder private func question(_ question: AskQuestion) -> some View {
        let counter = [item.questions.count > 1 ? "Question \(draft.at + 1) of \(item.questions.count)" : "", question.header]
            .filter { !$0.isEmpty }.joined(separator: " · ")
        if !counter.isEmpty { Text(counter.uppercased()).font(Theme.tiny).foregroundStyle(Theme.accent) }
        Text(question.question).font(Theme.words).fixedSize(horizontal: false, vertical: true)
        VStack(alignment: .leading, spacing: 6) {
            ForEach(Array(question.options.enumerated()), id: \.offset) { _, option in
                Button {
                    if question.multi {
                        change { if $0.picked.contains(option.label) { $0.picked.remove(option.label) } else { $0.picked.insert(option.label) } }
                    } else { model.give(item, option.label) }
                } label: {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        if question.multi { Image(systemName: draft.picked.contains(option.label) ? "checkmark.square.fill" : "square") }
                        VStack(alignment: .leading, spacing: 1) {
                            Text(option.label).font(Theme.rowTitle)
                            if !option.description.isEmpty {
                                Text(option.description).font(Theme.tiny).foregroundStyle(.secondary)
                                    .fixedSize(horizontal: false, vertical: true).multilineTextAlignment(.leading)
                            }
                        }
                        Spacer(minLength: 0)
                    }
                    .padding(.horizontal, 10).padding(.vertical, 6)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(RoundedRectangle(cornerRadius: 8).fill(Color.secondary.opacity(draft.picked.contains(option.label) ? 0.22 : 0.1)))
                    .contentShape(RoundedRectangle(cornerRadius: 8))
                }
                .buttonStyle(.plain)
            }
        }
        HStack(spacing: 8) {
            TextField("Something else…", text: Binding(get: { draft.own }, set: { text in change { $0.own = text } }))
                .textFieldStyle(.roundedBorder)
                .onSubmit { send(question) }
            Button(question.multi ? "Send the ticked ones" : "Send") { send(question) }
                .disabled(draft.picked.isEmpty && draft.own.trimmingCharacters(in: .whitespaces).isEmpty)
        }
    }

    /// Several choices of one question are joined with ", ", as Claude Code joins them; own
    /// words last.
    private func send(_ question: AskQuestion) {
        let typed = draft.own.trimmingCharacters(in: .whitespaces)
        var parts = question.options.map(\.label).filter { draft.picked.contains($0) }
        if !typed.isEmpty { parts.append(typed) }
        guard !parts.isEmpty else { return }
        model.give(item, parts.joined(separator: ", "))
    }
}

/// The window. While it is open it reads the asks folder every second.
final class PendingWindow: NSObject, NSWindowDelegate {
    let model = PendingModel()
    private let window: NSWindow
    private unowned let ears: Ears
    private var timer: Timer?

    init(ears: Ears) {
        self.ears = ears
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 560, height: 600),
                          styleMask: [.titled, .closable, .resizable, .miniaturizable],
                          backing: .buffered, defer: true)
        super.init()
        window.title = "Pending — Claude waits for you"
        window.isReleasedWhenClosed = false
        window.contentViewController = NSHostingController(rootView: PendingView(model: model))
        window.setContentSize(NSSize(width: 560, height: 600))
        window.center()
        window.delegate = self
        model.onAnswer = { [unowned self] item, reply in
            ears.asks.answer(item, reply)
            look()
        }
    }

    func show() {
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        look()
        if timer == nil {
            let every = Timer(timeInterval: 1, repeats: true) { [weak self] _ in self?.look() }
            RunLoop.main.add(every, forMode: .common)
            timer = every
        }
    }

    func windowWillClose(_ notification: Notification) {
        timer?.invalidate()
        timer = nil
    }

    private func look() {
        let now = ears.asks.waiting()
        if now != model.items { model.items = now }
    }
}
