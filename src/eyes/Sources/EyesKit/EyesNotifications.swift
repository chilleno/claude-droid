import AppCore
import Foundation

// MARK: notifications, while the app is not in front
//
// In front, the app hears everything over its connection to the Mac. Once it is not, iOS
// stops it, and what Claude did reaches the phone as a notification the Mac sends through
// Apple. The app gives the Mac the address Apple gave it, and a tap on a notification opens
// what it was about. Asking iOS for permission and for the address is the app's (UIKit);
// this part is the same on the pretend phone.

extension Eyes {
    /// Where Apple delivers notifications to this app: Apple's token, as hex, and whether the
    /// app was built for Apple's development service. The Mac keeps it for this phone.
    public func setPushToken(_ token: String, sandbox: Bool) { link.pushToken(token: token, sandbox: sandbox) }

    /// A notification was tapped: the question it was about comes on the card (now, or as
    /// soon as the Mac sends it after connecting); else that session's conversation opens.
    public func openFromNotification(session: String, ask: String) {
        if !ask.isEmpty {
            tappedAsk = (ask, Date())
            if model.asks.contains(where: { $0.id == ask }) { showTappedAsk() }
            return
        }
        guard !session.isEmpty else { return }
        model.newOpen = false
        model.attentionOpen = false
        model.picked = session
        model.sessionsOpen = true
    }

    /// The question tapped in a notification, once it is on this phone: on the card, in
    /// front of the sessions sheet. A tap of long ago is forgotten (it was answered elsewhere).
    func showTappedAsk() {
        guard let (id, at) = tappedAsk else { return }
        if Date().timeIntervalSince(at) > 30 { tappedAsk = nil; return }
        guard model.asks.contains(where: { $0.id == id }) else { return }
        tappedAsk = nil
        model.opened = id
        model.asksAside = false
        // The Attention screen would cover the card.
        model.attentionOpen = false
        if !busyInSessions { model.sessionsOpen = false }
    }
}
