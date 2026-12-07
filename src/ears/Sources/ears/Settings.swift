import AppKit
import AppCore
import Foundation
import Observation
import SwiftUI

// MARK: the Settings window

/// One "wrong => right" rule as the Replacements tab edits it.
struct RuleRow: Identifiable, Equatable {
    let id: Int
    var wrong: String
    var right: String
}

/// What the Settings window shows. `SettingsWindow` fills it from the settings file and the
/// system; the view draws it and reports every change, which is saved at once.
@Observable final class SettingsModel {
    /// 0 General, 1 Dictation, 2 Droid, 3 Replacements.
    var tab = 0

    // General
    /// False when run from a terminal: no login item, no update check, no plugin button.
    var asApp = true
    var version = ""
    var login = false
    var loginProblem = ""
    var updates = true
    var feed = ""
    /// The address built into this copy of the app; used while `feed` is empty.
    var builtInFeed = ""
    var feedProblem = ""

    // Dictation
    var key = "right_option"
    var press = "hybrid"
    var wake = true
    /// The main name first, then other spellings, separated by commas.
    var names = "claudito"
    var pause = 2.5
    var quiet = "mute"
    /// False when nothing on this Mac can pause what is playing.
    var canPause = false
    var pasteElsewhere = true
    var modelName = ""

    // Droid
    var switches: [SettingSwitch] = []
    var on: [String: Bool] = [:]
    var events: [String] = []
    var muted: Set<String> = []
    /// The reactions this Mac has a sound for, and the ones switched on.
    var macEvents: [String] = []
    var macOn: Set<String> = []
    /// Translate what was said before it is pasted: off, es-en, en-es. And what the Mac says
    /// about that pair of languages.
    var translate = "off"
    var translateNote = ""
    var canTranslate = true
    /// Claude Code: its program (as shown; "" while not found), whether the user chose it,
    /// and its profiles with how each stands with the plugin.
    var claudeProgram = ""
    var claudeChosen = false
    var claudeLooking = false
    var profiles: [ProfileRow] = []
    /// Which screen the droid looks out on: notch, active or all.
    var macScreen = "notch"
    /// Other computers (Droid Link): receiving on, the open pairing code, the paired ones.
    var receiving = false
    var receiveProblem = ""
    var pairingCode = ""
    var pairingNote = ""
    var senders: [RemotePeer] = []
    /// Phones paired as devices: a screen, a voice, ears and eyes for this Mac.
    var devices: [DeviceItem] = []
    var myName = ""
    /// Where Claude's questions are answered: on (only while another app is in front),
    /// always, off.
    var macAsk = "on"
    var askHandover = "60"
    /// The Mac's own sounds: which set (beeps, system, files), how loud (0 to 100), and
    /// through which output ("" is the Mac's current one).
    var macSoundSet = "beeps"
    var macVolume = 70.0
    var macOutput = ""
    var outputs: [SoundOutput] = []
    /// How many of the user's own sound files are in the folder.
    var ownSounds = 0

    // Replacements
    var rules: [RuleRow] = []
    var rulesNote = ""
    var rulesChanged = false

    @ObservationIgnored var onSet: (String, String) -> Void = { _, _ in }
    @ObservationIgnored var onLogin: (Bool) -> Void = { _ in }
    @ObservationIgnored var onFeed: () -> Void = {}
    @ObservationIgnored var onCheckNow: () -> Void = {}
    @ObservationIgnored var onTranslate: () -> Void = {}
    @ObservationIgnored var onOpenLanguages: () -> Void = {}
    @ObservationIgnored var onChooseClaude: () -> Void = {}
    @ObservationIgnored var onDetectClaude: () -> Void = {}
    @ObservationIgnored var onConnect: (String) -> Void = { _ in }
    @ObservationIgnored var onAddProfile: () -> Void = {}
    @ObservationIgnored var onRemoveProfile: (String) -> Void = { _ in }
    @ObservationIgnored var onChangeModel: () -> Void = {}
    @ObservationIgnored var onMute: (String, Bool) -> Void = { _, _ in }
    @ObservationIgnored var onMacEvent: (String, Bool) -> Void = { _, _ in }
    @ObservationIgnored var onTryMac: (String) -> Void = { _ in }
    @ObservationIgnored var onOpenSounds: () -> Void = {}
    @ObservationIgnored var onReceiving: (Bool) -> Void = { _ in }
    @ObservationIgnored var onPairing: () -> Void = {}
    @ObservationIgnored var onSender: (RemotePeer) -> Void = { _ in }
    @ObservationIgnored var onForgetSender: (RemotePeer) -> Void = { _ in }
    @ObservationIgnored var onDevice: (DeviceItem) -> Void = { _ in }
    @ObservationIgnored var onForgetDevice: (DeviceItem) -> Void = { _ in }
    @ObservationIgnored var onDevicesLook: () -> Void = {}
    @ObservationIgnored var onSaveRules: () -> Void = {}
    @ObservationIgnored var onRevertRules: () -> Void = {}
}

/// How the key is pressed: (setting, label).
let pressModes: [(String, String)] = [
    ("hybrid", "Hold, or tap to start and tap to stop"), ("hold", "Hold while speaking"), ("toggle", "Tap to start, tap to stop"),
]

/// The settings-file words for the on / off switches, said for people.
private let switchTitles: [String: String] = [
    "droid": "This Mac has a Droid Depot droid",
    "notifications": "React when Claude finishes or needs you",
    "working": "Look around and beep while Claude is working",
    "yesno": "A reply that starts with yes or no gets its own reaction",
    "autostart": "Start the droid service when a Claude session starts",
    "voice_banner": "Show Claude's answer to a spoken instruction as a notification",
    "voice_speak": "Read Claude's answer aloud",
]

/// One Claude Code profile as the window lists it.
struct ProfileRow: Identifiable, Equatable {
    /// The folder, in full.
    let id: String
    /// "~/.claude-work"
    let name: String
    /// Added by hand, so it can be taken out again.
    let removable: Bool
    /// nil: being looked at.
    var link: ClaudeCode.Link?
    /// The plugin is being added right now.
    var busy = false
    /// What went wrong the last time.
    var problem = ""
}

struct SettingsView: View {
    @Bindable var model: SettingsModel

    /// A binding that shows a value of the model and saves a change under `key`.
    private func saved<Value>(_ path: ReferenceWritableKeyPath<SettingsModel, Value>, _ key: String,
                              _ word: @escaping (Value) -> String) -> Binding<Value> {
        Binding(get: { model[keyPath: path] }, set: { model[keyPath: path] = $0; model.onSet(key, word($0)) })
    }
    private func onOff(_ path: ReferenceWritableKeyPath<SettingsModel, Bool>, _ key: String, off: String = "off", on: String = "on") -> Binding<Bool> {
        saved(path, key) { $0 ? on : off }
    }

    private var general: some View {
        Form {
            if !model.asApp {
                Text("Opening at login and the update check belong to the Droid Ears app; this copy was started from a terminal.")
                    .font(.callout).foregroundStyle(.secondary)
            }
            if model.asApp { generalSections }
        }
        .formStyle(.grouped)
    }

    @ViewBuilder private var generalSections: some View {
            Section {
                Toggle("Open Droid Ears at login", isOn: Binding(get: { model.login }, set: { model.onLogin($0) }))
                if !model.loginProblem.isEmpty {
                    Text(model.loginProblem).font(.callout).foregroundStyle(Theme.danger).fixedSize(horizontal: false, vertical: true)
                }
            }
            Section {
                Toggle("Check for updates automatically", isOn: onOff(\.updates, "updates"))
                LabeledContent("Update address") {
                    TextField("", text: $model.feed,
                              prompt: Text(model.builtInFeed.isEmpty ? "https://…" : model.builtInFeed))
                        .onSubmit { model.onFeed() }
                        .accessibilityLabel(Text("Update address"))
                }
                Text(model.feedProblem.isEmpty
                     ? (model.feed.isEmpty && model.builtInFeed.isEmpty
                        ? "No address yet, so nothing is asked. Press Return to save an address."
                        : "Once a day a few lines of text are read from this address. Nothing is downloaded or installed by itself.")
                     : model.feedProblem)
                    .font(.callout)
                    .foregroundStyle(model.feedProblem.isEmpty ? Color.secondary : Theme.danger)
                    .fixedSize(horizontal: false, vertical: true)
                LabeledContent("This is version \(model.version)") {
                    Button("Check now…") { model.onCheckNow() }
                }
            } header: { Text("Updates") }
            Section {
                LabeledContent("Program") {
                    HStack(spacing: 8) {
                        Text(model.claudeLooking ? "looking…" : (model.claudeProgram.isEmpty ? "not found" : model.claudeProgram))
                            .foregroundStyle(model.claudeProgram.isEmpty ? Theme.danger : Color.secondary)
                            .lineLimit(1).truncationMode(.head).help(model.claudeProgram)
                        if model.claudeChosen { Button("Detect") { model.onDetectClaude() }.help("go back to the one found by looking") }
                        Button("Choose…") { model.onChooseClaude() }
                    }
                }
                ForEach(model.profiles) { profile in
                    LabeledContent(profile.name) {
                        HStack(spacing: 8) {
                            if profile.busy || profile.link == nil {
                                ProgressView().controlSize(.small)
                            } else if profile.link == .installed {
                                Text("✓ plugin connected").foregroundStyle(.secondary)
                            } else if profile.link == .missing || profile.link == .old {
                                if profile.link == .old, profile.problem.isEmpty { Text("old version").foregroundStyle(.secondary) }
                                Button(profile.problem.isEmpty ? (profile.link == .old ? "Update" : "Connect") : "Try again") { model.onConnect(profile.id) }
                                    .accessibilityLabel(Text("connect \(profile.name)"))
                            } else {
                                Text("—").foregroundStyle(.secondary)
                            }
                            if profile.removable {
                                Button { model.onRemoveProfile(profile.id) } label: { Image(systemName: "minus.circle") }
                                    .buttonStyle(.borderless).help("take this folder off the list (the plugin stays where it is)")
                                    .accessibilityLabel(Text("remove \(profile.name)"))
                            }
                        }
                    }
                    if !profile.problem.isEmpty {
                        Text(profile.problem).font(.callout).foregroundStyle(Theme.danger).fixedSize(horizontal: false, vertical: true)
                    }
                }
                LabeledContent("Another profile") {
                    Button("Add a folder…") { model.onAddProfile() }
                }
                Text("Connect adds the claude-droid plugin to that Claude Code profile, from inside this app: nothing is downloaded. Each profile needs it once; sessions opened afterwards use it. A profile is a folder Claude Code is started with (CLAUDE_CONFIG_DIR); the ones beside ~/.claude are found by themselves.")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            } header: { Text("Claude Code") }
    }

    private var dictation: some View {
        Form {
            Section {
                Picker("Push-to-talk key", selection: saved(\.key, "ears_key") { $0 }) {
                    ForEach(MenuBar.keys, id: \.0) { key in Text(key.1).tag(key.0) }
                }
                Picker("How it is pressed", selection: saved(\.press, "ears_press") { $0 }) {
                    ForEach(pressModes, id: \.0) { mode in Text(mode.1).tag(mode.0) }
                }
            } header: { Text("The key") }
            Section {
                Toggle("Start a recording when I say the name", isOn: onOff(\.wake, "ears_wake"))
                LabeledContent("Names") {
                    TextField("", text: $model.names, prompt: Text("claudito"))
                        .onSubmit { model.onSet("ears_names", model.names) }
                        .accessibilityLabel(Text("Names"))
                }
                Text("The name first, then other ways it gets heard, separated by commas. Press Return to save.")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                Picker("Silence that ends the recording", selection: saved(\.pause, "ears_pause") { String(format: "%g", $0) }) {
                    ForEach((MenuBar.pauses + [model.pause]).reduce(into: [Double]()) { if !$0.contains($1) { $0.append($1) } }.sorted(), id: \.self) { seconds in
                        Text(String(format: "%g seconds", seconds)).tag(seconds)
                    }
                }
            } header: { Text("By voice") }
            Section {
                Picker("The Mac's sound", selection: saved(\.quiet, "ears_media") { $0 }) {
                    ForEach(MenuBar.quiets.filter { $0.0 != "pause" || model.canPause || model.quiet == "pause" }, id: \.0) { quiet in
                        Text(quiet.1).tag(quiet.0)
                    }
                }
            } header: { Text("While recording") }
            Section {
                Picker("Translate before pasting", selection: Binding(
                    get: { model.translate },
                    set: { model.translate = $0; model.onSet("ears_translate", $0); model.onTranslate() })) {
                    Text("Off").tag("off")
                    Text("Spanish → English").tag("es-en")
                    Text("English → Spanish").tag("en-es")
                }
                .disabled(!model.canTranslate)
                if !model.canTranslate || model.translate != "off" {
                    HStack(alignment: .firstTextBaseline) {
                        Text(model.canTranslate ? model.translateNote : "This needs macOS 26 or later: it uses the Mac's own translator.")
                            .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                        if model.translateNote.contains("download") {
                            Spacer()
                            Button("Open Language & Region") { model.onOpenLanguages() }
                        }
                    }
                }
                Toggle("Paste into every app, not only Claude", isOn: onOff(\.pasteElsewhere, "ears_other", off: "off", on: "paste"))
                Text("Return is never pressed: you send the words yourself.")
                    .font(.callout).foregroundStyle(.secondary)
            } header: { Text("The words") }
            Section {
                LabeledContent("Speech model") {
                    HStack(spacing: 10) {
                        Text(model.modelName).foregroundStyle(.secondary)
                        Button("Change…") { model.onChangeModel() }
                    }
                }
            }
        }
        .formStyle(.grouped)
    }

    /// How to start Claude Code so that permissions show in the terminal and at the notch.
    private var channelCommand: String { "claude --dangerously-load-development-channels plugin:claude-droid@claude-droid" }

    private var notifications: some View {
        let silent = model.on["notifications"] == false
        return Form {
            Section {
                Toggle("Play a sound when no droid is connected", isOn: Binding(
                    get: { model.on["mac_sounds"] ?? true },
                    set: { model.on["mac_sounds"] = $0; model.onSet("mac_sounds", $0 ? "on" : "off") }))
                Toggle("Show a small droid at the top of the screen", isOn: Binding(
                    get: { model.on["mac_notch"] ?? true },
                    set: { model.on["mac_notch"] = $0; model.onSet("mac_notch", $0 ? "on" : "off") }))
                Picker("Answer Claude's questions and permissions there", selection: saved(\.macAsk, "mac_ask") { $0 }) {
                    Text("Always").tag("always")
                    Text("Only while another app is in front").tag("on")
                    Text("Never").tag("off")
                }
                if model.macAsk == "always" {
                    Text("Also while Claude's own window is in front: the question then shows at the top of the screen and not in Claude's window, until you answer it or press Answer in the terminal.")
                        .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
                if model.macAsk != "off" {
                    Picker("Other terminals: hand it over after", selection: saved(\.askHandover, "ask_handover") { $0 }) {
                        Text("30 seconds").tag("30")
                        Text("1 minute").tag("60")
                        Text("2 minutes").tag("120")
                        Text("5 minutes").tag("300")
                        Text("Never").tag("never")
                    }
                    VStack(alignment: .leading, spacing: 6) {
                        Text("Sessions in iTerm2 show questions and permissions in the terminal and here at once; the first answer counts, and an answer given here is typed into that session. In other terminals the question waits here until it is handed over. There, permissions can still show in both places when Claude Code is started with this plugin's channel (a preview feature of Claude Code; it warns when it starts):")
                            .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                        HStack {
                            Text(channelCommand).font(.system(.callout, design: .monospaced)).textSelection(.enabled)
                            Button("Copy") {
                                NSPasteboard.general.clearContents()
                                NSPasteboard.general.setString(channelCommand, forType: .string)
                            }
                        }
                    }
                }
                Picker("On which screen", selection: saved(\.macScreen, "mac_screen") { $0 }) {
                    Text("The MacBook's own screen").tag("notch")
                    Text("The screen I am working on").tag("active")
                    Text("Every screen").tag("all")
                }
            } header: { Text("When Claude finishes or needs you") } footer: {
                Text(silent ? "Reactions are switched off as a whole (Droid › With Claude Code), so nothing here happens."
                            : "This needs the claude-droid plugin in Claude Code (Setup…, step 6). With a droid connected, the droid makes the sound and the Mac stays quiet.")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            Section {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 150), alignment: .leading)], alignment: .leading, spacing: 8) {
                    ForEach(model.macEvents, id: \.self) { event in
                        HStack(spacing: 4) {
                            Toggle(event, isOn: Binding(get: { model.macOn.contains(event) }, set: { model.onMacEvent(event, $0) }))
                                .toggleStyle(.checkbox)
                            Button { model.onTryMac(event) } label: { Image(systemName: "play.circle") }
                                .buttonStyle(.borderless)
                                .help("hear and see this one")
                                .accessibilityLabel(Text("try \(event)"))
                        }
                    }
                }
                .disabled(silent || (model.on["mac_sounds"] == false && model.on["mac_notch"] == false))
                Text("The ticked ones are the ones this Mac reacts to. What happens while Claude works is left unticked: fun from a droid, noise from a laptop.")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            } header: { Text("Which ones") }
            Section {
                Picker("Sounds", selection: saved(\.macSoundSet, "mac_sound_set") { $0 }) {
                    Text("Droid beeps (made by this app)").tag("beeps")
                    Text("The Mac's own alert sounds").tag("system")
                    Text("My own sound files").tag("files")
                }
                if model.macSoundSet == "files" {
                    LabeledContent("Your files") {
                        HStack {
                            Text(model.ownSounds == 0 ? "none yet" : "\(model.ownSounds) found").foregroundStyle(.secondary)
                            Button("Open the folder") { model.onOpenSounds() }
                        }
                    }
                    Text("One file per reaction, named after it: done.wav, question.mp3 … (wav, aiff, m4a, mp3 or caf). A reaction without a file keeps its droid beep.")
                        .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
                LabeledContent("Volume") {
                    HStack(spacing: 8) {
                        Slider(value: saved(\.macVolume, "mac_volume") { String(Int($0)) }, in: 0...100, step: 5)
                            .frame(width: 200)
                            .accessibilityLabel(Text("Volume of the notification sounds"))
                        Text("\(Int(model.macVolume))").monospacedDigit().frame(width: 30, alignment: .trailing)
                    }
                }
                Picker("Play through", selection: saved(\.macOutput, "mac_output") { $0 }) {
                    Text("Whatever the Mac is using").tag("")
                    ForEach(model.outputs) { output in Text(output.name).tag(output.id) }
                }
            } header: { Text("Sound") } footer: {
                Text("The ▶ beside each reaction plays it with these choices.")
                    .font(.callout).foregroundStyle(.secondary)
            }
            otherComputers
            if model.receiving { phones }
        }
        .formStyle(.grouped)
        .disabled(false)
    }

    /// Phones with the Droid Eyes app: where each stands, and what this Mac shows on it and
    /// asks of it. They are paired with the same code as a computer.
    @ViewBuilder private var phones: some View {
        Section {
            if model.devices.isEmpty {
                Text("No phone is paired yet.").foregroundStyle(.secondary)
            }
            ForEach(model.devices, id: \.fingerprint) { device in
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 8) {
                        Circle().fill(device.here ? Theme.connected : Color.secondary.opacity(0.4)).frame(width: 8, height: 8)
                        Text(device.name).fontWeight(.medium)
                        Text(deviceLine(device)).font(.callout).foregroundStyle(.secondary)
                        Spacer()
                        Button { model.onForgetDevice(device) } label: { Image(systemName: "minus.circle") }
                            .buttonStyle(.borderless).help("forget this phone: it can no longer connect")
                            .accessibilityLabel(Text("forget \(device.name)"))
                    }
                    HStack(spacing: 10) {
                        TextField("Place", text: Binding(get: { device.place }, set: { var d = device; d.place = $0; model.onDevice(d) }),
                                  prompt: Text("kitchen, desk, droid…"))
                            .textFieldStyle(.roundedBorder).frame(width: 150).labelsHidden()
                        Toggle("questions", isOn: Binding(get: { device.asks }, set: { var d = device; d.asks = $0; model.onDevice(d) })).toggleStyle(.checkbox)
                        Toggle("notices", isOn: Binding(get: { device.notices }, set: { var d = device; d.notices = $0; model.onDevice(d) })).toggleStyle(.checkbox)
                        Toggle("photos", isOn: Binding(get: { device.look }, set: { var d = device; d.look = $0; model.onDevice(d) })).toggleStyle(.checkbox)
                        Toggle("listening", isOn: Binding(get: { device.listen }, set: { var d = device; d.listen = $0; model.onDevice(d) })).toggleStyle(.checkbox)
                    }
                }
            }
        } header: { Text("Phones") } footer: {
            Text("A phone with the Droid Eyes app is a screen, a voice, ears and eyes for Claude on this Mac. Pair it with a code from “Show a code…” above. A photo is taken only when asked for, and the phone shows it; the switches on the phone itself win over these.")
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
        .task {
            // Which phones are there changes by itself: look again every few seconds.
            while !Task.isCancelled {
                model.onDevicesLook()
                try? await Task.sleep(nanoseconds: 3_000_000_000)
            }
        }
    }

    private func deviceLine(_ device: DeviceItem) -> String {
        guard device.here else { return "away" }
        var parts: [String] = []
        if device.status.battery >= 0 { parts.append("\(Int((device.status.battery * 100).rounded())) %\(device.status.charging ? ", charging" : "")") }
        if !device.status.front { parts.append("app not in front") }
        let off = [("camera", device.status.camera), ("microphone", device.status.microphone), ("messages", device.status.messages)].filter { !$0.1 }.map(\.0)
        if !off.isEmpty { parts.append("off on the phone: " + off.joined(separator: ", ")) }
        return parts.isEmpty ? "there" : parts.joined(separator: " · ")
    }

    /// Questions and notices from other computers running Claude, through Droid Link.
    @ViewBuilder private var otherComputers: some View {
        Section {
            Toggle("Receive from other computers", isOn: Binding(get: { model.receiving }, set: { model.onReceiving($0) }))
            if !model.receiveProblem.isEmpty {
                Text(model.receiveProblem).font(.callout).foregroundStyle(Theme.danger)
            }
            if model.receiving {
                ForEach(model.senders, id: \.fingerprint) { peer in
                    LabeledContent(peer.name) {
                        HStack(spacing: 10) {
                            Toggle("notices", isOn: Binding(get: { peer.notices }, set: { var p = peer; p.notices = $0; model.onSender(p) }))
                                .toggleStyle(.checkbox)
                            Toggle("questions", isOn: Binding(get: { peer.asks }, set: { var p = peer; p.asks = $0; model.onSender(p) }))
                                .toggleStyle(.checkbox)
                            Button { model.onForgetSender(peer) } label: { Image(systemName: "minus.circle") }
                                .buttonStyle(.borderless).help("forget this computer: it can no longer send here")
                                .accessibilityLabel(Text("forget \(peer.name)"))
                        }
                    }
                }
                LabeledContent(model.pairingCode.isEmpty ? "Add a computer" : "Pairing code") {
                    if model.pairingCode.isEmpty {
                        Button("Show a code…") { model.onPairing() }
                    } else {
                        Text(model.pairingCode.prefix(3) + " " + model.pairingCode.suffix(3))
                            .font(.system(.title2, design: .monospaced).weight(.semibold)).textSelection(.enabled)
                    }
                }
                if !model.pairingNote.isEmpty {
                    Text(model.pairingNote).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
        } header: { Text("Other computers") } footer: {
            Text("Computers running Claude with Droid Link send their questions and notices to this Mac, \(model.myName). Each is paired once with a code; nothing from a computer that was not paired is taken, and everything between them is encrypted.")
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }

    private var droid: some View {
        Form {
            Section {
                ForEach(model.switches.filter { switchTitles[$0.key] != nil }, id: \.key) { item in
                    Toggle(switchTitles[item.key] ?? item.about, isOn: Binding(
                        get: { model.on[item.key] ?? item.defaultOn },
                        set: { model.on[item.key] = $0; model.onSet(item.key, $0 ? "on" : "off") }))
                }
            } header: { Text("With Claude Code") } footer: {
                Text("Without a droid, leave the first switch off: Droid Ears then starts nothing of the droid and does not use Bluetooth. Everything else on this page only matters with it on.")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            Section {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 150), alignment: .leading)], alignment: .leading, spacing: 8) {
                    ForEach(model.events, id: \.self) { event in
                        Toggle(event, isOn: Binding(get: { !model.muted.contains(event) }, set: { model.onMute(event, !$0) }))
                            .toggleStyle(.checkbox)
                    }
                }
                .disabled(model.on["notifications"] == false)
                Text("Untick the ones you do not want. What the droid does for each is a macro named notify- and the event, in Droid Controls.")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            } header: { Text("Reactions") }
        }
        .formStyle(.grouped)
    }

    private var replacements: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Words the speech model keeps getting wrong are put right before the text is pasted. Whole words only; capitals do not matter.")
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            ScrollView {
                VStack(spacing: 6) {
                    ForEach(model.rules) { rule in
                        HStack(spacing: 8) {
                            TextField("heard", text: Binding(
                                get: { rule.wrong },
                                set: { new in if let index = model.rules.firstIndex(where: { $0.id == rule.id }) { model.rules[index].wrong = new; model.rulesChanged = true } }))
                                .accessibilityLabel(Text("heard \(rule.id + 1)"))
                            Image(systemName: "arrow.right").foregroundStyle(.secondary)
                            TextField("written", text: Binding(
                                get: { rule.right },
                                set: { new in if let index = model.rules.firstIndex(where: { $0.id == rule.id }) { model.rules[index].right = new; model.rulesChanged = true } }))
                                .accessibilityLabel(Text("written \(rule.id + 1)"))
                            Button { model.rules.removeAll { $0.id == rule.id }; model.rulesChanged = true } label: { Image(systemName: "minus.circle") }
                                .buttonStyle(.borderless)
                                .accessibilityLabel(Text("remove \(rule.id + 1)"))
                        }
                        .textFieldStyle(.roundedBorder)
                    }
                    if model.rules.isEmpty {
                        Text("No replacements yet.").foregroundStyle(.secondary).frame(maxWidth: .infinity, minHeight: 80)
                    }
                }
                .padding(.vertical, 2)
            }
            HStack(spacing: 10) {
                Button { model.rules.append(RuleRow(id: (model.rules.map(\.id).max() ?? -1) + 1, wrong: "", right: "")); model.rulesChanged = true } label: {
                    Label("Add", systemImage: "plus")
                }
                Text(model.rulesNote).font(.callout).foregroundStyle(.secondary)
                Spacer()
                Button("Revert") { model.onRevertRules() }.disabled(!model.rulesChanged)
                Button("Save") { model.onSaveRules() }.keyboardShortcut("s").disabled(!model.rulesChanged)
            }
        }
        .padding(20)
    }

    var body: some View {
        TabView(selection: $model.tab) {
            general.tabItem { Text("General") }.tag(0)
            dictation.tabItem { Text("Dictation") }.tag(1)
            droid.tabItem { Text("Droid") }.tag(2)
            replacements.tabItem { Text("Replacements") }.tag(3)
            notifications.tabItem { Text("Notifications") }.tag(4)
        }
        .padding(.top, 10)
        .frame(minWidth: 560, minHeight: 480)
    }
}

/// The Settings window (⌘,): every setting in one place. It reads the settings file when it
/// opens and whenever the file changes, and saves each change at once — the same file the
/// menu and `droidctl config` write, so all three always agree.
final class SettingsWindow: NSObject, NSWindowDelegate {
    private unowned let ears: Ears
    private let model = SettingsModel()
    private let window: NSWindow
    private let file = SettingsFile(path: dataHome + "/config")
    /// The text fields as last read from the file: what is being typed is only replaced when
    /// the file itself changed.
    private var readNames = "", readFeed = ""

    var isVisible: Bool { window.isVisible }

    init(ears: Ears) {
        self.ears = ears
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 620, height: 560),
                          styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: true)
        super.init()
        window.title = "Droid Ears Settings"
        window.isReleasedWhenClosed = false
        window.minSize = NSSize(width: 560, height: 480)
        window.delegate = self
        window.contentViewController = NSHostingController(rootView: SettingsView(model: model))
        window.setContentSize(NSSize(width: 620, height: 560))
        window.center()

        model.onSet = { [unowned self] key, value in set(key, value) }
        model.onLogin = { [unowned self] wanted in
            model.loginProblem = LoginItem.set(wanted) ?? ""
            model.login = LoginItem.on
        }
        model.onFeed = { [unowned self] in saveFeed() }
        model.onCheckNow = { [unowned self] in ears.updates?.check(byHand: true, on: window) }
        model.onTranslate = { [unowned self] in noteTranslation() }
        model.onOpenLanguages = {
            if let url = URL(string: "x-apple.systempreferences:com.apple.Localization-Settings.extension") { NSWorkspace.shared.open(url) }
        }
        model.onChooseClaude = { [unowned self] in
            let panel = NSOpenPanel()
            panel.message = "Choose the claude program"
            panel.prompt = "Use this one"
            panel.canChooseDirectories = false
            panel.showsHiddenFiles = true
            panel.treatsFilePackagesAsDirectories = true
            panel.beginSheetModal(for: window) { [weak self] answer in
                guard let self, answer == .OK, let path = panel.url?.path else { return }
                guard FileManager.default.isExecutableFile(atPath: path) else {
                    let alert = NSAlert()
                    alert.messageText = "That is not a program"
                    alert.informativeText = "\(path) cannot be run. Choose the file named claude."
                    present(alert, on: self.window)
                    return
                }
                _ = self.file.set(key: "claude_program", value: path)
                self.loadClaude()
            }
        }
        model.onDetectClaude = { [unowned self] in
            _ = file.set(key: "claude_program", value: "")
            loadClaude()
        }
        model.onAddProfile = { [unowned self] in
            let panel = NSOpenPanel()
            panel.message = "Choose the folder that Claude Code profile is started with (its CLAUDE_CONFIG_DIR)"
            panel.prompt = "Add"
            panel.canChooseDirectories = true
            panel.canChooseFiles = false
            panel.showsHiddenFiles = true
            panel.directoryURL = URL(fileURLWithPath: NSHomeDirectory())
            panel.beginSheetModal(for: window) { [weak self] answer in
                guard let self, answer == .OK, let folder = panel.url?.path else { return }
                _ = self.file.set(key: "claude_profiles", value: ClaudeCode.added(self.file.get(key: "claude_profiles"), folder: folder, add: true))
                self.loadClaude()
            }
        }
        model.onRemoveProfile = { [unowned self] folder in
            _ = file.set(key: "claude_profiles", value: ClaudeCode.added(file.get(key: "claude_profiles"), folder: folder, add: false))
            loadClaude()
        }
        model.onConnect = { [unowned self] folder in connect(folder) }
        model.onChangeModel = { [unowned self] in ears.openSetup(step: 3) }
        model.onMute = { [unowned self] event, mute in
            let list = mutedAfter(muted: file.get(key: "muted") ?? "", event: event, mute: mute)
            _ = file.set(key: "muted", value: list)
            model.muted = Set(list.split(separator: ",").map(String.init))
        }
        model.onMacEvent = { [unowned self] event, on in
            let list = macEventsAfter(setting: file.get(key: "mac_events"), event: event, on: on)
            _ = file.set(key: "mac_events", value: list)
            model.macOn = Set(list.split(separator: ",").map(String.init))
        }
        model.onTryMac = { [unowned self] event in
            ears.macReactions.demo(event, sound: model.on["mac_sounds"] ?? true, notch: model.on["mac_notch"] ?? true)
        }
        model.onReceiving = { [unowned self] on in
            model.receiveProblem = ears.remote.set(on)
            _ = file.set(key: "remote_receive", value: on && model.receiveProblem.isEmpty ? "on" : "off")
            model.receiving = ears.remote.isOn
            if !on { model.pairingCode = ""; model.pairingNote = "" }
        }
        model.onPairing = { [unowned self] in
            model.pairingCode = ears.remote.openPairing()
            model.pairingNote = "On the other computer open Droid Link, or on a phone open Droid Eyes; choose \(remoteComputerName()) and type this code. It works once, for two minutes. This Mac's key: \(remoteFingerprint())."
            let code = model.pairingCode
            DispatchQueue.main.asyncAfter(deadline: .now() + 120) { [weak self] in
                guard let self, self.model.pairingCode == code else { return }
                self.model.pairingCode = ""; self.model.pairingNote = "The code ran out. Show a new one to pair."
            }
        }
        ears.remote.onNews = { [weak self] line in
            guard let self else { return }
            self.model.pairingCode = ""
            self.model.pairingNote = line
            self.model.senders = remotePeers().filter { !$0.receiver }
            self.model.devices = devicesList(now: Date().timeIntervalSince1970)
        }
        model.onSender = { [unowned self] peer in
            _ = remotePeerSet(fingerprint: peer.fingerprint, notices: peer.notices, asks: peer.asks)
            model.senders = remotePeers().filter { !$0.receiver }
        }
        model.onForgetSender = { [unowned self] peer in
            _ = remoteForget(fingerprint: peer.fingerprint)
            model.senders = remotePeers().filter { !$0.receiver }
        }
        model.onDevicesLook = { [unowned self] in
            let now = devicesList(now: Date().timeIntervalSince1970)
            // Not while a place is being typed: the list would jump under the cursor.
            if now.map(\.fingerprint) != model.devices.map(\.fingerprint) || now.map(\.here) != model.devices.map(\.here)
                || now.map(\.status) != model.devices.map(\.status) { model.devices = now }
        }
        model.onDevice = { [unowned self] device in
            _ = deviceSet(fingerprint: device.fingerprint, place: device.place, asks: device.asks, notices: device.notices, look: device.look, listen: device.listen)
            if let at = model.devices.firstIndex(where: { $0.fingerprint == device.fingerprint }) { model.devices[at] = device }
        }
        model.onForgetDevice = { [unowned self] device in
            _ = remoteForget(fingerprint: device.fingerprint)
            model.devices = devicesList(now: Date().timeIntervalSince1970)
        }
        model.onOpenSounds = { [unowned self] in
            try? FileManager.default.createDirectory(atPath: MacSound.folder, withIntermediateDirectories: true)
            NSWorkspace.shared.open(URL(fileURLWithPath: MacSound.folder))
            _ = self
        }
        model.onSaveRules = { [unowned self] in saveRules() }
        model.onRevertRules = { [unowned self] in loadRules() }
    }

    /// Say what the Mac can do for the chosen pair of languages.
    private func noteTranslation() {
        let pair = model.translate.split(separator: "-").map(String.init)
        guard pair.count == 2 else { model.translateNote = ""; return }
        let names = ["es": "Spanish", "en": "English"]
        let from = names[pair[0]] ?? pair[0], to = names[pair[1]] ?? pair[1]
        model.translateNote = "Asking the Mac…"
        Task { [weak self] in
            let state = await Translator.readiness(from: pair[0], to: pair[1])
            await MainActor.run {
                guard let self, self.model.translate == pair.joined(separator: "-") else { return }
                switch state {
                case .ready: self.model.translateNote = "What you say in \(from) is pasted in \(to); what you say in \(to) is pasted as it is. Done on this Mac by its own translator — nothing is sent anywhere. The history keeps the translation."
                case .toDownload: self.model.translateNote = "The Mac has to download \(from) and \(to) once, under Language & Region › Translation Languages. Until then everything is pasted as said."
                case .unsupported: self.model.translateNote = "The Mac's translator does not offer \(from) into \(to)."
                case .tooOld: self.model.translateNote = "This needs macOS 26 or later."
                }
            }
        }
    }

    /// Look for Claude Code's program and at each profile, off the main thread; the rows
    /// fill in as the answers come.
    private func loadClaude() {
        let chosen = file.get(key: "claude_program") ?? ""
        let list = ClaudeCode.profiles(added: file.get(key: "claude_profiles"))
        model.claudeChosen = !chosen.isEmpty
        model.claudeLooking = true
        model.profiles = list.map { ProfileRow(id: $0.id, name: $0.name, removable: !$0.detected, link: nil) }
        DispatchQueue.global().async { [weak self] in
            let program = ClaudeCode.program(chosen: chosen)
            DispatchQueue.main.async {
                self?.model.claudeProgram = program ?? ""
                self?.model.claudeLooking = false
            }
            for profile in list {
                let link = ClaudeCode.look(program: program, profile: profile.id)
                DispatchQueue.main.async {
                    guard let self, let index = self.model.profiles.firstIndex(where: { $0.id == profile.id }) else { return }
                    self.model.profiles[index].link = link
                }
            }
        }
    }

    private func connect(_ folder: String) {
        guard let index = model.profiles.firstIndex(where: { $0.id == folder }), !model.profiles[index].busy else { return }
        guard let plugin = ClaudeCode.bundledPlugin else {
            model.profiles[index].problem = "This build carries no plugin. Install Droid Ears from its disk image to connect from here."
            return
        }
        model.profiles[index].busy = true
        model.profiles[index].problem = ""
        let chosen = file.get(key: "claude_program")
        DispatchQueue.global().async { [weak self] in
            let problem = ClaudeCode.connect(program: ClaudeCode.program(chosen: chosen), profile: folder, plugin: plugin)
            DispatchQueue.main.async {
                guard let self, let index = self.model.profiles.firstIndex(where: { $0.id == folder }) else { return }
                self.model.profiles[index].busy = false
                self.model.profiles[index].problem = problem
                self.model.profiles[index].link = problem.isEmpty ? .installed : .missing
            }
        }
    }

    func show(tab: Int? = nil) {
        if let tab { model.tab = tab }
        load()
        if model.asApp { loadClaude() }
        if !model.rulesChanged { loadRules() }
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
    }

    /// Something else changed a setting (the menu, `droidctl config`): show it.
    func refreshIfVisible() { if window.isVisible { load() } }

    private func load() {
        let all = file.all()
        func word(_ key: String, _ standard: String) -> String {
            let value = all[key] ?? ""
            return value.isEmpty ? standard : value
        }
        model.asApp = appMode
        model.version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "?"
        model.login = LoginItem.on
        model.updates = word("updates", "on") != "off"
        model.builtInFeed = Bundle.main.object(forInfoDictionaryKey: "DroidUpdateFeed") as? String ?? ""
        let feed = all["update_feed"] ?? ""
        if feed != readFeed || model.feed.isEmpty { model.feed = feed; model.feedProblem = "" }
        readFeed = feed

        model.key = ears.keyName
        let press = word("ears_press", "hybrid")
        model.press = pressModes.contains { $0.0 == press } ? press : "hybrid"
        model.wake = ears.wake
        let names = ears.names.joined(separator: ", ")
        if names != readNames || model.names.isEmpty { model.names = names }
        readNames = names
        model.pause = ears.pause
        model.quiet = ears.quietMode
        model.canPause = !ears.mediaHelper.isEmpty
        model.pasteElsewhere = word("ears_other", "paste") != "off"
        model.canTranslate = Translator.possible
        model.translate = ["es-en", "en-es"].contains(word("ears_translate", "off")) ? word("ears_translate", "off") : "off"
        noteTranslation()
        model.modelName = ears.speechModel.name

        model.switches = settingSwitches()
        var on: [String: Bool] = [:]
        for item in model.switches { on[item.key] = word(item.key, item.defaultOn ? "on" : "off") == "on" }
        model.on = on
        model.events = reactionEvents()
        model.muted = Set((all["muted"] ?? "").split(separator: ",").map(String.init))
        model.macEvents = macSoundEvents()
        model.macOn = Set(macEventsOn(setting: all["mac_events"]))
        model.macScreen = ["active", "all"].contains(all["mac_screen"] ?? "") ? (all["mac_screen"] ?? "notch") : "notch"
        model.receiving = ears.remote.isOn
        model.senders = remotePeers().filter { !$0.receiver }
        model.devices = devicesList(now: Date().timeIntervalSince1970)
        model.myName = remoteComputerName()
        model.macAsk = ["always", "off"].contains(all["mac_ask"] ?? "") ? (all["mac_ask"] ?? "on") : "on"
        model.askHandover = ["30", "60", "120", "300", "never"].contains(all["ask_handover"] ?? "") ? (all["ask_handover"] ?? "60") : "60"
        model.macSoundSet = ["system", "files"].contains(all["mac_sound_set"] ?? "") ? (all["mac_sound_set"] ?? "beeps") : "beeps"
        model.macVolume = max(0, min(100, Double(all["mac_volume"] ?? "") ?? 70))
        model.outputs = MacSound.outputs()
        // A chosen output that is not connected right now stays the choice, shown by name.
        let chosen = all["mac_output"] ?? ""
        if !chosen.isEmpty, !model.outputs.contains(where: { $0.id == chosen }) { model.outputs.append(SoundOutput(id: chosen, name: "not connected now")) }
        model.macOutput = chosen
        model.ownSounds = (reactionEvents()).filter { MacSound.ownFile($0) != nil }.count
    }

    /// Save one setting. The ones the ears act on at once go through the ears; the rest are
    /// written to the file, where the core and `droidctl` pick them up.
    private func set(_ key: String, _ value: String) {
        switch key {
        case "ears_key":
            ears.setKey(value)
            model.key = ears.keyName     // the key stays as it was when macOS refused the new one
        case "ears_wake": ears.setWake(value == "on")
        case "ears_pause": if let seconds = Double(value) { ears.setPause(seconds) }
        case "ears_media":
            ears.setQuiet(value)
            model.quiet = ears.quietMode  // unchanged while a recording runs
        case "ears_names":
            // As droidctl writes them: commas, no spaces around.
            let names = value.split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
            _ = file.set(key: key, value: names.joined(separator: ","))
        case "droid":
            _ = file.set(key: key, value: value)
            // No droid: its service stops and lets go of Bluetooth.
            if value != "on" { ears.droid.stop() }
        default: _ = file.set(key: key, value: value)
        }
    }

    private func saveFeed() {
        let wanted = model.feed.trimmingCharacters(in: .whitespacesAndNewlines)
        if !wanted.isEmpty, updateFeedAddress(setting: wanted, builtIn: "").isEmpty {
            model.feedProblem = "An update address starts with https:// and has no spaces. Not saved."
            return
        }
        model.feedProblem = ""
        model.feed = wanted
        readFeed = wanted
        _ = file.set(key: "update_feed", value: wanted)
    }

    private func loadRules() {
        let rules = ears.core.replacementRules()
        model.rules = rules.enumerated().map { RuleRow(id: $0.offset, wrong: $0.element.wrong, right: $0.element.right) }
        model.rulesChanged = false
        model.rulesNote = rules.isEmpty ? "" : "\(rules.count) in use"
    }

    private func saveRules() {
        let count = ears.core.saveReplacementRules(rules: model.rules.map { ReplacementRule(wrong: $0.wrong, right: $0.right) })
        guard count >= 0 else { model.rulesNote = "Could not be saved."; return }
        loadRules()   // what was kept, as the file now has it
        model.rulesNote = count == 0 ? "Saved — none in use" : "Saved — \(count) in use"
    }

    func windowDidBecomeKey(_ notification: Notification) { load() }
}
