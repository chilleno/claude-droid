import AppKit
import AppCore
import ClaudeSetup
import Foundation
import ServiceManagement

// MARK: update check

/// Looks for a newer Droid Ears: fetches the feed (a few lines of text at an address that is
/// a setting) and shows what the core makes of it. Nothing is downloaded or installed from
/// here — a newer version is offered as a link to open in the browser.
final class Updates {
    private unowned let ears: Ears
    private let settings = SettingsFile(path: dataHome + "/config")
    private var timer: Timer?
    private var checking = false
    /// A newer version the feed offered: (version, download address, what is new).
    private(set) var offer: (version: String, url: String, notes: String)?

    init(ears: Ears) { self.ears = ears }

    var version: String { Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0" }
    /// On unless switched off.
    var automatic: Bool { settings.get(key: "updates") != "off" }
    /// Where the feed is; empty when there is nowhere to ask.
    var feed: String {
        updateFeedAddress(setting: settings.get(key: "update_feed"),
                          builtIn: Bundle.main.object(forInfoDictionaryKey: "DroidUpdateFeed") as? String ?? "")
    }

    func setAutomatic(_ on: Bool) {
        ears.saveSetting("updates", on ? "on" : "off")
        if on { checkIfDue() }
    }

    /// Check a little after the app opened, then look every hour whether a day has gone by.
    func start() {
        DispatchQueue.main.asyncAfter(deadline: .now() + 20) { [weak self] in self?.checkIfDue() }
        timer = Timer.scheduledTimer(withTimeInterval: 3600, repeats: true) { [weak self] _ in self?.checkIfDue() }
    }

    private func checkIfDue() {
        let now = Date().timeIntervalSince1970
        guard updateDue(automatic: settings.get(key: "updates"), feed: feed,
                        last: settings.get(key: "update_last"), now: now) else { return }
        check(byHand: false)
    }

    /// Fetch the feed and act on it. By hand: always say how it went. Automatic: stay silent
    /// unless there is something newer, and then only the menu says so.
    func check(byHand: Bool, on window: NSWindow? = nil) {
        let address = feed
        guard let url = URL(string: address), !address.isEmpty else {
            if byHand {
                say(window, "There is nowhere to check yet",
                    "Droid Ears \(version) has no update address. When there is a place that offers new versions, type its address into “Update address” in Settings > General.")
            }
            return
        }
        guard !checking else { return }
        checking = true
        let setup = URLSessionConfiguration.ephemeral   // no cookies, nothing kept
        setup.timeoutIntervalForRequest = 15
        setup.timeoutIntervalForResource = 20
        setup.requestCachePolicy = .reloadIgnoringLocalCacheData
        let session = URLSession(configuration: setup)
        var request = URLRequest(url: url)
        request.setValue("Droid-Ears-update-check", forHTTPHeaderField: "User-Agent")
        session.dataTask(with: request) { [weak self] data, response, error in
            session.finishTasksAndInvalidate()
            let status = (response as? HTTPURLResponse)?.statusCode ?? 200
            var text: String?
            if error == nil, status == 200, let data, data.count <= 16 * 1024 { text = String(data: data, encoding: .utf8) }
            let problem = error?.localizedDescription ?? (status != 200 ? "the address answered \(status)" : "the answer is not a feed")
            DispatchQueue.main.async { self?.fetched(text, problem: problem, byHand: byHand, window: window) }
        }.resume()
    }

    private func fetched(_ text: String?, problem: String, byHand: Bool, window: NSWindow?) {
        checking = false
        guard let text else {
            print("update check failed: \(problem)")
            if byHand { say(window, "Could not check for updates", "Asked \(feed): \(problem).") }
            return
        }
        ears.saveSetting("update_last", String(Int(Date().timeIntervalSince1970)))
        switch updateJudge(current: version, feed: text) {
        case .current:
            offer = nil
            print("update check: \(version) is the newest")
            if byHand { say(window, "Droid Ears is up to date", "Version \(version) is the newest one.") }
        case .unreadable:
            print("update check failed: the answer is not a feed")
            if byHand { say(window, "Could not check for updates", "What \(feed) answered is not an update feed.") }
        case .newer(let newVersion, let url, let notes):
            offer = (newVersion, url, notes)
            print("update check: \(newVersion) is available")
            if byHand { showOffer(on: window) }
        }
    }

    /// Tell about the newer version and offer to open its download page.
    func showOffer(on window: NSWindow? = nil) {
        guard let offer else { return }
        let alert = NSAlert()
        alert.messageText = "Droid Ears \(offer.version) is available"
        alert.informativeText = (offer.notes.isEmpty ? "" : offer.notes + "\n\n")
            + "You have \(version). The download opens in your browser:\n\(offer.url)\n\nOpen the image, drag Droid Ears onto Applications and replace the old one. Your permissions and settings stay."
        alert.addButton(withTitle: "Download")
        alert.addButton(withTitle: "Later")
        present(alert, on: window) { download in
            if download, let url = URL(string: offer.url), url.scheme == "https" { NSWorkspace.shared.open(url) }
        }
    }

    private func say(_ window: NSWindow?, _ title: String, _ text: String) {
        let alert = NSAlert()
        alert.messageText = title
        alert.informativeText = text
        present(alert, on: window)
    }
}

// MARK: this app's plugin

/// The plugin Droid Ears adds to Claude Code, and the one it had before the project was
/// renamed.
let earsPlugin = ClaudePlugin(id: "claude-droid@claude-droid", replaces: [(id: "droid-depot@droid-depot", marketplace: "droid-depot")])
