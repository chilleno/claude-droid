import Foundation
import ServiceManagement

// MARK: open at login

/// Whether macOS opens this app when the user logs in. macOS keeps the answer (it is also
/// shown, and can be switched off, under System Settings > General > Login Items), so it is
/// asked each time and never copied into the settings file.
public enum LoginItem {
    public static var on: Bool { SMAppService.mainApp.status == .enabled }

    /// Nil when done; else why not, in words for the user. `app`: the app's name, as the
    /// user sees it in System Settings.
    public static func set(_ wanted: Bool, app: String) -> String? {
        do {
            if wanted { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() }
        } catch {
            if on == wanted { return nil }
            return error.localizedDescription
        }
        if wanted, SMAppService.mainApp.status == .requiresApproval {
            return "macOS wants you to allow it first: System Settings > General > Login Items, switch on \(app)."
        }
        return nil
    }
}
