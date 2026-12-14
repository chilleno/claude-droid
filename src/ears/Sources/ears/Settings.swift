import AppKit
import AppCore
import OpenAtLogin
import ClaudeSetup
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
    /// How many dictations the voice history keeps: "0" for all.
    var historyKeep = "0"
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
    /// Notifications on phones, through Apple: the key chosen (its file's name), its id, the
    /// team, which of Apple's services, and what became of the last one.
    var pushKeyName = ""
    var pushKeyId = ""
    var pushTeamId = ""
    var pushEnvironment = "auto"
    var pushStatus = ""
    var pushStatusAt = 0.0
    var pushSending = false
    /// The voice phones read answers in: where it is made ("kokoro", "elevenlabs", "openai",
    /// "phone"), the voice for each language from there, whether that source's key is in the
    /// Keychain, the key being typed, and what became of the download or the last try.
    var voiceSource = "kokoro"
    var voiceEn = ""
    var voiceEs = ""
    var voiceKeySaved = false
    var voiceKeyEntry = ""
    var voiceStatus = ""
    var voiceTrying = false
    /// Kokoro is on this Mac, or is being downloaded (0 to 1; negative: not now).
    var kokoroInstalled = false
    var kokoroDownload = -1.0
    /// Where Claude's questions are answered: on (only while another app is in front),
    /// always, off.
    var macAsk = "on"
    /// Seconds before a held question goes back to Claude's own window; "never" (the
    /// default): it waits until it is answered somewhere.
    var askHandover = "never"
    /// The Mac's own sounds: which set (beeps, system, files), how loud (0 to 100), and
    /// through which output ("" is the Mac's current one).
    var macSoundSet = "beeps"
    var macVolume = 70.0
    var macOutput = ""
    var outputs: [SoundOutput] = []
    /// How many of the user's own sound files are in the folder.
    var ownSounds = 0

    /// The home session: its name (also the first wake word), its folder, how it stands.
    var homeName = ""
    var homeFolder = ""
    var homeStatus = ""
    /// The home session's next reminder ("Stretch · today 17:30"); empty: none.
    var remindersNext = ""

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
    @ObservationIgnored var onOpenDevices: () -> Void = {}
    @ObservationIgnored var onPushKey: () -> Void = {}
    @ObservationIgnored var onPushTest: () -> Void = {}
    @ObservationIgnored var onVoiceSource: (String) -> Void = { _ in }
    @ObservationIgnored var onVoiceKey: () -> Void = {}
    @ObservationIgnored var onVoiceForgetKey: () -> Void = {}
    @ObservationIgnored var onVoiceDownload: () -> Void = {}
    @ObservationIgnored var onTryVoice: () -> Void = {}
    @ObservationIgnored var onHomeName: () -> Void = {}
    @ObservationIgnored var onHomeFolder: (Bool) -> Void = { _ in }
    @ObservationIgnored var onHomeFresh: () -> Void = {}
    /// Which "More options" are folded open, by tab.
    var more: Set<String> = []
    /// The sheet for words the speech model gets wrong.
    var rulesOpen = false
    @ObservationIgnored var onSaveRules: () -> Void = {}
    @ObservationIgnored var onRevertRules: () -> Void = {}
}

/// The tabs of the Settings window, by what one comes to do.
enum SettingsTab {
    static let talking = 0, claude = 1, notices = 2, devices = 3, droid = 4, app = 5
}

/// How the key is pressed: (setting, label).
let pressModes: [(String, String)] = [
    ("hybrid", "Hold, or tap to start and tap to stop"), ("hold", "Hold while speaking"), ("toggle", "Tap to start, tap to stop"),
]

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

    /// How to start Claude Code so that permissions show in the terminal and at the notch.
    private var channelCommand: String { "claude --dangerously-load-development-channels plugin:claude-relay@claude-relay" }

    /// A note under a control: one or two short lines.
    private func note(_ text: String, danger: Bool = false) -> some View {
        Text(text).font(.callout).foregroundStyle(danger ? Theme.danger : Color.secondary).fixedSize(horizontal: false, vertical: true)
    }

    /// The options few people change, folded away until asked for.
    private func more<Content: View>(_ key: String, @ViewBuilder _ content: () -> Content) -> some View {
        let inside = content()
        return DisclosureGroup("More options", isExpanded: Binding(get: { model.more.contains(key) },
                                                                    set: { if $0 { model.more.insert(key) } else { model.more.remove(key) } })) {
            inside
        }
    }

    private func switchToggle(_ key: String, _ title: String) -> some View {
        Toggle(title, isOn: Binding(
            get: { model.on[key] ?? (model.switches.first { $0.key == key }?.defaultOn ?? true) },
            set: { model.on[key] = $0; model.onSet(key, $0 ? "on" : "off") }))
    }

    // MARK: Talking — speaking instead of typing

    private var talking: some View {
        Form {
            Section {
                Picker("Key to talk", selection: saved(\.key, "ears_key") { $0 }) {
                    ForEach(MenuBar.keys, id: \.0) { key in Text(key.1).tag(key.0) }
                }
                Picker("How to press it", selection: saved(\.press, "ears_press") { $0 }) {
                    ForEach(pressModes, id: \.0) { mode in Text(mode.1).tag(mode.0) }
                }
            } header: { Text("With a key") }
            Section {
                Toggle("Start when I say the name", isOn: onOff(\.wake, "ears_wake"))
                LabeledContent("Name") {
                    TextField("", text: $model.names, prompt: Text("claudito"))
                        .onSubmit { model.onSet("ears_names", model.names) }
                        .accessibilityLabel(Text("Names"))
                }
                note("Other ways the name gets heard go after it, with commas. Return saves.")
            } header: { Text("By voice") }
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
                        note(model.canTranslate ? model.translateNote : "This needs macOS 26 or later: it uses the Mac's own translator.")
                        if model.translateNote.contains("download") {
                            Spacer()
                            Button("Open Language & Region") { model.onOpenLanguages() }
                        }
                    }
                }
                LabeledContent("Words it gets wrong") {
                    HStack(spacing: 10) {
                        Text(model.rulesNote.isEmpty ? "none" : model.rulesNote).foregroundStyle(.secondary)
                        Button("Fix words…") { model.rulesOpen = true }
                    }
                }
                Picker("Voice history keeps", selection: saved(\.historyKeep, "history_keep") { $0 }) {
                    ForEach((["0", "20", "50", "100", "500", "1000"] + [model.historyKeep]).reduce(into: [String]()) { if !$0.contains($1) { $0.append($1) } }, id: \.self) { most in
                        Text(most == "0" ? "Everything" : "The last \(most)").tag(most)
                    }
                }
                LabeledContent("Speech model") {
                    HStack(spacing: 10) {
                        Text(model.modelName).foregroundStyle(.secondary)
                        Button("Change…") { model.onChangeModel() }
                    }
                }
            } header: { Text("The words") } footer: {
                note(model.historyKeep == "0" ? "The words are pasted where your cursor is. Return is never pressed: you send them yourself."
                     : "The words are pasted where your cursor is; Return is never pressed. Older dictations than the last \(model.historyKeep) are deleted.")
            }
            Section {
                more("talking") {
                    Picker("Silence that ends a recording started by voice", selection: saved(\.pause, "ears_pause") { String(format: "%g", $0) }) {
                        ForEach((MenuBar.pauses + [model.pause]).reduce(into: [Double]()) { if !$0.contains($1) { $0.append($1) } }.sorted(), id: \.self) { seconds in
                            Text(String(format: "%g seconds", seconds)).tag(seconds)
                        }
                    }
                    Picker("Music and video while I speak", selection: saved(\.quiet, "ears_media") { $0 }) {
                        ForEach(MenuBar.quiets.filter { $0.0 != "pause" || model.canPause || model.quiet == "pause" }, id: \.0) { quiet in
                            Text(quiet.1).tag(quiet.0)
                        }
                    }
                    Toggle("Paste into every app, not only Claude", isOn: onOff(\.pasteElsewhere, "ears_other", off: "off", on: "paste"))
                    switchToggle("voice_banner", "Show Claude's answer to what I said as a notification")
                    switchToggle("voice_speak", "Read Claude's answer aloud")
                }
            }
        }
        .formStyle(.grouped)
    }

    // MARK: Claude — Claude Code, and its questions

    private var claude: some View {
        Form {
            Section {
                ForEach(model.profiles) { profile in
                    LabeledContent(profile.name) {
                        HStack(spacing: 8) {
                            if profile.busy || profile.link == nil {
                                ProgressView().controlSize(.small)
                            } else if profile.link == .installed {
                                Text("✓ connected").foregroundStyle(.secondary)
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
                    if !profile.problem.isEmpty { note(profile.problem, danger: true) }
                }
                if model.profiles.isEmpty { note(model.claudeLooking ? "Looking for Claude Code…" : "Claude Code was not found on this Mac.") }
            } header: { Text("Connect Claude Code") } footer: {
                note("Connect lets Claude's questions and notices reach this app. Once per profile; sessions opened afterwards use it.")
            }
            Section {
                Picker("Show them at the top of the screen", selection: saved(\.macAsk, "mac_ask") { $0 }) {
                    Text("Always").tag("always")
                    Text("Only while another app is in front").tag("on")
                    Text("Never").tag("off")
                }
            } header: { Text("Questions and permissions") } footer: {
                note(model.macAsk == "always" ? "Also while Claude's own window is in front. Answer there with a click or by voice."
                     : model.macAsk == "on" ? "While Claude's own window is in front, it asks there as usual."
                     : "Claude asks in its own window only.")
            }
            Section {
                switchToggle("home_session", "Keep a home session open")
                LabeledContent("Name") {
                    TextField("", text: $model.homeName, prompt: Text("Home"))
                        .onSubmit { model.onHomeName() }
                        .accessibilityLabel(Text("Home session name"))
                }
                LabeledContent("Folder") {
                    HStack(spacing: 8) {
                        Text(model.homeFolder).foregroundStyle(.secondary).lineLimit(1).truncationMode(.head).help(model.homeFolder)
                        Button("Choose…") { model.onHomeFolder(true) }
                        Button("Default") { model.onHomeFolder(false) }.help("its own folder in Droid Ears' data folder")
                    }
                }
                switchToggle("home_resume", "Keep its conversation across restarts")
                LabeledContent("Conversation") {
                    Button("Start fresh") { model.onHomeFresh() }
                        .help("end its Claude now and start it again in a new conversation (the one before is kept in its record)")
                        .disabled(!(model.on["home_session"] ?? false))
                }
                if (model.on["home_session"] ?? false), !model.homeStatus.isEmpty { note(model.homeStatus) }
                switchToggle("reminders_sound", "Reminders: sound")
                switchToggle("reminders_tell_home", "Tell Home when a reminder fires")
                if !model.remindersNext.isEmpty { note("Next reminder: " + model.remindersNext) }
            } header: { Text("Home session") } footer: {
                note("One Claude session that Droid Ears keeps running in a terminal of its own (at the top of the Sessions window, and on your phones) and that talks to the others for you: it reads them, sends them messages and reports back, here and on paired computers. What you say after its name goes to it, on the Mac and on your phones; so does a phone's Talk button unless you pick another session there. The name is the first wake word. Edits and commands it wants to run itself are asked of you first. Changing the folder starts it anew there. When Droid Ears quits or is updated, the home session takes its conversation up again at the next start, unless that is switched off. It keeps your tasks and notes in tasks.md and notes.md in its folder, and sets reminders and alarms (“remind me in 20 minutes to stretch”): they ring at the notch and on your phones, with Done and Snooze; an alarm stays until you answer it.")
            }
            Section {
                more("claude") {
                    LabeledContent("Claude program") {
                        HStack(spacing: 8) {
                            Text(model.claudeLooking ? "looking…" : (model.claudeProgram.isEmpty ? "not found" : model.claudeProgram))
                                .foregroundStyle(model.claudeProgram.isEmpty ? Theme.danger : Color.secondary)
                                .lineLimit(1).truncationMode(.head).help(model.claudeProgram)
                            if model.claudeChosen { Button("Detect") { model.onDetectClaude() }.help("go back to the one found by looking") }
                            Button("Choose…") { model.onChooseClaude() }
                        }
                    }
                    LabeledContent("Another profile") { Button("Add a folder…") { model.onAddProfile() } }
                    note("A profile is a folder Claude Code is started with (CLAUDE_CONFIG_DIR). The ones beside ~/.claude are found by themselves.")
                    Picker("On which screen", selection: saved(\.macScreen, "mac_screen") { $0 }) {
                        Text("The MacBook's own screen").tag("notch")
                        Text("The screen I am working on").tag("active")
                        Text("Every screen").tag("all")
                    }
                    if model.macAsk != "off" {
                        Picker("Hand a question back to Claude's window after", selection: saved(\.askHandover, "ask_handover") { $0 }) {
                            Text("Never (wait for an answer)").tag("never")
                            Text("30 seconds").tag("30")
                            Text("1 minute").tag("60")
                            Text("2 minutes").tag("120")
                            Text("5 minutes").tag("300")
                        }
                        note("A question waits until you answer it somewhere — at the notch, on a phone, in Pending, or in Claude's window — and is then gone from all of them. In iTerm2 it also shows in the terminal at once. In other terminals permissions show in both places when Claude Code is started like this (a preview feature; it warns when it starts):")
                        HStack {
                            Text(channelCommand).font(.system(.callout, design: .monospaced)).textSelection(.enabled)
                            Button("Copy") {
                                NSPasteboard.general.clearContents()
                                NSPasteboard.general.setString(channelCommand, forType: .string)
                            }
                        }
                    }
                }
            }
        }
        .formStyle(.grouped)
    }

    // MARK: Notices — hearing and seeing when Claude finishes or needs you

    private var notices: some View {
        let silent = model.on["notifications"] == false
        return Form {
            Section {
                Toggle("Play a sound", isOn: Binding(
                    get: { model.on["mac_sounds"] ?? true },
                    set: { model.on["mac_sounds"] = $0; model.onSet("mac_sounds", $0 ? "on" : "off") }))
                Toggle("Show a small droid at the top of the screen", isOn: Binding(
                    get: { model.on["mac_notch"] ?? true },
                    set: { model.on["mac_notch"] = $0; model.onSet("mac_notch", $0 ? "on" : "off") }))
            } header: { Text("When Claude finishes or needs you") } footer: {
                note(silent ? "Notices are switched off as a whole (More options below), so nothing here happens."
                            : "With a droid connected, the droid makes the sound and the Mac stays quiet.")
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
            } header: { Text("For which moments") } footer: {
                note("▶ plays one. What happens while Claude works is left unticked: fun from a droid, noise from a laptop.")
            }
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
                    note("One file per moment, named after it: done.wav, question.mp3 … (wav, aiff, m4a, mp3 or caf). A moment without a file keeps its droid beep.")
                }
                LabeledContent("Volume") {
                    HStack(spacing: 8) {
                        Slider(value: saved(\.macVolume, "mac_volume") { String(Int($0)) }, in: 0...100, step: 5)
                            .frame(width: 200)
                            .accessibilityLabel(Text("Volume of the notification sounds"))
                        Text("\(Int(model.macVolume))").monospacedDigit().frame(width: 30, alignment: .trailing)
                    }
                }
            } header: { Text("Sound") }
            Section {
                more("notices") {
                    Picker("Play through", selection: saved(\.macOutput, "mac_output") { $0 }) {
                        Text("Whatever the Mac is using").tag("")
                        ForEach(model.outputs) { output in Text(output.name).tag(output.id) }
                    }
                    switchToggle("notifications", "Notices as a whole (off: no sound, no small droid, no droid reaction)")
                    switchToggle("yesno", "A reply that starts with yes or no gets its own sound")
                }
            }
        }
        .formStyle(.grouped)
    }

    // MARK: Devices — other computers and phones

    private var devices: some View {
        Form {
            Section {
                Toggle("Let other computers and phones connect to this Mac", isOn: Binding(get: { model.receiving }, set: { model.onReceiving($0) }))
                if !model.receiveProblem.isEmpty { note(model.receiveProblem, danger: true) }
                if model.receiving {
                    LabeledContent(model.pairingCode.isEmpty ? "Add a computer or a phone" : "Pairing code") {
                        if model.pairingCode.isEmpty {
                            Button("Show a code…") { model.onPairing() }
                        } else {
                            Text(model.pairingCode.prefix(3) + " " + model.pairingCode.suffix(3))
                                .font(.system(.title2, design: .monospaced).weight(.semibold)).textSelection(.enabled)
                        }
                    }
                    if !model.pairingNote.isEmpty { note(model.pairingNote) }
                }
            } footer: {
                note("Each one is paired once with a code. Nothing from a device that was not paired is taken, everything between them is encrypted, and it stays on your own network.")
            }
            if model.receiving {
                Section {
                    if model.senders.isEmpty { Text("No computer is paired yet").foregroundStyle(.secondary) }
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
                } header: { Text("Computers") } footer: {
                    note("A computer running Claude with the Droid Link app sends its questions and notices to this Mac, \(model.myName), and gets the answers back.")
                }
                Section {
                    LabeledContent(model.devices.isEmpty ? "No phone is paired yet" : model.devices.count == 1 ? "1 phone is paired" : "\(model.devices.count) phones are paired") {
                        Button("My devices…") { model.onOpenDevices() }
                    }
                    more("devices") { phoneVoice; notifications }
                } header: { Text("Phones") } footer: {
                    note("A phone with the Droid Eyes app is a screen, a voice, ears and eyes for Claude. Its camera and what it is used for are in My devices.")
                }
            }
        }
        .formStyle(.grouped)
    }

    /// The voice phones read Claude's answers in: made on this Mac and sent to the phone as
    /// sound, or the phone's own.
    @ViewBuilder private var phoneVoice: some View {
        let source = VoiceSource.named(model.voiceSource)
        Picker("Phones read answers in", selection: Binding(get: { model.voiceSource }, set: { model.onVoiceSource($0) })) {
            ForEach(VoiceSource.all, id: \.id) { source in Text(source.name).tag(source.id) }
        }
        if source.id != "phone" {
            ForEach([("en", "English"), ("es", "Spanish")], id: \.0) { language, name in
                let path: ReferenceWritableKeyPath<SettingsModel, String> = language == "es" ? \.voiceEs : \.voiceEn
                let offered = source.voices(language)
                if offered.isEmpty {
                    LabeledContent("\(name) voice ID") {
                        TextField("", text: Binding(get: { model[keyPath: path] }, set: { model[keyPath: path] = $0 }), prompt: Text(voiceStandard(source: source.id, language: language)))
                            .onSubmit { model.onSet("voice_\(source.id)_\(language)", model[keyPath: path].trimmingCharacters(in: .whitespaces)) }
                            .accessibilityLabel(Text("\(name) voice ID"))
                    }
                } else {
                    Picker("\(name) voice", selection: saved(path, "voice_\(source.id)_\(language)") { $0 }) {
                        ForEach(offered.contains { $0.0 == model[keyPath: path] } ? offered : offered + [(model[keyPath: path], model[keyPath: path])], id: \.0) { voice in
                            Text(voice.1).tag(voice.0)
                        }
                    }
                }
            }
            if source.needsKey {
                LabeledContent("\(source.name) key") {
                    if model.voiceKeySaved {
                        HStack {
                            Text("saved in the Keychain").foregroundStyle(.secondary)
                            Button("Remove") { model.onVoiceForgetKey() }
                        }
                    } else {
                        SecureField("", text: $model.voiceKeyEntry, prompt: Text("paste it, then Return"))
                            .onSubmit { model.onVoiceKey() }
                            .accessibilityLabel(Text("\(source.name) key"))
                    }
                }
            }
            if source.id == "kokoro", !model.kokoroInstalled {
                LabeledContent(model.kokoroDownload >= 0 ? "Downloading… \(Int(model.kokoroDownload * 100))%" : "Not on this Mac yet") {
                    Button("Download now") { model.onVoiceDownload() }.disabled(model.kokoroDownload >= 0)
                }
            }
            LabeledContent(model.voiceTrying ? "Making it…" : "Try it") {
                Button("Hear a sample") { model.onTryVoice() }.disabled(model.voiceTrying)
            }
        }
        if !model.voiceStatus.isEmpty { note(model.voiceStatus) }
        switch source.id {
        case "kokoro": note("Made on this Mac by Kokoro, a free voice model: nothing leaves the Mac. It is downloaded once (about \(Kokoro.size)) into the data folder, the first time it is needed; until then, and whenever it cannot be had, each phone reads with its own voice.")
        case "elevenlabs": note("What is read aloud is sent to ElevenLabs with your key, and counts against your account. The key stays in the macOS Keychain. A voice ID is in your ElevenLabs voice library; empty: Sarah. Without a key each phone reads with its own voice.")
        case "openai": note("What is read aloud is sent to OpenAI (gpt-4o-mini-tts) with your key, and counts against your account. The key stays in the macOS Keychain. OpenAI says this model shuts down on 6 January 2027. Without a key each phone reads with its own voice.")
        default: note("Each phone reads answers with its own system voice; nothing is made on this Mac.")
        }
    }

    /// Notifications on phones whose app is not in front: sent by this Mac straight to Apple,
    /// signed with the developer's key.
    @ViewBuilder private var notifications: some View {
        LabeledContent("Notification key") {
            HStack {
                Text(model.pushKeyName.isEmpty ? "none" : model.pushKeyName).foregroundStyle(.secondary)
                Button("Choose…") { model.onPushKey() }
            }
        }
        LabeledContent("Key ID") {
            TextField("", text: $model.pushKeyId, prompt: Text("ABC123DEFG"))
                .onSubmit { model.onSet("push_key_id", model.pushKeyId.trimmingCharacters(in: .whitespaces)) }
                .accessibilityLabel(Text("Key ID"))
        }
        LabeledContent("Team ID") {
            TextField("", text: $model.pushTeamId, prompt: Text("A65MHNNAZQ"))
                .onSubmit { model.onSet("push_team_id", model.pushTeamId.trimmingCharacters(in: .whitespaces)) }
                .accessibilityLabel(Text("Team ID"))
        }
        Picker("Apple's service", selection: saved(\.pushEnvironment, "push_environment") { $0 }) {
            Text("As each phone's app was built").tag("auto")
            Text("Development (built from Xcode)").tag("sandbox")
            Text("Production (TestFlight, App Store)").tag("production")
        }
        LabeledContent(model.pushSending ? "Sending…" : "Try it") {
            Button("Send a test notification") { model.onPushTest() }.disabled(model.pushSending)
        }
        note(model.pushStatusAt > 0 ? "\(model.pushStatus) (\(Date(timeIntervalSince1970: model.pushStatusAt).formatted(.relative(presentation: .named))))" : model.pushStatus)
        note("When a phone's app is not in front, what Claude does reaches it as a notification: the same notices as on this Mac (Notices), for phones with notices on in My devices. This Mac sends them straight to Apple, signed with your key from developer.apple.com (Keys, Apple Push Notifications service); the key stays on this Mac. Return saves a typed id.")
    }

    // MARK: Droid — only for people who have one

    private var droid: some View {
        let has = model.on["droid"] ?? false
        return Form {
            Section {
                switchToggle("droid", "This Mac has a Droid Depot droid")
            } footer: {
                note(has ? "The droid reacts to what Claude does, and Claude can drive it. Drive it yourself in Droid controls (menu bar)."
                         : "Off: nothing of the droid is started or added to Claude Code, and Bluetooth is not used.")
            }
            if has {
                Section {
                    switchToggle("working", "Look around and beep while Claude is working")
                    switchToggle("autostart", "Connect to the droid when a Claude session starts")
                } header: { Text("With Claude Code") }
                Section {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 150), alignment: .leading)], alignment: .leading, spacing: 8) {
                        ForEach(model.events, id: \.self) { event in
                            Toggle(event, isOn: Binding(get: { !model.muted.contains(event) }, set: { model.onMute(event, !$0) }))
                                .toggleStyle(.checkbox)
                        }
                    }
                    .disabled(model.on["notifications"] == false)
                } header: { Text("It reacts to") } footer: {
                    note("What it does for each is a macro named notify- and the moment, in Droid controls.")
                }
            }
        }
        .formStyle(.grouped)
    }

    // MARK: App — the app itself

    private var app: some View {
        Form {
            if !model.asApp {
                note("Opening at login and the update check belong to the Droid Ears app; this copy was started from a terminal.")
            } else {
                Section {
                    Toggle("Open Droid Ears at login", isOn: Binding(get: { model.login }, set: { model.onLogin($0) }))
                    if !model.loginProblem.isEmpty { note(model.loginProblem, danger: true) }
                }
                Section {
                    Toggle("Check for updates automatically", isOn: onOff(\.updates, "updates"))
                    LabeledContent("This is version \(model.version)") {
                        Button("Check now…") { model.onCheckNow() }
                    }
                    if !model.feedProblem.isEmpty { note(model.feedProblem, danger: true) }
                } header: { Text("Updates") } footer: {
                    note("Once a day a few lines of text are read. Nothing is downloaded or installed by itself.")
                }
                Section {
                    more("app") {
                        LabeledContent("Update address") {
                            TextField("", text: $model.feed,
                                      prompt: Text(model.builtInFeed.isEmpty ? "https://…" : model.builtInFeed))
                                .onSubmit { model.onFeed() }
                                .accessibilityLabel(Text("Update address"))
                        }
                        note(model.feed.isEmpty && model.builtInFeed.isEmpty ? "No address yet, so nothing is asked. Return saves an address."
                             : "Where the update check reads from. Return saves.")
                    }
                }
            }
        }
        .formStyle(.grouped)
    }

    /// Words the speech model keeps getting wrong: a sheet over Talking.
    private var replacements: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Fix words").font(.headline)
            note("Words the speech model keeps getting wrong are put right before the text is pasted. Whole words only; capitals do not matter.")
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
                        Text("No words to fix yet.").foregroundStyle(.secondary).frame(maxWidth: .infinity, minHeight: 80)
                    }
                }
                .padding(.vertical, 2)
            }
            HStack(spacing: 10) {
                Button { model.rules.append(RuleRow(id: (model.rules.map(\.id).max() ?? -1) + 1, wrong: "", right: "")); model.rulesChanged = true } label: {
                    Label("Add", systemImage: "plus")
                }
                Spacer()
                Button("Revert") { model.onRevertRules() }.disabled(!model.rulesChanged)
                Button("Save") { model.onSaveRules() }.keyboardShortcut("s").disabled(!model.rulesChanged)
                Button("Done") { model.rulesOpen = false }.keyboardShortcut(.defaultAction)
            }
        }
        .padding(20)
        .frame(width: 520, height: 420)
    }

    var body: some View {
        TabView(selection: $model.tab) {
            talking.tabItem { Text("Talking") }.tag(SettingsTab.talking)
            claude.tabItem { Text("Claude") }.tag(SettingsTab.claude)
            notices.tabItem { Text("Notices") }.tag(SettingsTab.notices)
            devices.tabItem { Text("Devices") }.tag(SettingsTab.devices)
            droid.tabItem { Text("Droid") }.tag(SettingsTab.droid)
            app.tabItem { Text("App") }.tag(SettingsTab.app)
        }
        .padding(.top, 10)
        .frame(minWidth: 560, minHeight: 480)
        .sheet(isPresented: $model.rulesOpen) { replacements }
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
            model.loginProblem = LoginItem.set(wanted, app: "Droid Ears") ?? ""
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
        model.onOpenDevices = { [unowned self] in ears.devicesWindow.show() }
        model.onPushKey = { [unowned self] in
            let panel = NSOpenPanel()
            panel.message = "Choose the key Apple gave you for push notifications (AuthKey_….p8). A copy is kept in Droid Ears' data folder."
            panel.prompt = "Use this key"
            panel.canChooseDirectories = false
            panel.beginSheetModal(for: window) { [weak self] answer in
                guard let self, answer == .OK, let path = panel.url?.path else { return }
                let problem = pushImportKey(path: path)
                self.loadPush()
                if !problem.isEmpty { self.model.pushStatus = problem; self.model.pushStatusAt = 0 }
            }
        }
        model.onPushTest = { [unowned self] in
            model.pushSending = true
            DispatchQueue.global().async {
                let said = pushTest()
                DispatchQueue.main.async { [weak self] in
                    guard let self else { return }
                    self.model.pushSending = false
                    self.loadPush()
                    self.model.pushStatus = said
                }
            }
        }
        model.onVoiceSource = { [unowned self] source in
            _ = file.set(key: "voice_source", value: source)
            model.voiceStatus = ""; model.voiceKeyEntry = ""
            loadVoice()
        }
        model.onVoiceKey = { [unowned self] in
            let key = model.voiceKeyEntry.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !key.isEmpty else { return }
            model.voiceStatus = VoiceKeys.set(model.voiceSource, key)
            model.voiceKeyEntry = ""
            loadVoice()
        }
        model.onVoiceForgetKey = { [unowned self] in VoiceKeys.forget(model.voiceSource); model.voiceStatus = ""; loadVoice() }
        model.onVoiceDownload = { [unowned self] in MacVoice.shared.startDownload(); loadVoice() }
        model.onTryVoice = { [unowned self] in
            model.voiceTrying = true; model.voiceStatus = ""
            MacVoice.shared.tryIt { [weak self] said in self?.model.voiceTrying = false; self?.model.voiceStatus = said; self?.loadVoice() }
        }
        MacVoice.shared.onChange = { [weak self] in
            guard let self else { return }
            self.loadVoice()
            let problem = MacVoice.shared.problem
            if !problem.isEmpty { self.model.voiceStatus = problem }
        }
        model.onOpenSounds = { [unowned self] in
            try? FileManager.default.createDirectory(atPath: MacSound.folder, withIntermediateDirectories: true)
            NSWorkspace.shared.open(URL(fileURLWithPath: MacSound.folder))
            _ = self
        }
        model.onHomeName = { [unowned self] in
            let names = homeSetName(name: model.homeName)
            if !names.isEmpty { model.names = names.replacingOccurrences(of: ",", with: ", "); readNames = model.names }
            loadHome()
        }
        model.onHomeFolder = { [unowned self] choose in
            guard choose else { model.homeStatus = homeSetFolder(folder: ""); loadHome(); return }
            let panel = NSOpenPanel()
            panel.message = "Choose the folder the home session runs in. Its memory and history are kept there."
            panel.prompt = "Use this folder"
            panel.canChooseDirectories = true
            panel.canChooseFiles = false
            panel.canCreateDirectories = true
            panel.beginSheetModal(for: window) { [weak self] answer in
                guard let self, answer == .OK, let folder = panel.url?.path else { return }
                let problem = homeSetFolder(folder: folder)
                self.loadHome()
                if !problem.isEmpty { self.model.homeStatus = problem }
            }
        }
        model.onHomeFresh = { [unowned self] in
            DispatchQueue.global(qos: .userInitiated).async {
                let problem = homeStartFresh()
                DispatchQueue.main.async { [weak self] in
                    guard let self else { return }
                    self.loadHome()
                    self.model.homeStatus = problem.isEmpty ? "Starting fresh, in a new conversation…" : problem
                }
            }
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
    private func loadPush() {
        let push = pushSettings()
        model.pushKeyName = push.keyName
        model.pushKeyId = push.keyId
        model.pushTeamId = push.teamId
        model.pushEnvironment = push.environment
        model.pushStatus = push.status
        model.pushStatusAt = push.statusAt
    }

    private func loadVoice() {
        let all = file.all()
        let source = VoiceSource.named(all["voice_source"] ?? "kokoro").id
        model.voiceSource = source
        for language in ["en", "es"] {
            var voice = all["voice_\(source)_\(language)"] ?? ""
            // A list shows the voice in use; a typed ID is shown empty, the standard one greyed.
            if voice.isEmpty, !VoiceSource.named(source).voices(language).isEmpty { voice = voiceStandard(source: source, language: language) }
            if language == "es" { model.voiceEs = voice } else { model.voiceEn = voice }
        }
        model.voiceKeySaved = VoiceSource.named(source).needsKey && VoiceKeys.get(source) != nil
        model.kokoroInstalled = Kokoro.installed
        let fraction = MacVoice.shared.downloaded
        model.kokoroDownload = model.kokoroInstalled || fraction >= 1 ? -1 : fraction
    }

    private func loadHome() {
        let home = homeSettings()
        model.homeName = home.name
        model.homeFolder = home.folder
        model.homeStatus = home.status
        model.remindersNext = remindersNext()
    }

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
                let link = EarsPlugins.look(program: program, profile: profile.id)
                DispatchQueue.main.async {
                    guard let self, let index = self.model.profiles.firstIndex(where: { $0.id == profile.id }) else { return }
                    self.model.profiles[index].link = link
                }
            }
        }
    }

    private func connect(_ folder: String) {
        guard let index = model.profiles.firstIndex(where: { $0.id == folder }), !model.profiles[index].busy else { return }
        model.profiles[index].busy = true
        model.profiles[index].problem = ""
        let chosen = file.get(key: "claude_program")
        DispatchQueue.global().async { [weak self] in
            let problem = EarsPlugins.connect(program: ClaudeCode.program(chosen: chosen), profile: folder)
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
        model.historyKeep = String(Int(word("history_keep", "0")) ?? 0)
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
        loadPush()
        loadVoice()
        loadHome()
        model.macAsk = ["always", "off"].contains(all["mac_ask"] ?? "") ? (all["mac_ask"] ?? "on") : "on"
        model.askHandover = ["30", "60", "120", "300", "never"].contains(all["ask_handover"] ?? "") ? (all["ask_handover"] ?? "never") : "never"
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
            // The droid's plugin goes into Claude Code with the droid, and out with it.
            EarsPlugins.putRight()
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
