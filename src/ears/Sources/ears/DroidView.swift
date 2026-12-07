import AppKit
import DroidCore
import Observation
import SwiftUI

// MARK: what the droid sees
//
// While the droid follows, the phone on it can show this Mac what its camera sees: a small
// picture five times a second, with a box around the person it follows. Only while this
// window is open, only while following, and the phone's screen says so. The pictures are
// shown and forgotten: nothing is written anywhere.

@Observable final class DroidViewModel {
    /// The phone whose camera is shown; nothing when no phone is there.
    var device = ""
    var picture: NSImage?
    /// The box around the person: x, y, width, height (0 to 1, from the top left); empty: nobody.
    var person: [Float] = []
    /// "", "following", or "ended: why".
    var state = ""
    var note = ""
    @ObservationIgnored var onFollow: (Bool) -> Void = { _ in }
}

struct DroidViewView: View {
    let model: DroidViewModel

    var body: some View {
        VStack(spacing: 0) {
            ZStack {
                Color.black
                if let picture = model.picture {
                    Image(nsImage: picture).resizable().aspectRatio(contentMode: .fit)
                        .overlay { GeometryReader { area in box(in: area.size) } }
                        .accessibilityLabel(Text(model.person.isEmpty ? "What the droid sees: nobody in view" : "What the droid sees: a person in view"))
                } else {
                    Text(model.note).font(Theme.note).foregroundStyle(.white.opacity(0.7)).multilineTextAlignment(.center).padding(30)
                }
            }
            HStack(spacing: 12) {
                Circle().fill(model.state == "following" ? Theme.connected : Color.secondary.opacity(0.4)).frame(width: 8, height: 8)
                Text(line).font(Theme.note).foregroundStyle(.secondary).lineLimit(2)
                Spacer()
                if model.state == "following" { Button("Stop") { model.onFollow(false) }.keyboardShortcut(.escape, modifiers: []) }
                else { Button("Follow me") { model.onFollow(true) }.disabled(model.device.isEmpty) }
            }
            .padding(.horizontal, 14).padding(.vertical, 10)
            .background(Color(nsColor: .windowBackgroundColor))
        }
    }

    private var line: String {
        if model.device.isEmpty { return "No phone is there." }
        if model.state == "following" { return "\(model.device) is following" + (model.person.isEmpty ? " — nobody in view" : "") }
        if model.state.hasPrefix("ended: ") { return "Stopped: \(model.state.dropFirst(7))" }
        return "\(model.device) is not following"
    }

    @ViewBuilder private func box(in size: CGSize) -> some View {
        if model.person.count == 4 {
            let p = model.person.map { CGFloat($0) }
            RoundedRectangle(cornerRadius: 4).stroke(Theme.connected, lineWidth: 2)
                .frame(width: p[2] * size.width, height: p[3] * size.height)
                .position(x: (p[0] + p[2] / 2) * size.width, y: (p[1] + p[3] / 2) * size.height)
        }
    }
}

final class DroidViewWindow: NSObject, NSWindowDelegate {
    let model = DroidViewModel()
    private let window: NSWindow
    private var timer: Timer?
    private var key = ""

    override init() {
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 420, height: 640),
                          styleMask: [.titled, .closable, .resizable, .miniaturizable], backing: .buffered, defer: true)
        super.init()
        window.title = "What the droid sees"
        window.isReleasedWhenClosed = false
        window.minSize = NSSize(width: 300, height: 360)
        window.contentViewController = NSHostingController(rootView: DroidViewView(model: model))
        window.setContentSize(NSSize(width: 420, height: 640))
        window.center()
        window.delegate = self
        model.onFollow = { [unowned self] on in if !key.isEmpty { deviceFollow(key: key, on: on) } }
    }

    func show() {
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        timer?.invalidate()
        timer = Timer.scheduledTimer(withTimeInterval: 0.2, repeats: true) { [weak self] _ in self?.look() }
        look()
    }

    /// Closed: the phone is told to stop sending at once.
    func windowWillClose(_ notification: Notification) {
        timer?.invalidate(); timer = nil
        if !key.isEmpty { deviceWatch(key: key, on: false) }
        key = ""; model.picture = nil; model.person = []
    }

    /// The phone on the droid: the one whose place is "droid", else the one that follows,
    /// else the only one there.
    private func choose() -> DeviceItem? {
        let there = devicesList(now: Date().timeIntervalSince1970).filter(\.here)
        return there.first { $0.place.lowercased() == "droid" } ?? there.first { $0.status.following } ?? (there.count == 1 ? there.first : nil)
    }

    private var looked = 0
    private func look() {
        // Which phone, once a second; its picture, five times.
        looked += 1
        if key.isEmpty || looked % 5 == 0 {
            let device = choose()
            if device?.key != key {
                if !key.isEmpty { deviceWatch(key: key, on: false) }
                key = device?.key ?? ""
                model.picture = nil; model.person = []
            }
            model.device = device?.name ?? ""
            if let device {
                deviceWatch(key: device.key, on: true)
                model.state = deviceFollowState(key: device.key)
                model.note = !device.look ? "Photos from \(device.name) are switched off on this Mac (Settings › Notifications › Phones)."
                    : !device.status.camera ? "The camera is switched off on \(device.name)."
                    : model.state == "following" ? "Waiting for the picture…"
                    : "The camera is shown while the droid follows.\nPress “Follow me”, or say it to Claude."
            } else {
                model.state = ""
                model.note = "No phone with Droid Eyes is there.\nWith several, give the one on the droid the place “droid” (Settings › Notifications › Phones)."
            }
        }
        guard !key.isEmpty, let view = deviceView(key: key) else {
            if model.state != "following" { model.picture = nil; model.person = [] }
            return
        }
        model.picture = NSImage(data: Data(view.picture))
        model.person = view.person
    }
}
