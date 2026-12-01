import AppKit

/// Show a dialog where it belongs. When it was asked for from a window that is on screen,
/// it comes down from that window's title bar: only that window waits, the rest of the app
/// goes on, and nothing is pulled in front of what the user is doing. With no such window
/// (asked from the menu bar, or the window was closed meanwhile) it is a dialog of its own.
/// `then` gets true for the first button.
func present(_ alert: NSAlert, on window: NSWindow?, then: @escaping (Bool) -> Void = { _ in }) {
    if let window, window.isVisible, !window.isMiniaturized {
        // One sheet at a time: a second one would queue behind the first, unseen.
        if let open = window.attachedSheet { window.endSheet(open, returnCode: .abort) }
        alert.beginSheetModal(for: window) { then($0 == .alertFirstButtonReturn) }
    } else {
        NSApp.activate(ignoringOtherApps: true)
        then(alert.runModal() == .alertFirstButtonReturn)
    }
}
