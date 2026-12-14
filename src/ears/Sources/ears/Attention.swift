import AppCore
import AppKit
import Observation
import SwiftUI

// MARK: who needs you, who works, who is done
//
// Every Claude session — this Mac's and the paired computers' — in one of three groups,
// always: needs you (a question, approval or permission waits; answered right here with the
// card the Pending window uses), working (with its subagents), and done. The core decides
// the state and its words, the same as on the phone.

extension SessionItem {
    /// As the Attention screen takes it. Another computer's says which computer.
    var attention: AttentionSession {
        AttentionSession(id: id, computerKey: computerKey, title: title, line: [computer, line].filter { !$0.isEmpty }.joined(separator: " · "),
                         status: status, agents: agents, since: since, home: home, waiting: !asks.isEmpty, asks: asks, report: report)
    }
    var state: AttentionState { attentionState(status: status, waiting: !asks.isEmpty, agents: agents) }
    /// "Needs you", "Working · 2 agents", "Done · 4 min ago".
    func words(_ now: Date) -> String { attentionWords(state: state, agents: agents, since: since, now: now.timeIntervalSince1970) }
}

extension AttentionState {
    var colour: Color { switch self { case .needsYou: Theme.needsYou; case .working: Theme.working; case .done: Theme.done } }
}

@Observable final class AttentionModel {
    var rows: [AttentionRow] = []
    /// The home session's name while it is switched on; empty: off. Its row (while it runs)
    /// is shown apart, above the groups.
    var homeLabel = ""
    var homeRow: AttentionRow? { rows.first { $0.home } }
    /// The rows of the groups: every one but the home session's.
    var regular: [AttentionRow] { rows.filter { !$0.home } }
    /// False until the first look came back.
    var loaded = false
    /// The row whose question is open, by its key.
    var opened: String?
    /// The rows whose last report is shown whole, by their key.
    var reportsOpen: Set<String> = []
    func toggleReport(_ key: String) { if reportsOpen.contains(key) { reportsOpen.remove(key) } else { reportsOpen.insert(key) } }
    /// The questions and permissions that wait, answered with the Pending window's cards.
    let pending = PendingModel()

    /// A row with nothing to answer here: its conversation, in the Sessions window.
    @ObservationIgnored var onOpenSession: (AttentionRow) -> Void = { _ in }

    var needs: Int { rows.filter { $0.state == .needsYou }.count }

    func take(_ rows: [AttentionRow]) {
        if rows != self.rows { self.rows = rows }
        loaded = true
        // The one opened was answered (or went): closed.
        if let opened, !rows.contains(where: { $0.key == opened && !$0.ask.isEmpty }) { self.opened = nil }
    }

    func click(_ row: AttentionRow) {
        if !row.ask.isEmpty, pending.items.contains(where: { $0.id == row.ask }) { opened = opened == row.key ? nil : row.key }
        else { onOpenSession(row) }
    }
}

struct AttentionView: View {
    @Bindable var model: AttentionModel

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text(!model.loaded ? "Looking…" : model.needs == 0 ? "Nothing needs you" : "\(model.needs) need\(model.needs == 1 ? "s" : "") you")
                    .font(Theme.rowTitle)
                Spacer()
                Text("this Mac and the paired computers").font(Theme.tiny).foregroundStyle(.secondary)
            }
            .padding(.horizontal, 16).padding(.vertical, 10)
            Divider()
            if let home = model.homeRow {
                VStack(alignment: .leading, spacing: 6) {
                    Label("HOME", systemImage: "house.fill").font(Theme.label).foregroundStyle(Theme.accent)
                    AttentionLine(model: model, row: home)
                }
                .padding(.horizontal, 14).padding(.top, 12)
            } else if !model.homeLabel.isEmpty {
                // Switched on, but not running: its place says so.
                Label("\(model.homeLabel) · not running", systemImage: "house").font(Theme.tiny).foregroundStyle(.secondary)
                    .padding(.horizontal, 16).padding(.top, 10)
            }
            if model.loaded, model.regular.isEmpty {
                VStack(spacing: 8) {
                    Image(systemName: "checkmark.circle").font(.system(size: 34)).foregroundStyle(.secondary)
                    Text(model.homeRow != nil ? "No other Claude session runs here or on the computers paired with this Mac." : "No Claude session runs here or on the computers paired with this Mac.")
                        .font(Theme.note).foregroundStyle(.secondary).multilineTextAlignment(.center)
                }
                .padding(30).frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ScrollView {
                    VStack(alignment: .leading, spacing: 16) {
                        ForEach([AttentionState.needsYou, .working, .done], id: \.self) { state in
                            let group = model.regular.filter { $0.state == state }
                            if !group.isEmpty {
                                VStack(alignment: .leading, spacing: 6) {
                                    HStack(spacing: 6) {
                                        Text(attentionHeading(state: state).uppercased()).font(Theme.label).foregroundStyle(state == .needsYou ? Theme.needsYou : .secondary)
                                        Text("\(group.count)").font(Theme.tiny).foregroundStyle(.secondary)
                                    }
                                    ForEach(group, id: \.key) { row in AttentionLine(model: model, row: row) }
                                }
                            }
                        }
                    }
                    .padding(14)
                }
            }
        }
        .frame(minWidth: 480, minHeight: 320)
    }
}

/// One session in its state. Needs you stands out and says what waits; a click opens that
/// card under it, or the session's conversation.
private struct AttentionLine: View {
    @Bindable var model: AttentionModel
    let row: AttentionRow

    var body: some View {
        let needs = row.state == .needsYou
        VStack(alignment: .leading, spacing: 8) {
            Button { model.click(row) } label: {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Circle().fill(row.state.colour).frame(width: 8, height: 8)
                    VStack(alignment: .leading, spacing: 2) {
                        if row.home { Label(row.title, systemImage: "house.fill").font(Theme.rowTitle).lineLimit(1) }
                        else { Text(row.title).font(Theme.rowTitle).lineLimit(1) }
                        if needs, !row.what.isEmpty { Text(row.what).font(Theme.body).lineLimit(2) }
                        Text([row.words, row.line].filter { !$0.isEmpty }.joined(separator: " · "))
                            .font(Theme.tiny).foregroundStyle(needs ? Theme.needsYou : .secondary).lineLimit(1)
                    }
                    Spacer(minLength: 8)
                    Image(systemName: needs && !row.ask.isEmpty ? (model.opened == row.key ? "chevron.up" : "chevron.down") : "chevron.right")
                        .font(Theme.tiny).foregroundStyle(.secondary)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(needs && !row.ask.isEmpty ? "Answer it here" : "Open its conversation")
            if !row.report.request.isEmpty || !row.reportWords.isEmpty {
                AttentionReport(model: model, row: row).padding(.leading, 16)
            }
            if model.opened == row.key, let item = model.pending.items.first(where: { $0.id == row.ask }) {
                PendingCard(model: model.pending, item: item)
            }
        }
        .padding(.horizontal, 12).padding(.vertical, needs ? 10 : 6)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 10).fill(needs ? Theme.needsYou.opacity(0.12) : Color.clear))
        .overlay(RoundedRectangle(cornerRadius: 10).stroke(needs ? Theme.needsYou.opacity(0.5) : Color.secondary.opacity(0.2)))
    }
}

/// Under a session's row: what it is on (the last request the home session handed it), and
/// its last report in a line with how long ago it came; a click shows the whole report.
private struct AttentionReport: View {
    @Bindable var model: AttentionModel
    let row: AttentionRow

    var body: some View {
        let open = model.reportsOpen.contains(row.key)
        let state = row.report.state
        let colour: Color = state == "blocked" || state == "needs a decision" ? Theme.needsYou : state == "done" ? Theme.done : .secondary
        VStack(alignment: .leading, spacing: 3) {
            if !row.report.request.isEmpty {
                Label { Text("On: \(row.report.request)").lineLimit(1) } icon: { Image(systemName: "arrow.turn.down.right") }
                    .font(Theme.tiny).foregroundStyle(.secondary)
            }
            if !row.reportWords.isEmpty {
                Button { model.toggleReport(row.key) } label: {
                    HStack(alignment: .firstTextBaseline, spacing: 5) {
                        Image(systemName: open ? "chevron.down" : "chevron.right").font(.system(size: 9, weight: .semibold))
                        Text(row.reportWords).font(Theme.tiny).lineLimit(open ? 3 : 1)
                        Spacer(minLength: 0)
                    }
                    .foregroundStyle(colour).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(open ? "Show only its first line" : "Show the whole report")
                if open, !row.report.text.isEmpty {
                    Text((try? AttributedString(markdown: row.report.text, options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace))) ?? AttributedString(row.report.text)).font(Theme.note).textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading).padding(8)
                        .background(RoundedRectangle(cornerRadius: 8).fill(Color.secondary.opacity(0.08)))
                }
            }
        }
    }
}

/// The window. While it is open it looks every two seconds; the sessions are read off the
/// main thread (they ask `ps`).
final class AttentionWindow: NSObject, NSWindowDelegate {
    let model = AttentionModel()
    private let window: NSWindow
    private unowned let ears: Ears
    private var timer: Timer?
    private var looking = false
    private let work = DispatchQueue(label: "attention", qos: .utility)

    init(ears: Ears) {
        self.ears = ears
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 560, height: 640),
                          styleMask: [.titled, .closable, .resizable, .miniaturizable],
                          backing: .buffered, defer: true)
        super.init()
        window.title = "Attention — Claude's sessions"
        window.isReleasedWhenClosed = false
        window.contentViewController = NSHostingController(rootView: AttentionView(model: model))
        window.setContentSize(NSSize(width: 560, height: 640))
        window.center()
        window.delegate = self
        model.pending.onAnswer = { [unowned self] item, reply in
            ears.asks.answer(item, reply)
            look()
        }
        model.onOpenSession = { [unowned self] row in ears.sessionsWindow.show(picking: row.key) }
    }

    func show() {
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        look()
        if timer == nil {
            let every = Timer(timeInterval: 2, repeats: true) { [weak self] _ in self?.look() }
            RunLoop.main.add(every, forMode: .common)
            timer = every
        }
    }

    func windowWillClose(_ notification: Notification) {
        timer?.invalidate()
        timer = nil
    }

    /// How many need the user right now, for the menu: `done` hears it once it is known.
    func count(_ done: @escaping (Int) -> Void) {
        let asks = ears.asks.waiting()
        work.async {
            let rows = Self.rows(asks)
            DispatchQueue.main.async { done(rows.filter { $0.state == .needsYou }.count) }
        }
    }

    private static func rows(_ asks: [AskItem]) -> [AttentionRow] {
        let now = Date().timeIntervalSince1970
        let sessions = sessionsLocal() + sessionsRemote(now: now)
        return attentionRows(sessions: sessions.map(\.attention), asks: asks, now: now)
    }

    private func look() {
        guard !looking else { return }
        looking = true
        let asks = ears.asks.waiting()
        if asks != model.pending.items { model.pending.items = asks }
        work.async { [weak self] in
            let rows = Self.rows(asks)
            let home = homeSettings()
            DispatchQueue.main.async {
                guard let self else { return }
                self.looking = false
                let label = home.on ? home.label : ""
                if self.model.homeLabel != label { self.model.homeLabel = label }
                self.model.take(rows)
            }
        }
    }
}
