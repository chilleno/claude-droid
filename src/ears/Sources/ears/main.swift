// ears — the droid's ears: dictation with a live preview.
//
//   ears run OPTIONS           stay in the background; a key (and, if wanted, the droid's name)
//                              opens a small floating box that shows the words while you speak;
//                              when you stop, the text is handed to the handler
//        --key NAME               right_option (default), right_command, right_control,
//                                 right_shift, fn, or f1 … f19
//        --mode hold|toggle|hybrid   hold: speak while the key is down. toggle: press to start,
//                                 press to stop. hybrid (default): a long press is hold, a short
//                                 tap is toggle
//        --names "claudito,clato" names that start a recording by voice ("" = key only)
//        --handler PATH           program run as: PATH heard "TEXT"
//        --port N                 droid server port, for the listening reactions (default 8377)
//        --replacements FILE      lines "wrong => right" applied to the final text
//        --pause SECONDS          how long a silence ends a recording started by voice (2.5)
//        --quiet mute|pause|off   what to do with sound from the Mac while recording.
//                                 mute (default): silence the output device, restore it after —
//                                 works with anything, including live streams.
//                                 pause: pause what is playing and play it again after; needs
//                                 --media, and only sees what macOS calls "now playing"
//        --media SCRIPT,LIB       for --quiet pause.
//                                 SCRIPT and LIB are the perl script and library of the
//                                 "mediaremote-adapter" helper (macOS gives only such a helper
//                                 access to what is playing)
//        --history FILE           where every transcription is kept (one JSON object per line);
//                                 the menu bar icon opens a searchable history window
//        --print-only             print the text instead of running the handler
//   ears file [--model ID] PATH...   transcribe sound files (speed and accuracy check)
//        --model ID               speech model: parakeet-v3 (default), parakeet-ultra, parakeet-redux,
//                                 phonon-2.5, bark-3-clean, bark-3, parakeet-v2, parakeet-110m (also for run)
//   ears type TEXT             paste TEXT into the focused window (Return is never pressed)
//   ears pictures OUT [--against KEPT]   draw every view of the app into OUT as PNG files, from
//                              example data and without showing a window; with --against, say
//                              which differ from the pictures of the same name in KEPT
//   ears check                 report microphone and Accessibility permission, and the model
//   ears voice OUT TEXT        TEXT in the voice phones read answers in, as a WAV file
//
// As an app: the same program inside "Droid Ears.app" (made by `bin/build app install`), started
// with no arguments — from the Dock, Finder or `open`. It then reads its settings from
// ~/.claude-droid/config, writes its log to ~/.claude-droid/ears.log, shows a Dock icon, and asks
// for the microphone and Accessibility under its own name.
//
// Speech-to-text is NVIDIA Parakeet TDT v3 run through FluidAudio (CoreML): on this Mac only,
// 25 European languages with automatic detection. The model files are shared with other
// FluidAudio apps (~/Library/Application Support/FluidAudio/Models) and are downloaded there on
// first use if missing.
// Must be started from a terminal app that may use the microphone; the key and the typing
// need that app to be allowed under Privacy & Security > Accessibility.

import AVFoundation
import AppKit
import Carbon.HIToolbox
import CoreAudio
import FluidAudio
import AppCore
import Foundation

/// First of all, before anything is started: the names a Claude Code session left in this
/// program's environment are taken out (the app is often restarted from inside one). What
/// it starts — iTerm2 above all, and every tab opened by hand there — must not take itself
/// for a part of that session. Said in the log once the log is open (`Ears`).
let scrubbedSession = scrubSessionEnvironment()

var arguments = Array(CommandLine.arguments.dropFirst())
/// Started as an app (Dock, Finder, `open`): no verb on the command line.
let appMode = Bundle.main.bundlePath.hasSuffix(".app")
    && !arguments.contains { ["run", "file", "type", "check", "pictures", "box", "react", "translate", "devices-hear", "voice"].contains($0) }
/// Where the config, history and log live (shared with droidctl).
// The folder of the project's old name (droid-depot) is moved to the new one the first time.
let dataHome = prepareDataHome()
/// App mode: open the first-run setup (asked for with --setup, or a permission is still missing).
var setupWanted = false
if appMode { arguments = appArguments() }
setvbuf(stdout, nil, _IONBF, 0)

/// App mode: take over from any ears already running, send the log to its file, and turn the
/// config file into the options `ears run` expects.
func appArguments() -> [String] {
    try? FileManager.default.createDirectory(atPath: dataHome, withIntermediateDirectories: true)
    let config = SettingsFile(path: dataHome + "/config").all()
    // One set of ears at a time: stop the one that wrote the pid file, if it is still ours.
    let pidFile = dataHome + "/ears.pid"
    let recorded = (try? String(contentsOfFile: pidFile, encoding: .utf8)) ?? ""
    if let old = Int32(recorded.trimmingCharacters(in: .whitespacesAndNewlines)), old != getpid(), kill(old, 0) == 0 {
        let ps = Process()
        ps.executableURL = URL(fileURLWithPath: "/bin/ps")
        ps.arguments = ["-p", "\(old)", "-o", "command="]
        let pipe = Pipe()
        ps.standardOutput = pipe
        try? ps.run()
        let command = String(data: pipe.fileHandleForReading.readDataToEndOfFile(), encoding: .utf8) ?? ""
        ps.waitUntilExit()
        if command.contains("ears run") || command.contains("Droid Ears.app") {
            kill(old, SIGTERM)
            usleep(500_000)
        }
    }
    try? "\(getpid())\n".write(toFile: pidFile, atomically: true, encoding: .utf8)
    freopen(dataHome + "/ears.log", "w", stdout)
    freopen(dataHome + "/ears.log", "a", stderr)
    setenv("DROID_EARS_INPROCESS", "1", 1)   // the handler leaves the pasting to this app

    let quiet: String
    switch config["ears_media"] ?? "mute" {
    case "pause", "on": quiet = "pause"
    case "off": quiet = "off"
    default: quiet = "mute"
    }
    var options = [
        "run", "--key", config["ears_key"] ?? "right_option", "--mode", config["ears_press"] ?? "hybrid",
        "--names", config["ears_names"] ?? "claudito", "--wake", config["ears_wake"] ?? "on",
        "--config", dataHome + "/config",
        "--port", ProcessInfo.processInfo.environment["DROID_PORT"] ?? "8377",
        "--replacements", dataHome + "/replacements.txt", "--pause", config["ears_pause"] ?? "2.5",
        "--history", dataHome + "/voice-history.jsonl", "--quiet", quiet,
        "--other", config["ears_other"] == "off" ? "off" : "paste",
        "--model", config["ears_model"] ?? SpeechModel.standard.id,
    ]
    // The app pastes the words itself. Only the old "own" mode still hands them to the script.
    if config["ears_mode"] == "own" { options += ["--handler", (Bundle.main.resourcePath ?? "") + "/bin/earsctl"] }
    setupWanted = CommandLine.arguments.contains("--setup")
        || (config["setup_done"] != "1"
            && (AVCaptureDevice.authorizationStatus(for: .audio) != .authorized
                || !(AXIsProcessTrusted() || CGPreflightListenEventAccess())))
    // The helper that can pause what is playing; VoiceInk ships one.
    let base = "/Applications/VoiceInk.app/Contents"
    let script = base + "/Resources/MediaRemoteAdapter_MediaRemoteAdapter.bundle/Contents/Resources/run.pl"
    let library = base + "/Frameworks/MediaRemoteAdapter.framework/MediaRemoteAdapter"
    if FileManager.default.fileExists(atPath: script), FileManager.default.fileExists(atPath: library) {
        options += ["--media", script + "," + library]
    }
    return options
}

/// App mode: start a fresh copy of the app and leave.
func restartApp() {
    let again = Process()
    again.executableURL = URL(fileURLWithPath: "/bin/sh")
    again.arguments = ["-c", "sleep 1; /usr/bin/open \"$0\"", Bundle.main.bundlePath]
    try? again.run()
    exit(0)
}

/// What the Dock asks of the app: its menu, and what a click on the icon does.
final class AppDelegate: NSObject, NSApplicationDelegate {
    weak var ears: Ears?
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows: Bool) -> Bool {
        if let ears, !ears.started || ears.setup?.isVisible == true { ears.openSetup() } else { ears?.historyWindow?.show() }
        return true
    }
    func applicationDockMenu(_ sender: NSApplication) -> NSMenu? { ears?.menuBar?.buildMenu(forDock: true) }
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { false }
    /// The droid service lives in this app: stop the motors and let go of the droid on the way out.
    func applicationWillTerminate(_ notification: Notification) { ears?.droid.stopNow() }
}
let appDelegate = AppDelegate()
func option(_ name: String) -> String? {
    guard let index = arguments.firstIndex(of: name), index + 1 < arguments.count else { return nil }
    return arguments[index + 1]
}

/// Whether this Mac has a droid was never said: the Settings window is opened once on the
/// Droid tab, where the switch is, and "no droid" is kept until the user says otherwise.
/// A window, not a question that stops everything: dictation goes on meanwhile.
func askAboutTheDroid(_ ears: Ears) {
    let file = SettingsFile(path: dataHome + "/config")
    guard file.get(key: "droid") == nil else { return }
    _ = file.set(key: "droid", value: "off")
    print("DROID: never said whether there is a droid: none until switched on (Settings > Droid)")
    ears.openSettings(tab: SettingsTab.droid)
}

// MARK: main

guard let verb = arguments.first, ["run", "file", "type", "check", "pictures", "box", "react", "translate", "devices-hear", "voice"].contains(verb) else {
    print("usage: ears run [--key NAME] [--mode hold|toggle|hybrid] [--names A,B] --handler PATH [--port N] [--replacements FILE] [--print-only] | ears file PATH... | ears type TEXT | ears check | ears box [SECONDS] | ears react EVENT | ears translate FROM TO TEXT")
    exit(64)
}

switch verb {
case "type":
    let text = arguments.dropFirst().first ?? ""
    guard !text.isEmpty else { print("usage: ears type TEXT"); exit(64) }
    guard accessibilityAllowed(prompt: true) else {
        print("ACCESSIBILITY_NEEDED: the app this runs under may not send keystrokes. Allow it in System Settings > Privacy & Security > Accessibility, then try again.")
        exit(3)
    }
    // The text stays on the clipboard afterwards, so it can be pasted again elsewhere.
    copyToClipboard(text)
    usleep(80000)
    press(9, command: true)                          // Cmd-V
    usleep(250000)
    // Return is deliberately never pressed: sending is the user's own key press.
    usleep(150000)
    print("TYPED")
    exit(0)

case "file":
    let transcriber = Transcriber(model: SpeechModel.named(option("--model")))
    Task {
        for path in arguments.dropFirst() where !path.hasPrefix("--") && path != option("--model") {
            let started = Date()
            do {
                let text = try await transcriber.transcribe(file: URL(fileURLWithPath: path))
                print(String(format: "%.2fs  %@  ->  %@", Date().timeIntervalSince(started),
                             (path as NSString).lastPathComponent, text))
            } catch { print("ERROR: \(path): \(error.localizedDescription)") }
        }
        exit(0)
    }
    RunLoop.main.run()

case "voice":
    // ears voice OUT TEXT   the text in the voice the phones get (Settings › Devices), as a
    // WAV file; downloads Kokoro first when it is chosen and missing.
    guard arguments.count >= 3 else { print("usage: ears voice OUT.wav TEXT"); exit(64) }
    let out = arguments[1], text = arguments.dropFirst(2).joined(separator: " ")
    Task {
        let problem = await MacVoice.shared.write(text, to: out)
        print(problem.isEmpty ? "WROTE \(out)" : "ERROR: \(problem)")
        exit(problem.isEmpty ? 0 : 1)
    }
    RunLoop.main.run()

case "devices-hear":
    // ears devices-hear SECONDS [NAME…]   for the checks: understand what the phones heard
    // (left in the data folder by a receiver) and show the words on them, the live words too
    // while a phone still sends (each printed as LIVE). Nothing is handed to a session.
    let transcriber = Transcriber(model: SpeechModel.named(option("--model")))
    let seconds = Double(arguments.dropFirst().first ?? "") ?? 20
    let names = Array(arguments.dropFirst(2)).filter { !$0.hasPrefix("--") && $0 != option("--model") }
    Task {
        let began = Date()
        while Date().timeIntervalSince(began) < seconds {
            Devices.preview(names: names, transcriber: transcriber) { _, words in print("LIVE \(words)") }
            for said in devicesSaid() {
                print("SAMPLES \(said.samples.count)")
                let text = await Devices.take(said, names: names, transcriber: transcriber, hand: false)
                print("HEARD \(said.name): \(text)")
                exit(0)
            }
            try? await Task.sleep(nanoseconds: 200_000_000)
        }
        print("NOTHING_HEARD")
        exit(1)
    }
    RunLoop.main.run()

case "pictures":
    // ears pictures OUT [--against KEPT]
    guard arguments.count >= 2, !arguments[1].hasPrefix("--") else { print("usage: ears pictures OUT [--against KEPT]"); exit(64) }
    let folder = arguments[1], kept = option("--against")
    exit(MainActor.assumeIsolated { makePictures(into: folder, against: kept) })

case "box":
    // ears box [SECONDS]: show the recording box with example words, to look at it. Nothing
    // is recorded, typed or pasted.
    let seconds = max(2, Double(arguments.dropFirst().first ?? "") ?? 6)
    MainActor.assumeIsolated {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        let box = PreviewPanel()
        let began = Date()
        let words = "The droid should look left, play the happy sound and come back to the centre. Then save it as a macro called greeting, and run it once so I can see it."
            .split(separator: " ").map(String.init)
        box.show("Listening…", dim: true)
        let timer = Timer(timeInterval: 0.1, repeats: true) { _ in
            let t = Date().timeIntervalSince(began), part = t / seconds
            if t >= seconds { exit(0) }
            box.level(0.02 + 0.05 * abs(sin(t * 7)))
            // First half: the words arrive. Second half: the countdown runs.
            if part > 0.1, part <= 0.5 { box.show(words.prefix(Int(Double(words.count) * (part - 0.1) / 0.4) + 1).joined(separator: " ")) }
            if part > 0.5 { box.show(words.joined(separator: " ")); box.countdown((1 - part) * seconds, of: seconds / 2) }
        }
        RunLoop.main.add(timer, forMode: .common)
        app.run()
    }

case "translate":
    // ears translate FROM TO TEXT: what the Mac's translator makes of a text, as a dictation
    // would get it ("es en 'hola'"). Prints the text unchanged when it is not in FROM.
    guard arguments.count >= 4 else { print("usage: ears translate FROM TO TEXT   (two-letter codes, e.g. es en)"); exit(64) }
    let from = arguments[1], to = arguments[2], text = arguments.dropFirst(3).joined(separator: " ")
    Task.detached {
        let state = await Translator.readiness(from: from, to: to)
        guard state == .ready else { print("NOT_READY: \(state)"); exit(3) }
        let result = await Translator.translate(text, from: from, to: to)
        print(result ?? text)
        exit(0)
    }
    RunLoop.main.run()

case "react":
    // ears react EVENT [--no-sound] [--no-notch]: what this Mac does for a reaction, to hear
    // and see it. Nothing is asked of Claude or of a droid.
    let event = arguments.dropFirst().first ?? "done"
    MainActor.assumeIsolated {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        let reactions = MacReactions(dataHome: dataHome)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) {
            reactions.demo(event, sound: !arguments.contains("--no-sound"), notch: !arguments.contains("--no-notch"))
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 4.6) { exit(0) }
        app.run()
    }

case "check":
    let gate = DispatchSemaphore(value: 0)
    var microphone = false
    DispatchQueue.global().async {
        AVCaptureDevice.requestAccess(for: .audio) { microphone = $0; gate.signal() }
    }
    gate.wait()
    print(microphone ? "microphone: allowed"
                     : "MIC_DENIED: this terminal app may not use the microphone (System Settings > Privacy & Security > Microphone).")
    print(accessibilityAllowed(prompt: false) ? "accessibility: allowed (key and typing work)"
          : "ACCESSIBILITY_NEEDED: allow this terminal app under Privacy & Security > Accessibility for the key and for typing.")
    exit(microphone ? 0 : 3)

default:   // run
    let printOnly = arguments.contains("--print-only")
    guard printOnly || appMode || option("--handler") != nil else {
        print("ERROR: run needs --handler (or --print-only)")
        exit(64)
    }
    let app = NSApplication.shared
    // From a terminal: no Dock icon, never the active app. As an app: a normal Dock citizen.
    app.setActivationPolicy(appMode ? .regular : .accessory)
    app.delegate = appDelegate
    // How the ears are set up. The core works by these, saves what the menu changes to the
    // settings file (--config), and picks up changes made to that file while running.
    let handler = option("--handler") ?? ""
    let options = EarsOptions(
        names: (option("--names") ?? "").split(separator: ",").map(String.init),
        wake: (option("--wake") ?? "on") != "off",
        press: option("--mode") ?? "hybrid",
        pause: max(0.8, Double(option("--pause") ?? "2.5") ?? 2.5),
        maxLength: max(30, Double(option("--max") ?? "1200") ?? 1200),
        quiet: option("--quiet") ?? "mute",
        pasteElsewhere: (option("--other") ?? "paste") != "off",
        ownMode: !handler.isEmpty && !printOnly,
        printOnly: printOnly,
        key: option("--key") ?? "right_option",
        model: SpeechModel.named(option("--model")).id,
        settingsPath: option("--config"),
        replacementsPath: option("--replacements"),
        historyPath: option("--history"))
    let ears = Ears(options: options, handler: handler, port: Int(option("--port") ?? "8377") ?? 8377)
    appDelegate.ears = ears
    speechModelName = ears.speechModel.name + " · on this Mac"
    ears.mediaHelper = (option("--media") ?? "").split(separator: ",").map(String.init)
    if ears.mediaHelper.count != 2 { ears.mediaHelper = [] }
    // Never leave the Mac muted behind us.
    signal(SIGINT) { _ in SystemSound.restore(); exit(0) }
    signal(SIGTERM) { _ in SystemSound.restore(); exit(0) }
    atexit { SystemSound.restore() }
    if appMode && setupWanted {
        // The setup window asks for the microphone itself and starts the ears when it may.
        DispatchQueue.main.async { installMainMenu(ears: nil); ears.openSetup() }
    } else { AVCaptureDevice.requestAccess(for: .audio) { allowed in
        DispatchQueue.main.async {
            guard allowed else {
                print("MIC_DENIED: this app may not use the microphone. Allow it in System Settings > Privacy & Security > Microphone.")
                if appMode {
                    let alert = NSAlert()
                    alert.messageText = "Droid Ears cannot use the microphone"
                    alert.informativeText = "Allow Droid Ears under System Settings > Privacy & Security > Microphone, then open it again."
                    NSApp.activate(ignoringOtherApps: true)
                    alert.runModal()
                }
                exit(3)
            }
            ears.start(keyName: option("--key") ?? "right_option")
        }
    } }
    // `droidctl start` asks the running app to start the droid service with this signal: a
    // terminal often has no Bluetooth permission of its own, the app does.
    signal(SIGUSR1, SIG_IGN)
    let droidStart = DispatchSource.makeSignalSource(signal: SIGUSR1, queue: .main)
    droidStart.setEventHandler { if appMode { ears.droid.start() } }
    droidStart.resume()
    // Whether this Mac has a droid was never said (a copy from before the switch existed):
    // shown once where the switch is. Until it is switched on there is none, and nothing of
    // the droid starts.
    if appMode && !setupWanted && SettingsFile(path: dataHome + "/config").get(key: "droid") == nil {
        DispatchQueue.main.asyncAfter(deadline: .now() + 2) { askAboutTheDroid(ears) }
    }
    // A copy from before the two plugins left the old one in Claude Code; the droid may have
    // been switched on or off since. Profiles that have something of this app are put right.
    if appMode && !setupWanted { DispatchQueue.main.asyncAfter(deadline: .now() + 4) { EarsPlugins.putRight() } }
    app.run()
}
