import AppKit
import DroidCore
import Foundation
import Observation
import SwiftUI

// MARK: history

extension Heard {
    var date: Date { Date(timeIntervalSince1970: time) }
}

func copyToClipboard(_ text: String) {
    NSPasteboard.general.clearContents()
    NSPasteboard.general.setString(text, forType: .string)
}

/// One transcription as the list shows it.
struct HistoryRow: Identifiable, Equatable {
    /// Its place in the whole history: stable until an entry is deleted.
    let id: Int
    /// Seconds since 1970, as the history holds it.
    let time: Double
    /// The time of day.
    let when: String
    let text: String
}

/// The transcriptions of one day, newest first.
struct HistoryDay: Identifiable {
    /// "Today", "Yesterday", or the date.
    let title: String
    var rows: [HistoryRow]
    /// Its first entry: a title could come twice if the clock was ever set back.
    var id: Int { rows.first?.id ?? -1 }
}

/// What the history window shows. The history itself is kept by the core.
@Observable final class HistoryModel {
    var search = ""
    var days: [HistoryDay] = []
    /// How many transcriptions there are in all, found or not.
    var total = 0
    var status = ""
    var selected: Int?
    /// The row whose button just said "Copied ✓".
    var copied: Int?
    /// Counts up each time the search field should get the cursor.
    var searchWanted = 0

    @ObservationIgnored var onPaste: (HistoryRow) -> Void = { _ in }
    @ObservationIgnored var onDelete: (HistoryRow) -> Void = { _ in }
    /// The moment "today" is judged by; fixed for the pictures.
    @ObservationIgnored var now: () -> Date = { Date() }

    @ObservationIgnored private let history: HistoryFile
    @ObservationIgnored private let clock: DateFormatter = {
        let formatter = DateFormatter()
        formatter.dateFormat = "HH:mm"
        return formatter
    }()
    @ObservationIgnored private let day: DateFormatter = {
        let formatter = DateFormatter()
        formatter.setLocalizedDateFormatFromTemplate("EEEE d MMMM")
        return formatter
    }()
    @ObservationIgnored private let dayWithYear: DateFormatter = {
        let formatter = DateFormatter()
        formatter.setLocalizedDateFormatFromTemplate("d MMMM yyyy")
        return formatter
    }()

    init(history: HistoryFile) { self.history = history }

    var rows: [HistoryRow] { days.flatMap(\.rows) }

    private func title(_ date: Date, today: Date) -> String {
        let calendar = Calendar.current
        let apart = calendar.dateComponents([.day], from: calendar.startOfDay(for: date), to: today).day ?? 0
        if apart == 0 { return "Today" }
        if apart == 1 { return "Yesterday" }
        let sameYear = calendar.component(.year, from: date) == calendar.component(.year, from: today)
        return (sameYear ? day : dayWithYear).string(from: date)
    }

    func reload() {
        let wanted = normalize(text: search)
        let all = history.items()
        let today = Calendar.current.startOfDay(for: now())
        var found: [HistoryDay] = []
        var count = 0
        for (index, item) in all.enumerated().reversed() {   // newest first
            guard wanted.isEmpty || normalize(text: item.text).contains(wanted) else { continue }
            let row = HistoryRow(id: index, time: item.time, when: clock.string(from: item.date), text: item.text)
            let name = title(item.date, today: today)
            if found.last?.title == name { found[found.count - 1].rows.append(row) }
            else { found.append(HistoryDay(title: name, rows: [row])) }
            count += 1
        }
        days = found
        total = all.count
        if selected != nil, !rows.contains(where: { $0.id == selected }) { selected = nil }
        status = count == 0 ? "" : "\(count) of \(all.count) · double-click or Return copies · right-click for more"
    }

    func row(_ id: Int?) -> HistoryRow? { rows.first { $0.id == id } }

    func copy(_ row: HistoryRow) {
        copyToClipboard(row.text)
        status = "Copied to the clipboard"
        copied = row.id
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) { [weak self] in
            if self?.copied == row.id { self?.copied = nil }
        }
    }

    /// Cmd-C, Return or a double click: the selected row, or the newest when none is selected.
    func copySelected() {
        guard let row = row(selected) ?? rows.first else { return }
        copy(row)
    }

    /// Forget one transcription, in the file too. Says so when the file could not be written.
    func delete(_ row: HistoryRow) {
        let gone = history.remove(time: row.time, text: row.text)
        // The places of the entries after it have changed: nothing stays selected, so that
        // the next key cannot hit a neighbour.
        selected = nil
        reload()
        status = gone ? "Deleted" : "Could not delete: the history file could not be written"
    }
}

extension View {
    /// Lets the window put the cursor into the toolbar's search field (macOS 15 and later;
    /// before that the field is clicked).
    @ViewBuilder func searchCursor(_ wanted: FocusState<Bool>.Binding) -> some View {
        if #available(macOS 15.0, *) { searchFocused(wanted) } else { self }
    }
}

struct HistoryView: View {
    @Bindable var model: HistoryModel
    @FocusState private var searching: Bool

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                if model.days.isEmpty {
                    if model.total == 0 {
                        ContentUnavailableView("Nothing said yet", systemImage: "waveform",
                                               description: Text("Every dictation is kept here, so nothing you said is lost."))
                    } else {
                        ContentUnavailableView.search(text: model.search)
                    }
                } else {
                    list
                    Text(model.status)
                        .font(Theme.note)
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, 14)
                        .padding(.vertical, 10)
                }
            }
            .searchable(text: Binding(get: { model.search }, set: { model.search = $0; model.reload() }),
                        placement: .toolbar, prompt: "Search what you said")
            .searchCursor($searching)
            .onChange(of: model.searchWanted) { searching = true }
        }
        .frame(minWidth: 420, minHeight: 320)
    }

    private var list: some View {
        List(selection: $model.selected) {
            ForEach(model.days) { day in
                Section(day.title) {
                    ForEach(day.rows) { row in
                        VStack(alignment: .leading, spacing: 6) {
                            HStack {
                                Text(row.when).font(Theme.tiny).foregroundStyle(.secondary)
                                Spacer()
                                // Always there, on every entry.
                                Button(model.copied == row.id ? "Copied ✓" : "Copy") { model.copy(row) }
                                    .controlSize(.small)
                            }
                            Text(row.text)
                                .font(Theme.words)
                                .fixedSize(horizontal: false, vertical: true)
                                .frame(maxWidth: .infinity, alignment: .leading)
                        }
                        .padding(.vertical, 6)
                        .tag(row.id)
                    }
                }
            }
        }
        .listStyle(.inset)
        // Right-click selects the entry under the pointer; a double click copies it.
        .contextMenu(forSelectionType: Int.self) { ids in
            if let row = model.row(ids.first) {
                Button("Copy") { model.copy(row) }
                Button("Paste again") { model.onPaste(row) }
                Divider()
                Button("Delete…", role: .destructive) { model.onDelete(row) }
            }
        } primaryAction: { ids in
            if let row = model.row(ids.first) { model.copy(row) }
        }
        .onCopyCommand {
            model.copySelected()
            return []
        }
        .onDeleteCommand { if let row = model.row(model.selected) { model.onDelete(row) } }
        .onKeyPress(keys: [.delete, .deleteForward]) { _ in
            guard let row = model.row(model.selected) else { return .ignored }
            model.onDelete(row)
            return .handled
        }
        .onKeyPress(.return) {
            model.copySelected()
            return .handled
        }
    }
}

/// Window with all transcriptions by day, a search field in its toolbar, and one-step copying.
final class HistoryWindow {
    private let model: HistoryModel
    private let window: NSWindow

    /// `paste` puts a text into the window in front (the ears' own way: Cmd-V, never Return).
    init(history: HistoryFile, paste: @escaping (String) -> Void = { _ in }) {
        model = HistoryModel(history: history)
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 820, height: 680),
                          styleMask: [.titled, .closable, .resizable, .miniaturizable],
                          backing: .buffered, defer: true)
        window.title = "Voice history"
        window.isReleasedWhenClosed = false
        window.minSize = NSSize(width: 420, height: 320)
        let host = NSHostingController(rootView: HistoryView(model: model))
        host.sceneBridgingOptions = [.toolbars]   // the search field lives in the window's toolbar
        window.contentViewController = host
        window.setContentSize(NSSize(width: 820, height: 680))
        window.center()

        model.onPaste = { [unowned self] row in
            // Step aside so the app used before is in front again, then paste there.
            copyToClipboard(row.text)
            NSApp.hide(nil)
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self] in
                guard NSWorkspace.shared.frontmostApplication?.processIdentifier != getpid() else {
                    self?.model.status = "No other app to paste into. It is on the clipboard."
                    return
                }
                paste(row.text)
            }
        }
        model.onDelete = { [unowned self] row in
            let alert = NSAlert()
            alert.messageText = "Delete this transcription?"
            alert.informativeText = "“\(row.text.count > 140 ? row.text.prefix(140) + "…" : row.text)”\n\nIt is removed from the history file. This cannot be undone."
            alert.addButton(withTitle: "Delete")
            alert.addButton(withTitle: "Cancel")
            present(alert, on: window) { [weak self] delete in if delete { self?.model.delete(row) } }
        }
    }

    func show() {
        model.reload()
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        model.searchWanted += 1   // start in the search field
    }

    /// Call when a transcription was added while the window is open.
    func refreshIfVisible() { if window.isVisible { model.reload() } }
}
