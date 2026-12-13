import AppCore
import Foundation

// MARK: pairing with a Mac, and finding Macs on the network (Bonjour)

extension Eyes {
    func pair() {
        let address: String
        if model.chosen == "typed" { address = model.typedAddress.trimmingCharacters(in: .whitespaces) }
        else if let mac = model.found.first(where: { $0.id == model.chosen }), !mac.address.isEmpty { address = mac.address }
        else { model.pairNote = "That Mac's address is not known yet; wait a moment or type it."; return }
        model.pairing = true
        model.pairNote = ""
        let (code, name) = (model.code, model.name)
        DispatchQueue.global().async { [weak self] in
            guard let self else { return }
            let result = self.link.pair(address: address, code: code, name: name)
            DispatchQueue.main.async {
                self.model.pairing = false
                self.model.code = ""
                self.model.pairNote = result.ok ? "" : "Not paired: \(result.text)"
                if result.ok { self.model.mac = result.text; self.onWantsNotifications() }
            }
        }
    }
}

extension Eyes: NetServiceBrowserDelegate, NetServiceDelegate {
    public func netServiceBrowser(_ browser: NetServiceBrowser, didFind service: NetService, moreComing: Bool) {
        services.append(service)
        service.delegate = self
        service.resolve(withTimeout: 5)
        if !model.found.contains(where: { $0.id == service.name }) {
            model.found.append(FoundMac(id: service.name, name: service.name, address: ""))
        }
        if model.chosen == nil, model.found.count == 1 { model.chosen = service.name }
    }

    public func netServiceBrowser(_ browser: NetServiceBrowser, didRemove service: NetService, moreComing: Bool) {
        model.found.removeAll { $0.id == service.name }
        services.removeAll { $0 == service }
    }

    public func netServiceDidResolveAddress(_ sender: NetService) {
        guard let host = sender.hostName, let index = model.found.firstIndex(where: { $0.id == sender.name }) else { return }
        let trimmed = host.hasSuffix(".") ? String(host.dropLast()) : host
        model.found[index].address = "\(trimmed):\(sender.port)"
        // A Mac of the paired one's name: where to look when the kept address does not
        // answer. Whether it is the paired Mac, the connection finds out.
        if sender.name == model.mac { link.seenAt(host: trimmed, port: UInt16(sender.port)) }
    }
}
