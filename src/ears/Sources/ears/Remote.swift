import AppKit
import DroidCore
import Foundation

/// Droid Ears' side of the network: takes questions and notices from computers running Droid
/// Link (the core's receiver), and announces this Mac on the home network so that Droid Link
/// can list it. On only while "Receive from other computers" is on.
final class RemoteReceiving: NSObject, NetServiceDelegate {
    private let node = RemoteNode()
    private var service: NetService?
    /// "Paired with Mac mini." and the like, for the Settings window.
    var onNews: (String) -> Void = { _ in }
    private var newsTimer: Timer?

    var isOn: Bool { node.port() != 0 }

    /// Switch receiving on or off. Answers "" or what went wrong.
    @discardableResult
    func set(_ on: Bool) -> String {
        if !on {
            node.stopReceiving()
            service?.stop(); service = nil
            newsTimer?.invalidate(); newsTimer = nil
            print("REMOTE: not receiving")
            return ""
        }
        // The usual port; when it is taken, any free one (Droid Link finds it through Bonjour).
        var problem = node.startReceiving(port: 8378)
        if !problem.isEmpty { problem = node.startReceiving(port: 0) }
        guard problem.isEmpty else { print("REMOTE: cannot listen: \(problem)"); return problem }
        let announce = NetService(domain: "local.", type: "_claudedroid._tcp.", name: remoteComputerName(), port: Int32(node.port()))
        announce.delegate = self
        announce.publish()
        service = announce
        newsTimer?.invalidate()
        newsTimer = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in
            guard let self else { return }
            for line in self.node.news() { print("REMOTE: \(line)"); self.onNews(line) }
        }
        print("REMOTE: receiving on port \(node.port()) as \(remoteComputerName())")
        return ""
    }

    /// A new pairing code for one computer, usable once for two minutes.
    func openPairing() -> String { node.openPairing() }
    func closePairing() { node.closePairing() }

    func netServiceDidNotPublish(_ sender: NetService, errorDict: [String: NSNumber]) {
        print("REMOTE: could not announce this Mac on the network: \(errorDict)")
    }
}
