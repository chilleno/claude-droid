import AppKit
import AppCore
import ClaudeSetup
import Observation
import OpenAtLogin
import SwiftUI

// MARK: Droid Link
//
// The small app for computers running Claude: it hands their questions, permissions and
// notices to the Mac where you answer (Droid Ears, "Receive from other computers"), and
// brings the answers back. A program of its own ("Droid Link.app", bundle id
// local.claude-droid.link): no dictation, no droid, no Bluetooth, no microphone or
// Accessibility — only the local network. Claude's hooks hand over to "the app on this
// computer" (link.pid) through `claude-relay`, the one program this app carries.

/// The plugin Droid Link adds to Claude Code: the relay, and only it. It takes the place
/// of the whole toolkit that Droid Link added before 0.15, droid server included.
let relayPlugin = ClaudePlugin(id: "claude-relay@claude-relay",
                               replaces: [(id: "claude-droid@claude-droid", marketplace: "claude-droid"),
                                          (id: "droid-depot@droid-depot", marketplace: "droid-depot")])

/// The two colours this window uses.
enum Look {
    static let good = Color.green
    static let bad = Color.red
}

/// A Mac with Droid Ears found on the network.
struct FoundMac: Identifiable, Equatable {
    let id: String
    let name: String
    /// "host.local:8378", once resolved.
    var address: String
}

@Observable final class LinkModel {
    var receiver: String?
    var reachable: Bool?
    var last = ""
    var found: [FoundMac] = []
    /// The Mac chosen to pair with, and the code typed for it.
    var chosen: String?
    var typedAddress = ""
    var code = ""
    var pairing = false
    var pairNote = ""
    var myName = ""
    var fingerprint = ""
    var profiles: [ProfileRow] = []
    var claudeProgram = ""
    var login = false
    /// The paired Mac may send messages to the sessions here.
    var messages = true

    @ObservationIgnored var onMessages: (Bool) -> Void = { _ in }
    @ObservationIgnored var onPair: () -> Void = {}
    @ObservationIgnored var onConnect: (String) -> Void = { _ in }
    @ObservationIgnored var onLogin: (Bool) -> Void = { _ in }
}

struct LinkView: View {
    @Bindable var model: LinkModel

    var body: some View {
        Form {
            Section {
                LabeledContent("Sending to") {
                    if let receiver = model.receiver {
                        HStack(spacing: 6) {
                            Circle().fill(model.reachable == false ? Look.bad : Look.good).frame(width: 8, height: 8)
                            Text(receiver)
                            Text(model.reachable == false ? "· not reachable now" : model.reachable == true ? "· reachable" : "")
                                .foregroundStyle(.secondary)
                        }
                    } else {
                        Text("no Mac yet — pair with one below").foregroundStyle(.secondary)
                    }
                }
                if !model.last.isEmpty {
                    Text(model.last).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            } header: { Text("Status") } footer: {
                Text("While Droid Link runs, the Claude sessions on this computer ask their questions and permissions on that Mac, and its notices play there. When that Mac cannot be reached, Claude asks here, in its own window, as usual.")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }

            Section {
                if model.found.isEmpty {
                    Text("Looking for Macs with Droid Ears on this network… On the Mac you answer on, switch on Settings › Devices › Let other computers and phones connect.")
                        .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
                Picker("Mac", selection: $model.chosen) {
                    Text("Choose…").tag(String?.none)
                    ForEach(model.found) { mac in Text(mac.name).tag(String?.some(mac.id)) }
                    Text("Type an address…").tag(String?.some("typed"))
                }
                if model.chosen == "typed" {
                    TextField("Address", text: $model.typedAddress, prompt: Text("macbook.local or 192.168.1.20"))
                }
                TextField("Code", text: $model.code, prompt: Text("the six digits that Mac shows"))
                    .font(.system(.body, design: .monospaced))
                HStack {
                    Button(model.pairing ? "Pairing…" : "Pair") { model.onPair() }
                        .disabled(model.pairing || model.chosen == nil || model.code.filter(\.isNumber).count != 6)
                    if !model.pairNote.isEmpty {
                        Text(model.pairNote).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                }
            } header: { Text("Pair with your Mac") } footer: {
                Text("On that Mac: Settings › Devices › Show a code. Pairing happens once; afterwards everything between the two is encrypted and nothing from an unpaired computer is taken. This computer is \(model.myName) (key \(model.fingerprint)).")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }

            Section {
                LabeledContent("Program") {
                    Text(model.claudeProgram.isEmpty ? "not found" : model.claudeProgram)
                        .foregroundStyle(model.claudeProgram.isEmpty ? Look.bad : Color.secondary)
                        .lineLimit(1).truncationMode(.head)
                }
                ForEach(model.profiles) { profile in
                    LabeledContent(profile.name) {
                        if profile.busy || profile.link == nil { ProgressView().controlSize(.small) }
                        else if profile.link == .installed { Text("✓ plugin connected").foregroundStyle(.secondary) }
                        else if profile.link == .missing || profile.link == .old {
                            Button(profile.link == .old ? "Update" : "Connect") { model.onConnect(profile.id) }
                        } else { Text("—").foregroundStyle(.secondary) }
                    }
                    if !profile.problem.isEmpty { Text(profile.problem).font(.callout).foregroundStyle(Look.bad) }
                }
            } header: { Text("Claude Code on this computer") } footer: {
                Text("Each profile needs the claude-relay plugin once; the sessions started afterwards hand their questions to Droid Link. An older, larger plugin is swapped for it by itself.")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }

            Section {
                Toggle("Take messages from that Mac", isOn: Binding(get: { model.messages }, set: { model.onMessages($0) }))
            } footer: {
                Text("On: a message written in that Mac's Sessions window is handed to a Claude session here, through the plugin's channel. Nothing is typed. Off: it can look at the sessions here, not write to them.")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }

            Section {
                Toggle("Open Droid Link at login", isOn: Binding(get: { model.login }, set: { model.onLogin($0) }))
            }
        }
        .formStyle(.grouped)
        .frame(minWidth: 520, minHeight: 560)
    }
}

/// The menu bar icon, the window, the forwarding, and finding Macs on the network.
final class DroidLink: NSObject, NSMenuDelegate, NetServiceBrowserDelegate, NetServiceDelegate {
    private let node = Forwarding()
    private let model = LinkModel()
    private let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    private lazy var window: NSWindow = {
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 560, height: 640),
                              styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: true)
        window.title = "Droid Link"
        window.isReleasedWhenClosed = false
        window.contentViewController = NSHostingController(rootView: LinkView(model: model))
        window.setContentSize(NSSize(width: 560, height: 640))
        window.center()
        return window
    }()
    private let browser = NetServiceBrowser()
    private var services: [NetService] = []
    private var timer: Timer?

    func start() {
        node.start()
        item.button?.image = NSImage(systemSymbolName: "dot.radiowaves.left.and.right", accessibilityDescription: "Droid Link")
        let menu = NSMenu()
        menu.delegate = self
        item.menu = menu
        model.myName = remoteComputerName()
        model.fingerprint = remoteFingerprint()
        model.login = LoginItem.on
        model.onPair = { [unowned self] in pair() }
        model.onConnect = { [unowned self] folder in connect(folder) }
        model.messages = SettingsFile(path: dataHome + "/config").get(key: "link_messages") != "off"
        model.onMessages = { [unowned self] on in
            _ = SettingsFile(path: dataHome + "/config").set(key: "link_messages", value: on ? "on" : "off")
            model.messages = on
            print("LINK: messages from the Mac \(on ? "on" : "off")")
        }
        model.onLogin = { [unowned self] on in _ = LoginItem.set(on, app: "Droid Link"); model.login = LoginItem.on }
        browser.delegate = self
        browser.searchForServices(ofType: "_claudedroid._tcp.", inDomain: "local.")
        timer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in self?.refresh() }
        refresh()
        // Not paired yet: show the window, which says what to do.
        if model.receiver == nil { show() }
        print("LINK: forwarding as \(model.myName)")
    }

    private func refresh() {
        let status = node.status()
        model.receiver = status.receiver
        model.reachable = status.reachable
        model.last = status.last
        item.button?.appearsDisabled = status.receiver == nil || status.reachable == false
    }

    func show() {
        loadClaude()
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
    }

    // The menu: what is going on, and the two things to do.
    func menuNeedsUpdate(_ menu: NSMenu) {
        refresh()
        menu.removeAllItems()
        let state = model.receiver.map { "Sending to \($0)" + (model.reachable == false ? " — not reachable" : "") } ?? "Not paired with a Mac yet"
        menu.addItem(withTitle: state, action: nil, keyEquivalent: "").isEnabled = false
        if !model.last.isEmpty { menu.addItem(withTitle: model.last, action: nil, keyEquivalent: "").isEnabled = false }
        menu.addItem(.separator())
        let open = menu.addItem(withTitle: "Droid Link…", action: #selector(openWindow), keyEquivalent: "")
        open.target = self
        menu.addItem(.separator())
        let quit = menu.addItem(withTitle: "Quit Droid Link", action: #selector(quit), keyEquivalent: "")
        quit.target = self
    }

    @objc private func openWindow() { show() }
    @objc private func quit() { node.stop(); try? FileManager.default.removeItem(atPath: dataHome + "/link.pid"); exit(0) }

    private func pair() {
        let address: String
        if model.chosen == "typed" { address = model.typedAddress.trimmingCharacters(in: .whitespaces) }
        else if let mac = model.found.first(where: { $0.id == model.chosen }), !mac.address.isEmpty { address = mac.address }
        else { model.pairNote = "That Mac's address is not known yet; wait a moment or type it."; return }
        model.pairing = true
        model.pairNote = ""
        let code = model.code
        DispatchQueue.global().async { [weak self] in
            let result = remotePair(address: address, code: code)
            DispatchQueue.main.async {
                guard let self else { return }
                self.model.pairing = false
                self.model.code = ""
                self.model.pairNote = result.ok ? "✓ Paired with \(result.text)." : "Not paired: \(result.text)"
                self.refresh()
            }
        }
    }

    // MARK: Claude Code here (the same as in Droid Ears' Settings)

    private func loadClaude() {
        let settings = SettingsFile(path: dataHome + "/config")
        let chosen = settings.get(key: "claude_program") ?? ""
        let list = ClaudeCode.profiles(added: settings.get(key: "claude_profiles"))
        model.profiles = list.map { ProfileRow(id: $0.id, name: $0.name, removable: !$0.detected, link: nil) }
        DispatchQueue.global().async { [weak self] in
            let program = ClaudeCode.program(chosen: chosen)
            DispatchQueue.main.async { self?.model.claudeProgram = program ?? "" }
            for profile in list {
                let link = ClaudeCode.look(program: program, profile: profile.id, plugin: relayPlugin)
                DispatchQueue.main.async {
                    guard let self, let index = self.model.profiles.firstIndex(where: { $0.id == profile.id }) else { return }
                    self.model.profiles[index].link = link
                    // An older, larger plugin is swapped for the relay at once: there is
                    // nothing to choose, and until then that profile's questions stay put.
                    if link == .old, !self.model.profiles[index].busy { self.connect(profile.id) }
                }
            }
        }
    }

    private func connect(_ folder: String) {
        guard let index = model.profiles.firstIndex(where: { $0.id == folder }), let plugin = ClaudeCode.bundledPlugin else { return }
        model.profiles[index].busy = true
        let chosen = SettingsFile(path: dataHome + "/config").get(key: "claude_program")
        DispatchQueue.global().async { [weak self] in
            let problem = ClaudeCode.connect(program: ClaudeCode.program(chosen: chosen), profile: folder, folder: plugin, plugin: relayPlugin)
            DispatchQueue.main.async {
                guard let self, let index = self.model.profiles.firstIndex(where: { $0.id == folder }) else { return }
                self.model.profiles[index].busy = false
                self.model.profiles[index].problem = problem
                self.model.profiles[index].link = problem.isEmpty ? .installed : .missing
            }
        }
    }

    // MARK: finding Macs (Bonjour)

    func netServiceBrowser(_ browser: NetServiceBrowser, didFind service: NetService, moreComing: Bool) {
        services.append(service)
        service.delegate = self
        service.resolve(withTimeout: 5)
        if !model.found.contains(where: { $0.id == service.name }) {
            model.found.append(FoundMac(id: service.name, name: service.name, address: ""))
        }
        // The only one there: chosen already.
        if model.chosen == nil, model.found.count == 1 { model.chosen = service.name }
    }

    func netServiceBrowser(_ browser: NetServiceBrowser, didRemove service: NetService, moreComing: Bool) {
        model.found.removeAll { $0.id == service.name }
        services.removeAll { $0 == service }
    }

    func netServiceDidResolveAddress(_ sender: NetService) {
        guard let host = sender.hostName, let index = model.found.firstIndex(where: { $0.id == sender.name }) else { return }
        let trimmed = host.hasSuffix(".") ? String(host.dropLast()) : host
        model.found[index].address = "\(trimmed):\(sender.port)"
    }
}
