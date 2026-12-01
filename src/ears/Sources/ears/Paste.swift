import AVFoundation
import AppKit
import Carbon.HIToolbox
import CoreAudio
import FluidAudio
import Foundation

// MARK: typing into the focused window

/// Press a key (with Command when asked) as the keyboard would.
func press(_ key: CGKeyCode, command: Bool = false) {
    let source = CGEventSource(stateID: .combinedSessionState)
    for down in [true, false] {
        let event = CGEvent(keyboardEventSource: source, virtualKey: key, keyDown: down)
        if command { event?.flags = .maskCommand }
        event?.post(tap: .cghidEventTap)
        usleep(12000)
    }
}

func accessibilityAllowed(prompt: Bool) -> Bool {
    AXIsProcessTrustedWithOptions([kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: prompt] as CFDictionary)
}
