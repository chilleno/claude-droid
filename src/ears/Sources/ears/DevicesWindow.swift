import AppKit
import AppCore
import Observation
import SwiftUI

// MARK: My devices
//
// Every phone paired with this Mac, in one window: the list on the left, and for the one
// picked, what its camera sees and what this Mac may use it for.
//
// The camera: a small picture five times a second from the phone's front camera. One phone
// at a time; it starts only with "See camera" in this window (Claude has no command for
// it, and picking a phone alone opens no camera), stops with "Stop", when another phone is
// picked or when the window closes, and the phone's
// screen says so the whole time, with a Stop of its own. It goes one way: a phone sends
// pictures to the Mac it paired with and can be sent none. They are shown and forgotten:
// nothing is written anywhere.

@Observable final class DevicesModel {
    var devices: [DeviceItem] = []
    /// The fingerprint of the phone picked.
    var picked: String?
    /// "See camera" was pressed for the phone picked: its camera is asked for.
    var seeing = false
    var picture: NSImage?
    /// It was stopped on the phone: asked again only by the button.
    var stopped = false
    @ObservationIgnored var onPick: (String?) -> Void = { _ in }
    @ObservationIgnored var onSee: (Bool) -> Void = { _ in }
    @ObservationIgnored var onChange: (DeviceItem) -> Void = { _ in }
    @ObservationIgnored var onForget: (DeviceItem) -> Void = { _ in }
    @ObservationIgnored var onPair: () -> Void = {}

    var device: DeviceItem? { devices.first { $0.fingerprint == picked } }
}

/// How a phone stands, in a few words.
func deviceLine(_ device: DeviceItem) -> String {
    guard device.here else { return "away" }
    var parts: [String] = []
    if device.status.battery >= 0 { parts.append("\(Int((device.status.battery * 100).rounded())) %\(device.status.charging ? ", charging" : "")") }
    if !device.status.front { parts.append("app not in front") }
    let off = [("camera", device.status.camera), ("microphone", device.status.microphone), ("messages", device.status.messages)].filter { !$0.1 }.map(\.0)
    if !off.isEmpty { parts.append("off on the phone: " + off.joined(separator: ", ")) }
    return parts.isEmpty ? "there" : parts.joined(separator: " · ")
}

/// Why a phone's camera cannot be seen, in words; nothing when it can.
func deviceCameraProblem(_ device: DeviceItem) -> String? {
    if !device.here { return "\(device.name) is away." }
    if !device.look { return "The camera of \(device.name) is switched off for this Mac.\nSwitch on “Camera” below to see it." }
    if !device.status.camera { return "The camera is switched off on \(device.name) itself." }
    if !device.status.front { return "Droid Eyes is not in front on \(device.name):\nits camera cannot be used." }
    return nil
}

struct DevicesView: View {
    @Bindable var model: DevicesModel

    var body: some View {
        HStack(spacing: 0) {
            list.frame(width: 230)
            Divider()
            if let device = model.device { DeviceDetail(model: model, device: device) }
            else {
                ContentUnavailableView(model.devices.isEmpty ? "No phone is paired yet" : "Pick a phone",
                                       systemImage: "iphone",
                                       description: Text(model.devices.isEmpty
                                           ? "Install Droid Eyes on a phone and pair it with a code from this Mac."
                                           : "Its camera opens only when you press See camera."))
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
    }

    private var list: some View {
        VStack(spacing: 0) {
            List(selection: Binding(get: { model.picked }, set: { model.onPick($0) })) {
                ForEach(model.devices, id: \.fingerprint) { device in
                    HStack(spacing: 8) {
                        Circle().fill(device.here ? Theme.connected : Color.secondary.opacity(0.4)).frame(width: 8, height: 8)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(device.name).fontWeight(.medium).lineLimit(1)
                            Text(device.place.isEmpty ? deviceLine(device) : "\(device.place) · \(deviceLine(device))")
                                .font(Theme.tiny).foregroundStyle(.secondary).lineLimit(1)
                            // Droid Eyes of another age than this Droid Ears: it may miss things.
                            if !device.versionNote.isEmpty {
                                Label(device.versionNote.hasPrefix("Droid Eyes on this phone is older") ? "Update Droid Eyes" : "Update Droid Ears", systemImage: "exclamationmark.triangle.fill")
                                    .font(Theme.tiny).foregroundStyle(Theme.needsYou).lineLimit(1)
                            }
                        }
                    }
                    .padding(.vertical, 2)
                    .tag(device.fingerprint)
                    .accessibilityElement(children: .combine)
                }
            }
            .listStyle(.sidebar)
            Divider()
            Button("Pair a phone…") { model.onPair() }.buttonStyle(.borderless).padding(10).frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

struct DeviceDetail: View {
    let model: DevicesModel
    let device: DeviceItem

    var body: some View {
        VStack(spacing: 0) {
            ZStack {
                Color.black
                if let picture = model.picture {
                    Image(nsImage: picture).resizable().aspectRatio(contentMode: .fit)
                        .accessibilityLabel(Text("What \(device.name) sees"))
                } else {
                    VStack(spacing: 14) {
                        if let problem = deviceCameraProblem(device) {
                            Text(problem).font(Theme.note).foregroundStyle(.white.opacity(0.7)).multilineTextAlignment(.center)
                        } else if model.seeing {
                            Text("Waiting for the picture…").font(Theme.note).foregroundStyle(.white.opacity(0.7))
                        } else {
                            if model.stopped { Text("Someone stopped it on \(device.name).").font(Theme.note).foregroundStyle(.white.opacity(0.7)) }
                            Button { model.onSee(true) } label: { Label("See camera", systemImage: "video").padding(.horizontal, 6) }.controlSize(.large)
                            Text("The camera is off until you ask. \(device.name) shows on its screen while it is seen.")
                                .font(Theme.tiny).foregroundStyle(.white.opacity(0.5)).multilineTextAlignment(.center)
                        }
                    }
                    .padding(30)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            HStack(spacing: 8) {
                Circle().fill(model.picture != nil ? Theme.connected : Color.secondary.opacity(0.4)).frame(width: 8, height: 8)
                Text(model.picture != nil ? "Live. \(device.name) shows on its screen that it is watched. Nothing is kept." : deviceLine(device))
                    .font(Theme.note).foregroundStyle(.secondary).lineLimit(1)
                Spacer()
                if model.seeing { Button("Stop") { model.onSee(false) } }
            }
            .padding(.horizontal, 14).padding(.vertical, 8)
            if !device.versionNote.isEmpty {
                Label(device.versionNote, systemImage: "exclamationmark.triangle.fill")
                    .font(Theme.note).foregroundStyle(Theme.needsYou)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 14).padding(.bottom, 8)
            }
            Divider()
            options.fixedSize(horizontal: false, vertical: true)
        }
    }

    /// What this Mac may use the phone for. The switches on the phone itself win over these.
    private var options: some View {
        Grid(alignment: .leading, horizontalSpacing: 14, verticalSpacing: 8) {
            GridRow {
                Text("Where it stands").foregroundStyle(.secondary)
                TextField("Place", text: Binding(get: { device.place }, set: { var d = device; d.place = $0; model.onChange(d) }), prompt: Text("kitchen, desk, droid…"))
                    .textFieldStyle(.roundedBorder).frame(width: 190).labelsHidden()
            }
            GridRow {
                Text("Use it for").foregroundStyle(.secondary).gridColumnAlignment(.trailing)
                HStack(spacing: 14) {
                    toggle("Questions", \.asks, "Claude's questions and permissions show on it and can be answered there")
                    toggle("Notices", \.notices, "it says when Claude finishes or needs you")
                    toggle("Camera", \.look, "this window, and a photo when you ask Claude to look")
                    toggle("Listening", \.listen, "say its name to it and talk to Claude")
                }
                .fixedSize()
            }
            GridRow {
                Color.clear.gridCellUnsizedAxes([.horizontal, .vertical])
                Button("Forget this phone…", role: .destructive) { model.onForget(device) }.buttonStyle(.borderless).foregroundStyle(Theme.danger)
                    .help("it can no longer connect until it is paired again")
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color(nsColor: .windowBackgroundColor))
    }

    private func toggle(_ title: String, _ path: WritableKeyPath<DeviceItem, Bool>, _ help: String) -> some View {
        Toggle(title, isOn: Binding(get: { device[keyPath: path] }, set: { var d = device; d[keyPath: path] = $0; model.onChange(d) }))
            .toggleStyle(.checkbox).fixedSize().help(help)
    }
}

final class DevicesWindow: NSObject, NSWindowDelegate {
    let model = DevicesModel()
    private let window: NSWindow
    private var timer: Timer?
    /// The phone whose camera is asked for right now.
    private var watching = ""
    private var looked = 0

    init(pair: @escaping () -> Void) {
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 760, height: 620),
                          styleMask: [.titled, .closable, .resizable, .miniaturizable], backing: .buffered, defer: true)
        super.init()
        window.title = "My devices"
        window.isReleasedWhenClosed = false
        window.minSize = NSSize(width: 640, height: 460)
        window.contentViewController = NSHostingController(rootView: DevicesView(model: model))
        window.setContentSize(NSSize(width: 760, height: 620))
        window.center()
        window.delegate = self
        model.onPair = pair
        model.onPick = { [unowned self] fingerprint in pick(fingerprint) }
        model.onSee = { [unowned self] on in
            model.stopped = false
            if on, let device = model.device, deviceCameraProblem(device) == nil { model.seeing = true; watch(device.key, name: device.name) }
            else { model.seeing = false; model.picture = nil; unwatch() }
        }
        model.onChange = { [unowned self] device in
            _ = deviceSet(fingerprint: device.fingerprint, place: device.place, asks: device.asks, notices: device.notices, look: device.look, listen: device.listen)
            if let at = model.devices.firstIndex(where: { $0.fingerprint == device.fingerprint }) { model.devices[at] = device }
        }
        model.onForget = { [unowned self] device in
            let alert = NSAlert()
            alert.messageText = "Forget \(device.name)?"
            alert.informativeText = "It can no longer connect to this Mac until it is paired again with a code."
            alert.addButton(withTitle: "Forget")
            alert.addButton(withTitle: "Cancel")
            guard alert.runModal() == .alertFirstButtonReturn else { return }
            if model.picked == device.fingerprint { pick(nil) }
            _ = remoteForget(fingerprint: device.fingerprint)
            model.devices = devicesList(now: Date().timeIntervalSince1970)
        }
    }

    func show() {
        model.devices = devicesList(now: Date().timeIntervalSince1970)
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        timer?.invalidate()
        looked = 0
        timer = Timer.scheduledTimer(withTimeInterval: 0.2, repeats: true) { [weak self] _ in self?.look() }
    }

    /// Closed: the phone is told to stop sending at once, and nothing stays picked.
    func windowWillClose(_ notification: Notification) {
        timer?.invalidate(); timer = nil
        pick(nil)
    }

    /// Another phone, or none: the one seen before is let go, and no camera is opened.
    private func pick(_ fingerprint: String?) {
        unwatch()
        model.picked = fingerprint
        model.picture = nil; model.stopped = false; model.seeing = false
    }

    private func watch(_ key: String, name: String) {
        watching = key
        deviceWatch(key: key, on: true)
        print("DEVICE: watching \(name) (See camera in My devices)")
    }

    private func unwatch() {
        guard !watching.isEmpty else { return }
        deviceWatch(key: watching, on: false)
        print("DEVICE: no longer watching")
        watching = ""
    }

    private func look() {
        // The list and how each phone stands, once a second; the picture, five times.
        looked += 1
        if looked % 5 == 1 {
            let now = devicesList(now: Date().timeIntervalSince1970)
            // Not while a place is being typed: the list would jump under the cursor.
            if now.map(\.fingerprint) != model.devices.map(\.fingerprint) || now.map(\.here) != model.devices.map(\.here)
                || now.map(\.status) != model.devices.map(\.status) || now.map(\.versionNote) != model.devices.map(\.versionNote) { model.devices = now }
            if let device = model.device {
                if !watching.isEmpty, !deviceWatched(key: watching) {
                    // No longer wanted though this window asked: stopped on the phone, or it
                    // went away. It is asked for again only with the button.
                    watching = ""
                    model.stopped = device.here; model.seeing = false; model.picture = nil
                }
                if model.seeing, deviceCameraProblem(device) != nil { model.seeing = false; model.picture = nil; unwatch() }
            } else if model.picked != nil { pick(nil) }
        }
        guard !watching.isEmpty, let view = deviceView(key: watching) else {
            // Nothing fresh for two seconds: the last picture is not left standing as if live.
            model.picture = nil
            return
        }
        model.picture = NSImage(data: Data(view.picture))
    }
}
