import AppKit
import CoreBluetooth
import DroidCore
import Foundation

// MARK: the droid service

/// The droid service — Bluetooth link, macros, reactions, the HTTP API and the control panel
/// page — runs inside this app, in the Rust core (`DroidHost`), under the app's own Bluetooth
/// permission. This class only starts and stops it and puts its state into words for the menu.
final class DroidService: DroidListener, @unchecked Sendable {
    let port: Int
    /// The core's droid service. The ears' core plays its reactions through it.
    let host: DroidHost
    /// What the last report said. Read and written on the main thread only.
    private(set) var running = false
    private(set) var state = "service off"
    /// Runs on the main thread whenever the core reported a change.
    var onChange: () -> Void = {}

    init(port: Int) {
        self.port = port
        host = DroidHost(port: UInt16(clamping: port))
    }

    /// The core reports a change, from its own thread.
    func droidChanged(status: DroidStatus) {
        DispatchQueue.main.async { self.apply(status); self.onChange() }
    }

    private func apply(_ status: DroidStatus) {
        running = status.state != .off
        state = DroidService.words(status.state)
    }

    /// The droid's state in words, for the menu and the Droid window.
    static func words(_ state: DroidState) -> String {
        switch state {
        case .off: return "service off"
        case .connected: return "connected"
        case .looking: return "looking for the droid (droid on, remote off)"
        case .bluetoothOff: return "Bluetooth is off on this Mac"
        case .waitingForBluetooth:
            // The core cannot tell a prompt that is still open from a refusal; macOS can.
            switch CBCentralManager.authorization {
            case .denied, .restricted:
                return "Bluetooth not allowed — System Settings > Privacy & Security > Bluetooth"
            default:
                return "waiting for Bluetooth permission…"
            }
        }
    }

    /// Ask how things are; `done` runs on the main queue once `running` and `state` are fresh.
    func check(_ done: @escaping () -> Void = {}) {
        DispatchQueue.global().async { [self] in
            let status = host.status()
            DispatchQueue.main.async { self.apply(status); done() }
        }
    }

    /// Start the service unless one is running already — here, or one started from a terminal.
    /// `then` runs on the main queue.
    func start(then: @escaping (Bool) -> Void = { _ in }) {
        DispatchQueue.global().async { [self] in
            let result = host.start(dataDir: dataHome, panelFile: (Bundle.main.resourcePath ?? "") + "/panel.html",
                                    listener: self)
            DispatchQueue.main.async { [self] in
                switch result {
                case .started:
                    print("DROID: service started (in this app, port \(port))")
                    check { then(true) }
                case .alreadyRunning:
                    print("DROID: a droid server is already running on port \(port); using it")
                    check { then(true) }
                case .failed(let reason):
                    print("DROID: cannot start the service: \(reason)")
                    explain("The droid service could not be started", reason)
                    then(false)
                }
            }
        }
    }

    /// Stop the service: motors first, then the Bluetooth link, then the port.
    func stop() {
        DispatchQueue.global().async { [self] in
            host.stop()
            DispatchQueue.main.async {
                self.running = false
                self.state = "service off"
                print("DROID: service stopped")
                self.onChange()
            }
        }
    }

    /// When the app quits: the same, and wait for it, so the droid is not left moving.
    func stopNow() {
        guard running else { return }
        host.stop()
    }

    /// The app's own window for driving the droid and playing its sounds; the service is
    /// started first when it is off.
    private lazy var controlsWindow = DroidWindow(service: self)
    func openControls() {
        controlsWindow.show()
        start { [self] _ in controlsWindow.show() }
    }

    /// The control panel in the browser, starting the service first when it is off.
    func openPanel() {
        start { [self] up in
            guard up, let url = URL(string: "http://127.0.0.1:\(port)/") else { return }
            NSWorkspace.shared.open(url)
        }
    }

    /// Let the droid react to the ears ("listening", "heard", "unheard"). Does nothing when
    /// no droid service is running.
    func react(_ event: String) { host.notify(event: event) }

    private func explain(_ title: String, _ text: String) {
        let alert = NSAlert()
        alert.messageText = title
        alert.informativeText = text
        present(alert, on: controlsWindow.window)
    }
}
