import AppKit
import EyesKit
import SwiftUI

// The pretend phone: Droid Eyes in a Mac window, for trying the whole path without a
// phone. `eyes-mac` opens the window; `eyes-mac --picture NAME FILE` draws one screen with
// made-up contents into a file; `eyes-mac --headless` runs without a window and says on
// standard output what the Mac asks of it (for the checks).
//
// EYES_HOME: its folder (default ~/.claude-droid/eyes-mac). EYES_NAME: its name.

let arguments = CommandLine.arguments.dropFirst()
let home = ProcessInfo.processInfo.environment["EYES_HOME"] ?? NSHomeDirectory() + "/.claude-droid/eyes-mac"
let platform = Platform(model: "Mac", defaultName: ProcessInfo.processInfo.environment["EYES_NAME"] ?? "Pretend phone",
                        battery: { (-1, false) }, front: { Pretend.front })

if arguments.first == "--picture" {
    let list = Array(arguments.dropFirst())
    exit(Pictures.draw(list.first ?? "", to: list.dropFirst().first ?? "") ? 0 : 1)
}
if arguments.first == "--selftest" { exit(SelfTest.run() ? 0 : 1) }
if arguments.first == "--headless" {
    Headless.run(home: home, platform: platform)
}

final class AppDelegate: NSObject, NSApplicationDelegate {
    var window: NSWindow?
    var eyes: Eyes?
    func applicationDidFinishLaunching(_ notification: Notification) {
        let eyes = Eyes(home: home, platform: platform, store: UserDefaults(suiteName: "local.claude-droid.eyes-mac") ?? .standard)
        eyes.onNotice = { NSSound.beep() }
        eyes.onAlarm = { NSSound(named: NSSound.Name("Sosumi"))?.play() }
        eyes.start()
        self.eyes = eyes
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 390, height: 760), styleMask: [.titled, .closable, .miniaturizable, .resizable],
                              backing: .buffered, defer: false)
        window.title = "Droid Eyes (pretend phone)"
        window.contentViewController = NSHostingController(rootView: EyesView(model: eyes.model))
        window.setContentSize(NSSize(width: 390, height: 760))
        window.center()
        window.makeKeyAndOrderFront(nil)
        self.window = window
    }
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}

let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.setActivationPolicy(.regular)
app.run()
