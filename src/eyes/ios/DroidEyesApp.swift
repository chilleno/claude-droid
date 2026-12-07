// Droid Eyes on an iPhone: the app around EyesKit. NOT BUILT YET — this Mac had no Xcode
// when it was written, so no compiler has seen this file. It belongs to the Xcode project
// that is still to be made (docs/IPHONE-PLAN.md); it is not part of the Swift package.
//
// What only an iPhone does, and EyesKit leaves to the app:
// - the screen stays on and dims itself (a phone on a stand, on its charger);
// - the battery and "is the app in front" are told to the Mac;
// - a sound when Claude wants to be heard.

#if os(iOS)
import AudioToolbox
import EyesKit
import SwiftUI
import UIKit

@main
struct DroidEyesApp: App {
    @Environment(\.scenePhase) private var phase
    private let eyes: Eyes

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
        eyes.start()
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
#endif
