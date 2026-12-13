import AVFoundation
import AppKit
import Carbon.HIToolbox
import CoreAudio
import FluidAudio
import AppCore
import Foundation

/// The menu bar icon: history, copy the last transcription, quit.
final class MenuBar: NSObject, NSMenuDelegate {
    /// Keys offered in the menu: (config name, label).
    static let keys: [(String, String)] = [
        ("right_option", "Right Option ⌥"), ("right_command", "Right Command ⌘"),
        ("right_control", "Right Control ⌃"), ("right_shift", "Right Shift ⇧"), ("fn", "Fn / Globe"),
        ("f5", "F5"), ("f6", "F6"), ("f13", "F13"), ("f14", "F14"), ("f15", "F15"),
        ("f16", "F16"), ("f17", "F17"), ("f18", "F18"), ("f19", "F19"),
        ("none", "No key"),
    ]
    static let pauses: [Double] = [1.5, 2.5, 3.5, 5, 8]
    static let quiets: [(String, String)] = [
        ("mute", "Mute the Mac's sound"), ("pause", "Pause what is playing"), ("off", "Leave the sound alone"),
    ]
    private let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    private let history: HistoryFile
    private let window: HistoryWindow
    private unowned let ears: Ears

    init(history: HistoryFile, window: HistoryWindow, ears: Ears) {
        self.history = history; self.window = window; self.ears = ears
        super.init()
        item.button?.image = NSImage(systemSymbolName: "waveform", accessibilityDescription: "Droid ears")
        if item.button?.image == nil { item.button?.title = "ears" }
        item.menu = buildMenu()
    }

    private func add(_ menu: NSMenu, _ title: String, _ action: Selector?, id: String? = nil,
                     value: Any? = nil) -> NSMenuItem {
        let entry = NSMenuItem(title: title, action: action, keyEquivalent: "")
        entry.target = action == nil ? nil : self
        entry.isEnabled = action != nil
        if let id { entry.identifier = NSUserInterfaceItemIdentifier(id) }
        entry.representedObject = value
        menu.addItem(entry)
        return entry
    }

    /// The ears' menu. The same entries serve the menu bar icon, the Dock icon and the app's
    /// own menu bar; each gets its own copy, brought up to date whenever it opens.
    func buildMenu(forDock: Bool = false) -> NSMenu {
        let menu = NSMenu(title: "Ears")
        menu.delegate = self
        menu.autoenablesItems = false
        _ = add(menu, "", #selector(showUpdate), id: "update")
        _ = add(menu, "", nil, id: "summary")
        _ = add(menu, "", #selector(openModels), id: "model")
        menu.addItem(.separator())
        _ = add(menu, "⚠︎ Key is blocked — allow Accessibility…", #selector(fixAccessibility), id: "blocked")
        _ = add(menu, "", #selector(toggleRecording), id: "record")
        menu.addItem(.separator())
        _ = add(menu, "", #selector(toggleWake), id: "wake")
        menu.addItem(.separator())
        _ = add(menu, "Voice history…", #selector(openHistory))
        _ = add(menu, "Copy last transcription", #selector(copyLast))
        if appMode { _ = add(menu, "", #selector(openAttention), id: "attention") }
        if appMode { _ = add(menu, "Pending…", #selector(openPending), id: "pending") }
        _ = add(menu, "Claude sessions…", #selector(openSessions))
        if appMode { _ = add(menu, "My devices…", #selector(openDevices)) }
        if appMode {
            menu.addItem(.separator())
            _ = add(menu, "", nil, id: "droid")
            _ = add(menu, "Droid controls…", #selector(openControls))
            _ = add(menu, "What the droid sees…", #selector(openDroidView))
            _ = add(menu, "", #selector(toggleDroid), id: "droidToggle")
        }
        menu.addItem(.separator())
        _ = add(menu, "Notices…", #selector(openNotifications))
        _ = add(menu, "Settings…", #selector(openSettings))
        if appMode {
            _ = add(menu, "Setup…", #selector(openSetup))
            _ = add(menu, "Restart Droid Ears", #selector(restart))
        }
        if !forDock {   // the Dock adds its own Quit
            _ = add(menu, appMode ? "Quit Droid Ears" : "Turn ears off", #selector(quit))
        }
        refresh(menu)
        return menu
    }

    func menuNeedsUpdate(_ menu: NSMenu) { refresh(menu) }

    /// Bring titles and check marks in line with the current settings.
    func refresh(_ menu: NSMenu) {
        func entry(_ id: String) -> NSMenuItem? { menu.items.first { $0.identifier?.rawValue == id } }
        let label = MenuBar.keys.first { $0.0 == ears.keyName }?.1 ?? ears.keyName
        var parts: [String] = []
        if ears.keyName != "none" {
            parts.append(ears.keyWatched ? "key \(label)" : "key \(label) (blocked — allow Accessibility)")
        }
        if ears.listening { parts.append("say “\(ears.names[0])”") }
        entry("summary")?.title = "Ears on — " + (parts.isEmpty ? "start from this menu" : parts.joined(separator: ", "))
        if let line = entry("droid") {
            line.title = "Droid: " + ears.droid.state
            entry("droidToggle")?.title = ears.droid.running ? "Stop droid service" : "Start droid service"
            ears.droid.check { [weak self, weak menu] in
                guard let self, let menu else { return }
                line.title = "Droid: " + self.ears.droid.state
                menu.items.first { $0.identifier?.rawValue == "droidToggle" }?.title =
                    self.ears.droid.running ? "Stop droid service" : "Start droid service"
            }
        }
        if let offer = ears.updates?.offer {
            entry("update")?.title = "⬆︎ Droid Ears \(offer.version) is available…"
            entry("update")?.isHidden = false
        } else { entry("update")?.isHidden = true }
        if let pending = entry("pending") {
            // How many questions and permissions wait, of every session.
            let count = ears.asks.waiting().count
            pending.title = count == 0 ? "Pending — nothing waits…" : "Pending — \(count) waiting…"
        }
        if let attention = entry("attention") {
            // At once what the asks alone say; the sessions (which ask `ps`) are counted off
            // the main thread, and the title follows.
            func title(_ count: Int) -> String { count == 0 ? "Attention — nothing needs you…" : "Attention — \(count) need\(count == 1 ? "s" : "") you…" }
            if attention.title.isEmpty { attention.title = title(Set(ears.asks.waiting().map { $0.session.cwd + "/" + $0.session.title }).count) }
            ears.attentionWindow.count { [weak attention] count in attention?.title = title(count) }
        }
        entry("model")?.title = "Speech model: \(ears.speechModel.name)…"
        entry("blocked")?.isHidden = !appMode || Hotkey.allowed
        entry("record")?.title = ears.phase == .recording ? "Stop and paste" : "Start recording"
        entry("record")?.isEnabled = ears.phase != .finishing
        entry("wake")?.title = "Start by saying “\(ears.names.first ?? "the name")”"
        entry("wake")?.state = ears.listening ? .on : .off
        entry("wake")?.isEnabled = !ears.names.isEmpty
    }

    @objc func fixAccessibility() { ears.explainAccessibility() }
    @objc func toggleRecording() { ears.toggleFromMenu() }
    @objc func toggleWake() { ears.setWake(!ears.wake) }
    @objc func openHistory() { window.show() }
    @objc func openSessions() { ears.sessionsWindow.show() }
    @objc func openPending() { ears.pendingWindow.show() }
    @objc func openAttention() { ears.attentionWindow.show() }
    @objc func openDroidView() { ears.droidViewWindow.show() }
    @objc func openDevices() { ears.devicesWindow.show() }
    @objc func openSettings() { ears.openSettings() }
    @objc func openNotifications() { ears.openSettings(tab: SettingsTab.notices) }
    @objc func openSetup() { ears.openSetup(step: 0) }
    @objc func openModels() { ears.openSetup(step: 3) }
    @objc func openControls() { ears.droid.openControls() }
    @objc func toggleDroid() { if ears.droid.running { ears.droid.stop() } else { ears.droid.start() } }
    @objc func showUpdate() { ears.updates?.showOffer() }
    @objc func copyLast() { if let last = history.items().last { copyToClipboard(last.text) } }
    @objc func restart() { SystemSound.restore(); restartApp() }
    @objc func quit() { exit(0) }
}

/// Edit menu, so Cmd-C / Cmd-V / Cmd-A work in the history window (the app has no other menus).
/// The app's own menu bar (seen when one of its windows is in front): the app menu, Edit so
/// that Copy and Paste work in the history window, and — as an app — the ears' settings.
func installMainMenu(ears menuBar: MenuBar?) {
    let main = NSMenu()
    if appMode {
        let holder = NSMenuItem()
        main.addItem(holder)
        let app = NSMenu()
        if let menuBar {
            let settings = app.addItem(withTitle: "Settings…", action: #selector(MenuBar.openSettings), keyEquivalent: ",")
            settings.target = menuBar
            app.addItem(.separator())
        }
        app.addItem(withTitle: "Hide Droid Ears", action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        app.addItem(.separator())
        app.addItem(withTitle: "Quit Droid Ears", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        holder.submenu = app
    }
    let holder = NSMenuItem()
    main.addItem(holder)
    let edit = NSMenu(title: "Edit")
    edit.addItem(withTitle: "Cut", action: #selector(NSText.cut(_:)), keyEquivalent: "x")
    edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
    edit.addItem(withTitle: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
    edit.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
    if let menuBar {
        // ⌘F anywhere in the app: the history, with the cursor in its search field.
        edit.addItem(.separator())
        let find = edit.addItem(withTitle: "Find in Voice History", action: #selector(MenuBar.openHistory), keyEquivalent: "f")
        find.target = menuBar
    }
    holder.submenu = edit
    if appMode, let menuBar {
        let settings = NSMenuItem()
        main.addItem(settings)
        settings.submenu = menuBar.buildMenu(forDock: true)
        // A menu of its own for the droid, with shortcuts that work in every window of the app.
        let droidHolder = NSMenuItem()
        main.addItem(droidHolder)
        let droid = NSMenu(title: "Droid")
        let controls = droid.addItem(withTitle: "Droid Controls", action: #selector(MenuBar.openControls), keyEquivalent: "d")
        controls.target = menuBar
        let history = droid.addItem(withTitle: "Voice History", action: #selector(MenuBar.openHistory), keyEquivalent: "y")
        history.target = menuBar
        let sessions = droid.addItem(withTitle: "Claude Sessions", action: #selector(MenuBar.openSessions), keyEquivalent: "j")
        sessions.target = menuBar
        droidHolder.submenu = droid
    }
    if appMode {
        // The standard Window menu: every window of the app is listed, ⌘` cycles through
        // them, ⌘W closes and ⌘M minimizes the one in front.
        let windowHolder = NSMenuItem()
        main.addItem(windowHolder)
        let window = NSMenu(title: "Window")
        window.addItem(withTitle: "Close", action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")
        window.addItem(withTitle: "Minimize", action: #selector(NSWindow.performMiniaturize(_:)), keyEquivalent: "m")
        window.addItem(withTitle: "Zoom", action: #selector(NSWindow.performZoom(_:)), keyEquivalent: "")
        window.addItem(.separator())
        window.addItem(withTitle: "Bring All to Front", action: #selector(NSApplication.arrangeInFront(_:)), keyEquivalent: "")
        windowHolder.submenu = window
        NSApp.windowsMenu = window
    }
    NSApp.mainMenu = main
}
