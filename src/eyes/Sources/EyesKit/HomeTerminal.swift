import Foundation
import SwiftTerm
import SwiftUI
#if os(iOS)
import UIKit
#else
import AppKit
#endif

// MARK: the home session's terminal, on the phone

/// What the Mac's home session terminal sends while it is open here, kept for the view that
/// shows it. The Mac sends all of the screen it kept first (`reset`), then what comes; the
/// view may come a moment later than the first bytes, so they wait here until it does.
/// One terminal has one size: the Mac makes it fit every view open (the phone's and the
/// Mac's), and this view shows it at that size.
public final class TerminalSink {
    /// The view, while there is one: shows what comes (`reset`: clear first).
    var feed: ((Bool, [UInt8]) -> Void)? { didSet { if let feed { feed(true, kept) } } }
    /// Keys from the quick-keys bar, typed the way the terminal on screen types them.
    var press: ((QuickKey) -> Void)?
    /// All that came since the last start over, to show a view that comes late.
    private(set) var kept: [UInt8] = []
    /// The terminal's size on the Mac now.
    public private(set) var cols = 0
    public private(set) var rows = 0
    /// The room the view here has, in cells, while it is open; nil: closed.
    public internal(set) var open: (cols: Int, rows: Int)?
    /// Told of everything that comes (the pretend phone prints it).
    public var onBytes: (Bool, [UInt8]) -> Void = { _, _ in }

    public init() {}

    /// Show `bytes` as if the home session's terminal, at this size, had sent them (pictures).
    public func pretend(_ bytes: [UInt8], cols: Int, rows: Int) { take(reset: true, data: bytes, cols: cols, rows: rows) }

    func take(reset: Bool, data: [UInt8], cols: Int, rows: Int) {
        if reset { kept = [] }
        kept.append(contentsOf: data)
        // A screen is far less than this; what is older is not needed to draw it again.
        if kept.count > 2_000_000 { kept.removeFirst(kept.count - 1_000_000) }
        if cols > 0 { self.cols = cols; self.rows = rows }
        feed?(reset, data)
        onBytes(reset, data)
    }
}

/// The home session's terminal as Claude Code draws itself there, made up for the pictures
/// and narrow enough for a phone: its box, a question, a command it ran and its answer, the
/// prompt. `cols`: its width.
public func pretendHomeScreen(cols: Int) -> [UInt8] {
    let width = max(cols - 1, 30)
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
    var lines = boxed(["\(orange)✻\(off) Welcome to \(bold)Claude Code\(off)!", "", "  cwd: ~/.claude-droid/home"], colour: orange)
    lines += ["", "\(grey)>\(off) what is running now?", "",
              "\(green)⏺\(off) \(bold)Bash\(off)(claude-relay sessions)",
              "  \(grey)⎿  a1b2  idle  Fix the login redirect\(off)",
              "  \(grey)   c3d4  busy  Write the release notes\(off)",
              "  \(grey)   e5f6  idle  shop-api\(off)", "",
              "\(orange)⏺\(off) Three sessions run. \(bold)Fix the login\(off)",
              "  \(bold)redirect\(off) is done; the release notes are",
              "  being written; shop-api is idle. Want a",
              "  report from one of them?", ""]
    lines += boxed(["> "], colour: grey)
    lines += ["  \(grey)? for shortcuts\(off)"]
    return Array(lines.joined(separator: "\r\n").utf8)
}

/// The keys of the bar under the terminal: what Claude Code's menus and prompts need most.
public enum QuickKey: String, CaseIterable {
    case escape = "Esc", tab = "Tab", up = "↑", down = "↓", enter = "⏎", one = "1", two = "2", three = "3", interrupt = "⌃C"

    /// As a terminal sends it; the arrows as the program in it asked (`application`).
    func bytes(application: Bool) -> [UInt8] {
        switch self {
        case .escape: return [0x1b]
        case .tab: return [0x09]
        case .up: return Array((application ? "\u{1b}OA" : "\u{1b}[A").utf8)
        case .down: return Array((application ? "\u{1b}OB" : "\u{1b}[B").utf8)
        case .enter: return [0x0d]
        case .one: return Array("1".utf8)
        case .two: return Array("2".utf8)
        case .three: return Array("3".utf8)
        case .interrupt: return [0x03]
        }
    }

    var spoken: String {
        switch self {
        case .escape: return "Escape"
        case .tab: return "Tab"
        case .up: return "Up"
        case .down: return "Down"
        case .enter: return "Return"
        case .interrupt: return "Control C"
        default: return rawValue
        }
    }
}

#if os(iOS)
typealias PlatformView = UIView
typealias PlatformColor = UIColor
#else
typealias PlatformView = NSView
typealias PlatformColor = NSColor
#endif

/// The terminal's colours: Claude Code's own on a dark ground, as in a dark iTerm2.
let terminalGround = PlatformColor(red: 0.11, green: 0.11, blue: 0.12, alpha: 1)

/// Holds SwiftTerm's view at the terminal's size, at the top left of the room there is, and
/// says how many cells that room holds. (On the Mac, where the pretend phone runs, it also
/// gives the view a plain text matrix: drawn into a picture its text was otherwise lost.)
final class TerminalHolder: PlatformView {
    let terminal: TerminalView
    /// The room, in cells, as last said; nil before the first layout.
    private(set) var room: (cols: Int, rows: Int)?
    var onRoom: (Int, Int) -> Void = { _, _ in }
    /// The terminal's size; nil: as much as there is room for.
    var size: (cols: Int, rows: Int)? {
        didSet {
            guard size?.cols != oldValue?.cols || size?.rows != oldValue?.rows else { return }
            #if os(iOS)
            setNeedsLayout(); layoutIfNeeded()
            #else
            needsLayout = true; layoutSubtreeIfNeeded()
            #endif
        }
    }

    init(_ terminal: TerminalView) {
        self.terminal = terminal
        super.init(frame: terminal.frame)
        addSubview(terminal)
        #if os(iOS)
        backgroundColor = terminalGround
        #else
        for bar in terminal.subviews.compactMap({ $0 as? NSScroller }) { bar.isHidden = true }
        #endif
    }
    required init?(coder: NSCoder) { nil }

    private var bar: CGFloat {
        #if os(iOS)
        return 0
        #else
        return NSScroller.scrollerWidth(for: .regular, scrollerStyle: .legacy)
        #endif
    }

    /// One cell, as SwiftTerm measures it for its font.
    private var cell: CGSize {
        let now = terminal.getTerminal()
        let optimal = terminal.getOptimalFrameSize()
        return CGSize(width: (optimal.width - bar) / CGFloat(max(now.cols, 1)), height: optimal.height / CGFloat(max(now.rows, 1)))
    }

    private func place() {
        let cell = self.cell
        guard cell.width > 0, cell.height > 0, bounds.width > 0, bounds.height > 0 else { return }
        let fits = (cols: Int((bounds.width - bar) / cell.width), rows: Int(bounds.height / cell.height))
        if fits.cols > 0, fits.rows > 0, room?.cols != fits.cols || room?.rows != fits.rows {
            room = fits
            onRoom(fits.cols, fits.rows)
        }
        let (cols, rows) = size ?? fits
        let wanted = CGSize(width: min(bounds.width, ceil(cell.width * CGFloat(cols)) + bar), height: min(bounds.height, ceil(cell.height * CGFloat(rows))))
        #if os(iOS)
        let frame = CGRect(x: 0, y: 0, width: wanted.width, height: wanted.height)
        #else
        let frame = CGRect(x: 0, y: bounds.height - wanted.height, width: wanted.width, height: wanted.height)
        #endif
        if terminal.frame != frame { terminal.frame = frame }
    }

    #if os(iOS)
    override func layoutSubviews() { super.layoutSubviews(); place() }
    #else
    override func layout() { super.layout(); place() }
    override func draw(_ dirtyRect: NSRect) {
        terminalGround.setFill()
        bounds.intersection(dirtyRect).fill()
        NSGraphicsContext.current?.cgContext.textMatrix = .identity
    }
    #endif
}

/// Feeds a terminal view from the sink and sends what is typed in it.
final class TerminalFeed: NSObject, TerminalViewDelegate {
    let view: TerminalView
    let holder: TerminalHolder
    let model: EyesModel

    init(model: EyesModel) {
        self.model = model
        view = TerminalView(frame: CGRect(x: 0, y: 0, width: 390, height: 500))
        #if os(iOS)
        view.font = UIFont.monospacedSystemFont(ofSize: 11, weight: .regular)
        view.nativeForegroundColor = UIColor(white: 0.9, alpha: 1)
        view.caretColor = UIColor(white: 0.85, alpha: 1)
        #else
        view.font = NSFont.monospacedSystemFont(ofSize: 11, weight: .regular)
        view.nativeForegroundColor = NSColor(calibratedWhite: 0.9, alpha: 1)
        view.caretColor = NSColor(calibratedWhite: 0.85, alpha: 1)
        #endif
        view.nativeBackgroundColor = terminalGround
        view.optionAsMetaKey = false
        holder = TerminalHolder(view)
        super.init()
        view.terminalDelegate = self
        holder.onRoom = { [weak model] cols, rows in model?.openTerminal(cols: cols, rows: rows) }
        let sink = model.terminal
        sink.press = { [weak self] key in
            guard let self else { return }
            self.model.onTerminalInput(key.bytes(application: self.view.getTerminal().applicationCursor))
        }
        sink.feed = { [weak self] reset, bytes in self?.show(reset: reset, bytes) }
    }

    func show(reset: Bool, _ bytes: [UInt8]) {
        if reset { view.getTerminal().resetToInitialState() }
        let sink = model.terminal
        // The terminal's size: the view takes it (and SwiftTerm the terminal's with it).
        holder.size = sink.cols > 0 && sink.rows > 0 ? (sink.cols, sink.rows) : nil
        if !bytes.isEmpty { view.feed(byteArray: bytes[...]) }
        #if os(iOS)
        view.setNeedsDisplay()
        #else
        view.needsDisplay = true
        #endif
    }

    func close() {
        model.terminal.feed = nil
        model.terminal.press = nil
        model.closeTerminal()
    }

    /// The view took the terminal's size: the room it has is the holder's to say.
    func sizeChanged(source: TerminalView, newCols: Int, newRows: Int) {}
    func send(source: TerminalView, data: ArraySlice<UInt8>) { model.onTerminalInput(Array(data)) }
    func setTerminalTitle(source: TerminalView, title: String) {}
    func hostCurrentDirectoryUpdate(source: TerminalView, directory: String?) {}
    func scrolled(source: TerminalView, position: Double) {}
    func bell(source: TerminalView) {}
    /// Links are not followed from here: what Claude printed is read on the Mac.
    func requestOpenLink(source: TerminalView, link: String, params: [String: String]) {}
    func clipboardCopy(source: TerminalView, content: Data) {
        #if os(iOS)
        if let text = String(data: content, encoding: .utf8) { UIPasteboard.general.string = text }
        #endif
    }
    func iTermContent(source: TerminalView, content: ArraySlice<UInt8>) {}
    func rangeChanged(source: TerminalView, startY: Int, endY: Int) {}
}

#if os(iOS)
struct HomeTerminalPane: UIViewRepresentable {
    let model: EyesModel
    func makeCoordinator() -> TerminalFeed { TerminalFeed(model: model) }
    func makeUIView(context: Context) -> TerminalHolder { context.coordinator.holder }
    func updateUIView(_ view: TerminalHolder, context: Context) {}
    static func dismantleUIView(_ view: TerminalHolder, coordinator: TerminalFeed) { coordinator.close() }
}
#else
struct HomeTerminalPane: NSViewRepresentable {
    let model: EyesModel
    func makeCoordinator() -> TerminalFeed { TerminalFeed(model: model) }
    func makeNSView(context: Context) -> TerminalHolder { context.coordinator.holder }
    func updateNSView(_ view: TerminalHolder, context: Context) {}
    static func dismantleNSView(_ view: TerminalHolder, coordinator: TerminalFeed) { coordinator.close() }
}
#endif

/// The home session's terminal as the phone shows it: the terminal, a bar of the keys its
/// menus need (Esc, Tab, the arrows, Return, 1 2 3, Ctrl-C), and a note while it does not run.
struct HomeTerminalBox: View {
    let model: EyesModel
    var body: some View {
        VStack(spacing: 6) {
            ZStack(alignment: .top) {
                HomeTerminalPane(model: model)
                    .padding(4)
                    .background(Color(red: 0.11, green: 0.11, blue: 0.12), in: RoundedRectangle(cornerRadius: 10))
                    .clipShape(RoundedRectangle(cornerRadius: 10))
                if !model.terminalRunning {
                    Text("Not running right now · the Mac starts it again")
                        .font(.footnote.weight(.semibold)).padding(.horizontal, 10).padding(.vertical, 4)
                        .background(Look.card, in: Capsule()).padding(.top, 8)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(QuickKey.allCases, id: \.self) { key in
                        Button { model.terminal.press?(key) } label: {
                            Text(key.rawValue).font(.callout.weight(.semibold).monospaced())
                                .frame(minWidth: 34).padding(.horizontal, 8).padding(.vertical, 7)
                                .background(Look.card, in: RoundedRectangle(cornerRadius: 8))
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(Text(key.spoken))
                    }
                }
            }
        }
    }
}
