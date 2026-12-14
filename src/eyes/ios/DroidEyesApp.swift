// Droid Eyes on an iPhone: the app around EyesKit, built by the Xcode project beside this
// file (`bin/build eyes ios`). It is not part of the Swift package.
//
// What only an iPhone does, and EyesKit leaves to the app:
// - the screen stays on and dims itself (a phone on a stand, on its charger);
// - the battery and "is the app in front" are told to the Mac;
// - a sound when Claude wants to be heard, and a louder one with a buzz for an alarm;
// - notifications while the app is not in front: permission asked for, Apple's address for
//   them given to the Mac, a tap opening what it was about.

#if os(iOS)
import AudioToolbox
import EyesKit
import SwiftUI
import UIKit
import UserNotifications

@main
struct DroidEyesApp: App {
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var appDelegate
    @Environment(\.scenePhase) private var phase
    private let eyes: Eyes
    private let notifications: Notifications

    init() {
        UIDevice.current.isBatteryMonitoringEnabled = true
        let home = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("eyes").path
        let platform = Platform(
            model: UIDevice.current.userInterfaceIdiom == .pad ? "iPad" : "iPhone",
            defaultName: UIDevice.current.name,
            battery: { (UIDevice.current.batteryLevel, [.charging, .full].contains(UIDevice.current.batteryState)) },
            front: { UIApplication.shared.applicationState == .active })
        eyes = Eyes(home: home, platform: platform)
        eyes.onNotice = { AudioServicesPlaySystemSound(1007) }
        // An alarm of the home session: the alarm sound, with a buzz (an alert sound vibrates too).
        eyes.onAlarm = {
            AudioServicesPlayAlertSound(1005)
            UINotificationFeedbackGenerator().notificationOccurred(.warning)
        }
        // Set before launching ends: a tap that started the app is delivered to it.
        notifications = Notifications(eyes: eyes)
        UNUserNotificationCenter.current().delegate = notifications
        let eyes = eyes, notifications = notifications
        AppDelegate.onToken = { token in eyes.setPushToken(token, sandbox: Notifications.builtForDevelopment) }
        eyes.onWantsNotifications = { notifications.ask() }
        eyes.start()
        notifications.registerIfAllowed()
    }

    var body: some Scene {
        WindowGroup {
            EyesView(model: eyes.model)
                .persistentSystemOverlays(.hidden)
                .onAppear { UIApplication.shared.isIdleTimerDisabled = true }
        }
        .onChange(of: phase) { _, now in
            // In front: never sleep. Elsewhere: let the phone be a phone.
            UIApplication.shared.isIdleTimerDisabled = now == .active
        }
    }
}

/// Only UIKit's delegate is told Apple's address for this app's notifications.
final class AppDelegate: NSObject, UIApplicationDelegate {
    static var onToken: (String) -> Void = { _ in }

    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data) {
        AppDelegate.onToken(deviceToken.map { String(format: "%02x", $0) }.joined())
    }

    func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {
        // Without the Push Notifications capability in the app's profile there is no
        // address; the phone works as before, only without notifications.
        print("Droid Eyes: no notifications: \(error.localizedDescription)")
    }
}

/// Asking for notifications, and what a notification does when it comes or is tapped.
final class Notifications: NSObject, UNUserNotificationCenterDelegate {
    private let eyes: Eyes

    init(eyes: Eyes) { self.eyes = eyes }

    /// Asked once, at a moment the user expects it (paired, "Listen here"); later calls
    /// only fetch the address again.
    func ask() {
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]) { allowed, _ in
            if allowed { DispatchQueue.main.async { UIApplication.shared.registerForRemoteNotifications() } }
        }
    }

    /// At every start: Apple may have given the app a new address.
    func registerIfAllowed() {
        UNUserNotificationCenter.current().getNotificationSettings { settings in
            guard [.authorized, .provisional, .ephemeral].contains(settings.authorizationStatus) else { return }
            DispatchQueue.main.async { UIApplication.shared.registerForRemoteNotifications() }
        }
    }

    /// The app was built for Apple's development service: its profile (there is none in an
    /// App Store or TestFlight build) says "aps-environment: development". The Mac sends to
    /// the service the app was built for.
    static let builtForDevelopment: Bool = {
        guard let url = Bundle.main.url(forResource: "embedded", withExtension: "mobileprovision"),
              let data = try? Data(contentsOf: url), let text = String(data: data, encoding: .isoLatin1),
              let start = text.range(of: "<?xml"), let end = text.range(of: "</plist>", range: start.upperBound..<text.endIndex),
              let plist = try? PropertyListSerialization.propertyList(from: Data(text[start.lowerBound..<end.upperBound].utf8), format: nil) as? [String: Any],
              let entitlements = plist["Entitlements"] as? [String: Any] else { return false }
        return entitlements["aps-environment"] as? String == "development"
    }()

    /// One comes while the app is in front: the app shows it itself, while it is connected.
    func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification,
                                withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void) {
        let connected = eyes.model.there
        completionHandler(connected ? [] : [.banner, .list, .sound])
    }

    /// Tapped: the question it was about, or the session's conversation.
    func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
                                withCompletionHandler completionHandler: @escaping () -> Void) {
        let info = response.notification.request.content.userInfo
        let session = info["session"] as? String ?? "", ask = info["ask"] as? String ?? ""
        DispatchQueue.main.async { [eyes] in
            eyes.openFromNotification(session: session, ask: ask)
            completionHandler()
        }
    }
}
#endif
