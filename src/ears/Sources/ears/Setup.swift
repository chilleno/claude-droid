import AVFoundation
import AppKit
import ApplicationServices
import AppCore
import ClaudeSetup
import FluidAudio
import Foundation
import Observation
import SwiftUI

// MARK: first-run setup

/// What the setup window shows right now. `SetupWindow` fills it in; the view only draws it
/// and reports what was clicked or typed.
@Observable final class SetupModel {
    var counter = ""
    var heading = ""
    var body = ""
    /// nil: not shown.
    var status: String?
    /// Title of the step's own button; nil: no button.
    var action: String?
    var showBars = false
    var showSpinner = false
    /// Download progress 0…1; nil: no bar.
    var progress: Double?
    var showModels = false
    var modelsEnabled = true
    var modelIndex = 0
    var showKeyAndName = false
    var keyIndex = 0
    var name = ""
    var wake = false
    /// The try-out box; nil: not shown.
    var heard: String?
    var showBack = false
    var nextTitle = "Continue"
    var nextEnabled = true
    let meter = LevelMeter()

    @ObservationIgnored var onAction: () -> Void = {}
    @ObservationIgnored var onBack: () -> Void = {}
    @ObservationIgnored var onNext: () -> Void = {}
    @ObservationIgnored var onKey: (Int) -> Void = { _ in }
    @ObservationIgnored var onModel: (Int) -> Void = { _ in }
}

struct SetupView: View {
    @Bindable var model: SetupModel

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(model.counter)
                .font(Theme.label)
                .foregroundStyle(.secondary)
                .padding(.bottom, -8)
            Text(model.heading).font(Theme.heading)
            Text(model.body)
                .font(Theme.body)
                .fixedSize(horizontal: false, vertical: true)
            if model.showModels {
                HStack(spacing: 8) {
                    Text("Model:")
                    Picker("", selection: Binding(get: { model.modelIndex }, set: { model.modelIndex = $0; model.onModel($0) })) {
                        ForEach(Array(SpeechModel.all.enumerated()), id: \.offset) { index, item in Text(item.name).tag(index) }
                    }
                    .labelsHidden()
                    .fixedSize()
                    .disabled(!model.modelsEnabled)
                }
            }
            if let status = model.status {
                Text(status)
                    .font(Theme.status)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if let action = model.action {
                Button(action) { model.onAction() }
            }
            if model.showBars { LevelBarsView(meter: model.meter) }
            if model.showSpinner { ProgressView().controlSize(.small) }
            if let progress = model.progress {
                ProgressView(value: max(0, min(1, progress))).frame(width: 504)
            }
            if model.showKeyAndName {
                HStack(spacing: 8) {
                    Text("Push-to-talk key:")
                    Picker("", selection: Binding(get: { model.keyIndex }, set: { model.keyIndex = $0; model.onKey($0) })) {
                        ForEach(Array(MenuBar.keys.enumerated()), id: \.offset) { index, key in Text(key.1).tag(index) }
                    }
                    .labelsHidden()
                    .fixedSize()
                }
                HStack(spacing: 8) {
                    Text("Name:")
                    TextField("claudito", text: $model.name)
                        .textFieldStyle(.roundedBorder)
                        .frame(width: 200)
                }
                Toggle("Also start a recording when I say this name", isOn: $model.wake)
            }
            if let heard = model.heard {
                ScrollView {
                    Text(heard)
                        .font(Theme.words)
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(8)
                }
                .frame(width: 504, height: 90)
                .background(Color(nsColor: .textBackgroundColor))
                .overlay(Rectangle().stroke(Color(nsColor: .separatorColor), lineWidth: 1))
            }
            Spacer(minLength: 0)
            HStack(spacing: 10) {
                Spacer()
                if model.showBack { Button("Back") { model.onBack() } }
                Button(model.nextTitle) { model.onNext() }
                    .keyboardShortcut(.defaultAction)
                    .disabled(!model.nextEnabled)
                    .frame(minWidth: 110, alignment: .trailing)
            }
        }
        .padding(.horizontal, 28)
        .padding(.top, 28)
        .padding(.bottom, 20)
        .frame(width: 560, height: 480, alignment: .topLeading)
    }
}

/// The setup window: one step for each thing the ears need, checked live, so a new user gets
/// from "just opened it" to a working dictation without reading anything else.
final class SetupWindow: NSObject, NSWindowDelegate {
    private unowned let ears: Ears
    private let window: NSWindow
    private let view = SetupModel()
    private var downloadText = ""
    private var chosen: SpeechModel
    private var step = 0
    private var timer: Timer?
    /// Where the chosen speech model stands.
    private enum ModelState { case notAsked, downloading, loading, ready, failed }
    private var modelState = ModelState.notAsked
    private var wasInstalled = true
    private var modelError = ""
    private var heardText = ""
    private let last = 6
    /// The Claude Code step: what was found, and whether the plugin is being added right now.
    private var links: [(profile: ClaudeProfile, link: ClaudeCode.Link)]?
    private var linking = false
    private var linkError = ""

    var isVisible: Bool { window.isVisible }

    init(ears: Ears) {
        self.ears = ears
        chosen = ears.speechModel
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 560, height: 480),
                          styleMask: [.titled, .closable], backing: .buffered, defer: false)
        super.init()
        window.title = "Droid Ears — Setup"
        window.isReleasedWhenClosed = false
        window.delegate = self
        window.contentViewController = NSHostingController(rootView: SetupView(model: view))
        window.setContentSize(NSSize(width: 560, height: 480))
        view.onAction = { [unowned self] in actionPressed() }
        view.onBack = { [unowned self] in goBack() }
        view.onNext = { [unowned self] in goNext() }
        view.onKey = { [unowned self] index in
            if MenuBar.keys.indices.contains(index) { self.ears.setKey(MenuBar.keys[index].0) }
        }
        view.onModel = { [unowned self] index in modelPicked(index) }
        ears.onLevel = { [weak self] level in self?.view.meter.push(level) }
    }

    func show(step wanted: Int? = nil) {
        if let wanted { step = wanted }
        render()
        if !window.isVisible { window.center() }
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
    }

    private var keyLabel: String { MenuBar.keys.first { $0.0 == ears.keyName }?.1 ?? ears.keyName }

    /// Show the current step; called again whenever something it depends on changes.
    private func render() {
        timer?.invalidate(); timer = nil
        ears.capture = nil
        view.status = nil; view.action = nil; view.showBars = false; view.showSpinner = false; view.progress = nil
        view.showModels = false; view.showKeyAndName = false; view.heard = nil
        view.counter = "STEP \(step + 1) OF \(last + 1)"
        view.showBack = step != 0
        view.nextTitle = step == last ? "Finish" : "Continue"
        view.nextEnabled = true
        switch step {
        case 0:
            view.heading = "Welcome to Droid Ears"
            view.body = """
                Speak instead of typing: hold a key (or say a name), talk, and your words are pasted where the cursor is.

                • Everything is understood on this Mac. No sound and no text is sent anywhere.
                • The words are only pasted. Return is never pressed for you, so nothing is sent by mistake.
                • Every transcription is kept in a history you can copy from.

                The next steps take about two minutes: two permissions, one download, and a try-out.
                """
        case 1:
            view.heading = "Microphone"
            view.body = "Droid Ears listens through the Mac's microphone. The sound stays on this Mac."
            refreshMicrophone()
            timer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in self?.refreshMicrophone() }
        case 2:
            view.heading = "Accessibility"
            view.body = """
                macOS asks for this permission before an app may notice the push-to-talk key and paste text into other windows.

                Press the button, then switch on Droid Ears in the list. If it is not in the list, add it with the + button (the app is shown in Finder for you). This window notices by itself.
                """
            view.action = "Open Accessibility Settings"
            refreshAccessibility()
            timer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in self?.refreshAccessibility() }
        case 3:
            view.heading = "Speech model"
            view.body = "Droid Ears understands speech with a model that runs on this Mac. It is downloaded once and then works without internet. Parakeet v3 is the one Droid Ears is tested with; the others are there for whoever prefers them."
            view.showModels = true
            view.modelIndex = SpeechModel.all.firstIndex { $0.id == chosen.id } ?? 0
            view.modelsEnabled = modelState != .loading && modelState != .downloading
            // Look first: is the model here already? Only a missing one is downloaded, and only
            // when the user says so.
            if modelState == .notAsked, chosen.installed { wasInstalled = true; loadModel() }
            var lines = [chosen.about]
            switch modelState {
            case .notAsked:
                lines.append("Not on this Mac yet.")
                view.action = "Download \(chosen.name)"
            case .downloading:
                lines.append(downloadText.isEmpty ? "Starting the download…" : downloadText)
                view.progress = view.progress ?? 0
            case .loading:
                lines.append((wasInstalled ? "✓ Already on this Mac." : "✓ Downloaded.") + " Loading it…")
                view.showSpinner = true
            case .ready:
                lines.append(wasInstalled ? "✓ On this Mac and ready — Droid Ears now uses it."
                                          : "✓ Downloaded and ready — Droid Ears now uses it.")
            case .failed:
                lines.append("It could not be \(wasInstalled ? "loaded" : "downloaded"): \(modelError)")
                if !wasInstalled { lines.append("Check the internet connection and try again; a download that stopped half-way continues.") }
                lines.append("Droid Ears keeps using \(ears.speechModel.name).")
                view.action = "Try again"
            }
            view.status = lines.joined(separator: "\n")
            view.nextEnabled = modelState == .ready
        case 4:
            view.heading = "How you start talking"
            view.body = "Pick a key you do not use for anything else. Hold it while you speak and let go to paste — or tap it once to start and once more to stop.\n\nYou can also start by saying a name; the recording then ends by itself when you stop talking."
            view.showKeyAndName = true
            view.keyIndex = MenuBar.keys.firstIndex { $0.0 == ears.keyName } ?? 0
            view.name = ears.names.first ?? ""
            view.wake = ears.wake && !ears.names.isEmpty
        case 5:
            view.heading = "Claude Code and a droid — optional"
            view.body = """
                Dictation is ready without this step. It is for people who use Claude Code and have a Droid Depot droid: the droid then tells you when Claude finishes or needs you, and Claude can drive it and play its sounds.

                The button adds the claude-droid plugin to Claude Code. It comes from inside this app; nothing is downloaded.
                """
            if ClaudeCode.bundledPlugin == nil {
                view.status = "This build carries no plugin. Install Droid Ears from its disk image to use this step."
            } else if linking {
                view.status = "Adding the plugin to Claude Code…"
                view.showSpinner = true
                view.nextEnabled = false
            } else if let links {
                if links.contains(where: { $0.link == .noClaude }) || links.isEmpty {
                    view.status = "Claude Code was not found on this Mac, so there is nothing to do here. If it is installed somewhere unusual, point to it under Settings › General › Claude Code."
                } else {
                    // One line for each profile: most people have one, some keep several.
                    var lines = links.map { ($0.link == .installed ? "✓ " : "○ ") + $0.profile.name
                        + ($0.link == .installed ? " — plugin connected" : $0.link == .old ? " — old version, to be updated" : " — not yet") }
                    let missing = links.filter { $0.link == .missing || $0.link == .old }.count
                    if !linkError.isEmpty { lines.append("It could not be added:\n\(linkError)") }
                    if missing == 0 { lines.append("Sessions opened from now on use it.") }
                    view.status = lines.joined(separator: "\n")
                    if missing > 0 {
                        view.action = !linkError.isEmpty ? "Try again" : (links.count > 1 ? "Add the plugin to all of them" : "Add the plugin to Claude Code")
                        view.nextTitle = "Skip"
                    }
                }
            } else {
                view.status = "Looking for Claude Code…"
                view.showSpinner = true
                lookForClaude()
            }
        default:
            view.heading = "Try it"
            var ways: [String] = []
            if ears.keyName != "none" { ways.append("Hold \(keyLabel), say a sentence, and let go.") }
            if ears.listening { ways.append("\(ways.isEmpty ? "Say" : "Or say") “\(ears.names[0])” followed by a sentence.") }
            if !ears.keyWatched || ways.isEmpty { ways.append("Until the key is allowed under Accessibility, use the button below.") }
            let how = ways.joined(separator: " ")
            view.body = how + "\n\nHere the words land in the box below. After setup they are pasted wherever your cursor is. Pressing Esc twice cancels a recording. Settings and the history live under the waveform icon in the menu bar."
            view.action = "Start / stop recording"
            if heardText.isEmpty { heardText = "What you say appears here." }
            view.heard = heardText
            ears.capture = { [weak self] text in
                guard let self, self.window.isVisible else { return false }
                self.heardText = text
                self.view.heard = text
                return true
            }
        }
    }

    /// Find out, off the main thread, whether Claude Code is here and which of its profiles
    /// have the plugin.
    private func lookForClaude() {
        let settings = SettingsFile(path: dataHome + "/config")
        let chosen = settings.get(key: "claude_program"), added = settings.get(key: "claude_profiles")
        DispatchQueue.global().async { [weak self] in
            let program = ClaudeCode.program(chosen: chosen)
            let found = ClaudeCode.profiles(added: added).map { (profile: $0, link: ClaudeCode.look(program: program, profile: $0.id, plugin: earsPlugin)) }
            DispatchQueue.main.async {
                guard let self else { return }
                self.links = found
                if self.step == 5, self.window.isVisible { self.render() }
            }
        }
    }

    /// Add the plugin to every profile that does not have it yet.
    private func addPlugin() {
        guard !linking, let plugin = ClaudeCode.bundledPlugin, let links else { return }
        linking = true
        linkError = ""
        render()
        let chosen = SettingsFile(path: dataHome + "/config").get(key: "claude_program")
        DispatchQueue.global().async { [weak self] in
            let program = ClaudeCode.program(chosen: chosen)
            var after = links, problems: [String] = []
            for (index, item) in links.enumerated() where item.link == .missing || item.link == .old {
                let problem = ClaudeCode.connect(program: program, profile: item.profile.id, folder: plugin, plugin: earsPlugin)
                if problem.isEmpty { after[index].link = .installed } else { problems.append("\(item.profile.name): \(problem)") }
            }
            DispatchQueue.main.async {
                guard let self else { return }
                self.linking = false
                self.linkError = problems.joined(separator: "\n")
                self.links = after
                if self.step == 5, self.window.isVisible { self.render() }
            }
        }
    }

    private func refreshMicrophone() {
        switch AVCaptureDevice.authorizationStatus(for: .audio) {
        case .authorized:
            ears.startOnce()
            view.status = "✓ Microphone allowed. Say something — the bars should move."
            view.action = nil
            view.showBars = true
            view.nextEnabled = true
        case .notDetermined:
            view.status = "Not allowed yet."
            view.action = "Allow microphone"
            view.nextEnabled = false
        default:
            view.status = "The microphone is switched off for Droid Ears. Switch it on under System Settings > Privacy & Security > Microphone; this window notices by itself."
            view.action = "Open Microphone Settings"
            view.nextEnabled = false
        }
    }

    private func refreshAccessibility() {
        let allowed = AXIsProcessTrusted()
        view.status = allowed ? "✓ Accessibility allowed: the key and the pasting work." : "Not allowed yet."
        view.nextTitle = allowed ? "Continue" : "Skip for now"
    }

    /// Switch to the chosen model: download it first when it is missing (showing how far that
    /// is), load it, and only then make it the one in use. On failure the old one stays.
    private func loadModel() {
        modelState = wasInstalled ? .loading : .downloading
        downloadText = ""
        view.progress = wasInstalled ? nil : 0
        let wanted = chosen, before = ears.speechModel
        Task {
            await ears.transcriber.use(wanted)
            do {
                try await ears.transcriber.load { [weak self] progress in
                    DispatchQueue.main.async { self?.downloading(progress) }
                }
                await MainActor.run { self.modelState = .ready; self.ears.modelChanged(wanted) }
            } catch {
                await ears.transcriber.use(before)
                await MainActor.run { self.modelState = .failed; self.modelError = error.localizedDescription }
            }
            await MainActor.run { if self.step == 3, self.window.isVisible { self.render() } }
        }
    }

    private func modelPicked(_ index: Int) {
        guard modelState != .loading, modelState != .downloading, ears.phase == .idle else { render(); return }
        chosen = SpeechModel.all[max(0, min(SpeechModel.all.count - 1, index))]
        modelState = .notAsked
        render()
    }

    private func downloading(_ progress: DownloadProgress) {
        guard modelState == .downloading || modelState == .loading, !wasInstalled else { return }
        let percent = Int(progress.fractionCompleted * 100)
        switch progress.phase {
        case .listing: downloadText = "Asking for the list of files…"
        case .downloading(let done, let total): downloadText = "Downloading… \(percent) %  (file \(min(done + 1, total)) of \(total))"
        case .compiling:
            // Downloaded; what is left is preparing the model for this Mac.
            if modelState == .downloading { modelState = .loading; if step == 3, window.isVisible { render() } }
            return
        }
        if step == 3, modelState == .downloading {
            view.progress = progress.fractionCompleted
            view.status = chosen.about + "\n" + downloadText
        }
    }

    private func actionPressed() {
        switch step {
        case 1:
            if AVCaptureDevice.authorizationStatus(for: .audio) == .notDetermined {
                AVCaptureDevice.requestAccess(for: .audio) { _ in DispatchQueue.main.async { self.refreshMicrophone() } }
            } else {
                NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone")!)
            }
        case 2:
            NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")!)
            NSWorkspace.shared.activateFileViewerSelecting([Bundle.main.bundleURL])
        case 3:
            // "Download" or "Try again": go by what is on the disk now.
            wasInstalled = chosen.installed
            loadModel()
            render()
        case 5: addPlugin()
        case last: ears.toggleFromMenu()
        default: break
        }
    }

    private func goBack() { if step > 0 { step -= 1; render() } }

    private func goNext() {
        if step == 4 {
            ears.setName(view.name)
            ears.setWake(view.wake && !ears.names.isEmpty)
        }
        if step == last {
            ears.saveSetting("setup_done", "1")
            step = 0
            window.close()
            return
        }
        step += 1
        render()
    }

    func windowWillClose(_ notification: Notification) {
        timer?.invalidate(); timer = nil
        ears.capture = nil
        // Closed half-way: listen anyway if the microphone may be used.
        if AVCaptureDevice.authorizationStatus(for: .audio) == .authorized { ears.startOnce() }
    }
}
