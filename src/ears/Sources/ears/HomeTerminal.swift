import AppCore
import AppKit
import SwiftTerm
import SwiftUI

// MARK: the home session's terminal, in the Sessions window

/// The home session runs in a terminal Droid Ears owns (`relay_core::terminal`): the process
/// lives in the app, and this only shows it. What the terminal wrote is read every few
/// hundredths of a second while the window is on screen, and keys typed here go to it. A
/// view that opens late, or fell behind, gets all that was kept again and starts over.
///
/// The terminal has one size for every view that shows it (this one and the phones'): the
/// fewest columns and rows among them. This view says how much room it has, and shows the
/// terminal at the size it is given, at the top left, with room to spare at the right and
/// the bottom when a phone's is smaller.
final class HomeTerminalFeed: NSObject, TerminalViewDelegate {
    let view: TerminalView
    let holder: HomeTerminalHolder
    /// Its Claude runs (false before the first read too); told on the main thread.
    var onRunning: (Bool) -> Void = { _ in }

    private var timer: Timer?
    private var generation: UInt32 = .max
    private var next: UInt64 = .max
    /// It counts as a view of the terminal now (the window is on screen).
    private var showing = false
    private var reading = false
    private var running: Bool?
    /// Shows made-up output and reads nothing (the pictures).
    private var pretending = false
    private let work = DispatchQueue(label: "home-terminal", qos: .userInitiated)
    /// The most read at once: a long screen comes in a few reads, each shown at once.
    private static let most: UInt32 = 128 * 1024

    override init() {
        view = TerminalView(frame: NSRect(x: 0, y: 0, width: 720, height: 420))
        holder = HomeTerminalHolder(view)
        super.init()
        view.terminalDelegate = self
        HomeTerminalFeed.style(view)
        holder.onRoom = { [weak self] cols, rows in
            guard let self, self.showing else { return }
            homeTerminalView(cols: UInt16(clamping: cols), rows: UInt16(clamping: rows))
        }
    }

    /// Looks like Claude Code in a dark iTerm2: its own colours on a dark background.
    static func style(_ view: TerminalView) {
        view.font = NSFont.monospacedSystemFont(ofSize: 12, weight: .regular)
        view.nativeBackgroundColor = HomeTerminalHolder.ground
        view.nativeForegroundColor = NSColor(calibratedWhite: 0.90, alpha: 1)
        view.caretColor = NSColor(calibratedWhite: 0.85, alpha: 1)
        view.optionAsMetaKey = false
    }

    /// Show `bytes` as if the terminal, at this size, had written them; nothing is read.
    func pretend(_ bytes: [UInt8], cols: Int, rows: Int) {
        pretending = true
        onRunning(true)
        show(HomeTerminalChunk(data: Data(bytes), next: 0, generation: 0, reset: true, running: true, cols: UInt16(cols), rows: UInt16(rows)))
    }

    func start() {
        guard timer == nil, !pretending else { return }
        reading(fast: true)
        // Its window came on screen again: read at once, not at the next slow look.
        occlusion = NotificationCenter.default.addObserver(forName: NSWindow.didChangeOcclusionStateNotification, object: nil, queue: .main) { [weak self] note in
            guard let self, self.timer != nil, (note.object as? NSWindow) === self.view.window, self.onScreen else { return }
            self.reading(fast: true)
        }
    }

    func stop() {
        timer?.invalidate()
        timer = nil
        if let occlusion { NotificationCenter.default.removeObserver(occlusion) }
        occlusion = nil
        hide()
    }

    private var occlusion: NSObjectProtocol?
    private var fast = false
    private var onScreen: Bool { view.window?.isVisible == true && view.window?.occlusionState.contains(.visible) == true }

    /// Read often while it is on screen; while it is not (its window closed, hidden or
    /// covered: the view stays, kept for the next time), only look twice a second whether it
    /// came back.
    private func reading(fast: Bool) {
        if timer != nil, self.fast == fast { return }
        timer?.invalidate()
        self.fast = fast
        let every = Timer(timeInterval: fast ? 0.03 : 0.5, repeats: true) { [weak self] _ in self?.tick() }
        RunLoop.main.add(every, forMode: .common)
        timer = every
    }

    private func hide() {
        guard showing else { return }
        showing = false
        homeTerminalUnview()
    }

    private func tick() {
        // Only while it is on screen: a closed window is no view, and its size no longer counts.
        guard onScreen else { hide(); reading(fast: false); return }
        reading(fast: true)
        if !showing, let room = holder.room {
            showing = true
            homeTerminalView(cols: UInt16(clamping: room.cols), rows: UInt16(clamping: room.rows))
        }
        read()
    }

    private func read() {
        guard !reading else { return }
        reading = true
        let (generation, next) = (self.generation, self.next)
        work.async { [weak self] in
            let chunk = homeTerminalRead(generation: generation, next: next, most: HomeTerminalFeed.most)
            DispatchQueue.main.async {
                guard let self else { return }
                self.reading = false
                self.show(chunk)
                // More waits: at once, not at the next tick.
                if chunk.data.count >= Int(HomeTerminalFeed.most) { self.read() }
            }
        }
    }

    private func show(_ chunk: HomeTerminalChunk) {
        if chunk.reset { view.getTerminal().resetToInitialState() }
        // The terminal's size: the view takes it (and SwiftTerm the terminal's with it).
        holder.size = chunk.cols > 0 && chunk.rows > 0 ? (Int(chunk.cols), Int(chunk.rows)) : nil
        if !chunk.data.isEmpty { view.feed(byteArray: [UInt8](chunk.data)[...]) }
        if chunk.reset { view.needsDisplay = true }
        generation = chunk.generation
        next = chunk.next
        if running != chunk.running { running = chunk.running; onRunning(chunk.running) }
    }

    // MARK: TerminalViewDelegate

    /// The view took the terminal's size: the room it has is the holder's to say.
    func sizeChanged(source: TerminalView, newCols: Int, newRows: Int) {}

    func send(source: TerminalView, data: ArraySlice<UInt8>) {
        let bytes = Data(data)
        work.async { _ = homeTerminalWrite(data: bytes) }
    }

    func setTerminalTitle(source: TerminalView, title: String) {}
    func hostCurrentDirectoryUpdate(source: TerminalView, directory: String?) {}
    func scrolled(source: TerminalView, position: Double) {}
    func bell(source: TerminalView) { NSSound.beep() }
    /// A link Claude printed: opened only when it is a web address.
    func requestOpenLink(source: TerminalView, link: String, params: [String: String]) {
        if let url = URL(string: link), ["http", "https"].contains(url.scheme?.lowercased() ?? "") { NSWorkspace.shared.open(url) }
    }
    func clipboardCopy(source: TerminalView, content: Data) {
        guard let text = String(data: content, encoding: .utf8) else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }
    func iTermContent(source: TerminalView, content: ArraySlice<UInt8>) {}
    func rangeChanged(source: TerminalView, startY: Int, endY: Int) {}
}

/// Holds SwiftTerm's view at the terminal's size, at the top left of the room there is, and
/// says how many cells that room holds. It also gives the view a plain text matrix to draw
/// with: drawn into a picture after SwiftUI's own text, its text was otherwise lost (the
/// text matrix is not part of what each view's drawing saves and restores).
final class HomeTerminalHolder: NSView {
    static let ground = NSColor(calibratedRed: 0.11, green: 0.11, blue: 0.12, alpha: 1)
    let terminal: TerminalView
    /// The room, in cells, as last said; nil before the first layout.
    private(set) var room: (cols: Int, rows: Int)?
    var onRoom: (Int, Int) -> Void = { _, _ in }
    /// The terminal's size; nil: as much as there is room for.
    var size: (cols: Int, rows: Int)? {
        didSet { if size?.cols != oldValue?.cols || size?.rows != oldValue?.rows { needsLayout = true; layoutSubtreeIfNeeded() } }
    }

    init(_ terminal: TerminalView) {
        self.terminal = terminal
        super.init(frame: terminal.frame)
        addSubview(terminal)
        // Scrolled with the trackpad, as in iTerm2; its bar would be a white strip here.
        for bar in terminal.subviews.compactMap({ $0 as? NSScroller }) { bar.isHidden = true }
    }
    required init?(coder: NSCoder) { nil }

    private var scroller: CGFloat { NSScroller.scrollerWidth(for: .regular, scrollerStyle: .legacy) }

    /// One cell, as SwiftTerm measures it for its font.
    private var cell: CGSize {
        let now = terminal.getTerminal()
        let optimal = terminal.getOptimalFrameSize()
        return CGSize(width: (optimal.width - scroller) / CGFloat(max(now.cols, 1)), height: optimal.height / CGFloat(max(now.rows, 1)))
    }

    override func layout() {
        super.layout()
        let cell = self.cell
        guard cell.width > 0, cell.height > 0 else { return }
        let fits = (cols: Int((bounds.width - scroller) / cell.width), rows: Int(bounds.height / cell.height))
        if fits.cols > 0, fits.rows > 0, room?.cols != fits.cols || room?.rows != fits.rows {
            room = fits
            onRoom(fits.cols, fits.rows)
        }
        let (cols, rows) = size ?? fits
        let wanted = NSSize(width: min(bounds.width, ceil(cell.width * CGFloat(cols)) + scroller), height: min(bounds.height, ceil(cell.height * CGFloat(rows))))
        let frame = NSRect(x: 0, y: bounds.height - wanted.height, width: wanted.width, height: wanted.height)
        if terminal.frame != frame { terminal.frame = frame }
    }

    override func draw(_ dirtyRect: NSRect) {
        HomeTerminalHolder.ground.setFill()
        bounds.intersection(dirtyRect).fill()
        NSGraphicsContext.current?.cgContext.textMatrix = .identity
    }
}

/// The terminal in SwiftUI. One feed for the app: the view is made once and kept, so that
/// what it shows stays while another session is picked.
struct HomeTerminalPane: NSViewRepresentable {
    let feed: HomeTerminalFeed

    func makeNSView(context: Context) -> HomeTerminalHolder {
        feed.start()
        return feed.holder
    }

    func updateNSView(_ view: HomeTerminalHolder, context: Context) {}

    static func dismantleNSView(_ view: HomeTerminalHolder, coordinator: ()) {
        (view.terminal.terminalDelegate as? HomeTerminalFeed)?.stop()
    }
}
