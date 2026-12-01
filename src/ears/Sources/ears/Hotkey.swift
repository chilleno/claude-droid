import AVFoundation
import AppKit
import Carbon.HIToolbox
import CoreAudio
import FluidAudio
import Foundation

// MARK: the key

/// Watches one key system-wide (it only listens; the key still does what it always does).
final class Hotkey {
    static let modifiers: [String: (Int64, CGEventFlags)] = [
        "right_option": (61, .maskAlternate), "right_command": (54, .maskCommand),
        "right_control": (62, .maskControl), "right_shift": (60, .maskShift),
        "fn": (63, .maskSecondaryFn),
    ]
    static let functionKeys: [Int64] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111,
                                        105, 107, 113, 106, 64, 79, 80]   // f1 … f19

    var keyCode: Int64 = -1        // -1 = no key (Esc still cancels)
    var flag: CGEventFlags?        // set for a modifier key
    var isDown = false
    var onDown: () -> Void = {}
    var onUp: () -> Void = {}
    /// Esc was pressed. Return true to keep the key from the app in front.
    var onEscape: () -> Bool = { false }
    var tap: CFMachPort?
    /// Esc as a system hot key, held only while recording. Without Input Monitoring macOS
    /// hands the tap modifier keys (so the push-to-talk key works) but not ordinary presses
    /// like Esc. A registered hot key needs no permission, and the press goes to us alone:
    /// the app in front never sees it. Released as soon as the recording ends, so Esc works
    /// normally everywhere else.
    var escapeHotKey: EventHotKeyRef?
    var lastEscape = Date.distantPast
    static var handlerInstalled = false

    init?(name: String) {
        guard set(name: name) else { return nil }
    }

    /// Switch to another key. False (and no change) for a name that is not a key.
    @discardableResult
    func set(name: String) -> Bool {
        if name == "none" {
            keyCode = -1; flag = nil
        } else if let (code, flag) = Hotkey.modifiers[name] {
            keyCode = code; self.flag = flag
        } else if name.hasPrefix("f"), let number = Int(name.dropFirst()), (1...19).contains(number) {
            keyCode = Hotkey.functionKeys[number - 1]; flag = nil
        } else {
            return false
        }
        isDown = false
        return true
    }

    /// macOS lets this process see the keyboard: Accessibility or Input Monitoring is granted.
    /// (A tap can be created without either — it then simply never hears a key.)
    static var allowed: Bool { AXIsProcessTrusted() || CGPreflightListenEventAccess() }

    /// Start (or start again) watching the keyboard. False when macOS does not allow it.
    func start() -> Bool {
        if let tap { CGEvent.tapEnable(tap: tap, enable: false); CFMachPortInvalidate(tap); self.tap = nil }
        guard Hotkey.allowed else { return false }
        let mask = CGEventMask(1 << CGEventType.flagsChanged.rawValue | 1 << CGEventType.keyDown.rawValue
                               | 1 << CGEventType.keyUp.rawValue)
        let me = Unmanaged.passUnretained(self).toOpaque()
        // An active tap can keep Esc from the app in front while recording; it needs
        // Accessibility. With Input Monitoring alone we can only listen.
        guard let port = CGEvent.tapCreate(tap: .cgSessionEventTap, place: .headInsertEventTap,
                                           options: .defaultTap, eventsOfInterest: mask,
                                           callback: hotkeyCallback, userInfo: me)
                ?? CGEvent.tapCreate(tap: .cgSessionEventTap, place: .headInsertEventTap,
                                     options: .listenOnly, eventsOfInterest: mask,
                                     callback: hotkeyCallback, userInfo: me) else { return false }
        tap = port
        CFRunLoopAddSource(CFRunLoopGetMain(), CFMachPortCreateRunLoopSource(nil, port, 0), .commonModes)
        CGEvent.tapEnable(tap: port, enable: true)
        return true
    }

    /// Take Esc for ourselves (while recording) or give it back.
    func grabEscape(_ grab: Bool) {
        if grab {
            guard escapeHotKey == nil else { return }
            if !Hotkey.handlerInstalled {
                var spec = EventTypeSpec(eventClass: OSType(kEventClassKeyboard),
                                         eventKind: UInt32(kEventHotKeyPressed))
                InstallEventHandler(GetApplicationEventTarget(), { _, _, _ in
                    DispatchQueue.main.async { escapeHotKeyPressed?() }
                    return noErr
                }, 1, &spec, nil, nil)
                Hotkey.handlerInstalled = true
            }
            escapeHotKeyPressed = { [weak self] in self?.escape() }
            let id = EventHotKeyID(signature: OSType(0x44455343), id: 1)   // "DESC"
            var ref: EventHotKeyRef?
            if RegisterEventHotKey(UInt32(kVK_Escape), 0, id, GetApplicationEventTarget(), 0, &ref) == noErr {
                escapeHotKey = ref
            } else {
                print("    Esc: could not take the key (another app holds it)")
            }
        } else if let ref = escapeHotKey {
            UnregisterEventHotKey(ref)
            escapeHotKey = nil
        }
    }

    /// One Esc press, from whichever watcher saw it first (both may see the same press).
    @discardableResult
    func escape() -> Bool {
        if Date().timeIntervalSince(lastEscape) < 0.15 { return true }
        lastEscape = Date()
        return onEscape()
    }

    /// True when the event should not reach the app in front.
    func handle(_ type: CGEventType, _ event: CGEvent) -> Bool {
        if type == .tapDisabledByTimeout || type == .tapDisabledByUserInput {
            if let tap { CGEvent.tapEnable(tap: tap, enable: true) }
            return false
        }
        let code = event.getIntegerValueField(.keyboardEventKeycode)
        if type == .keyDown, code == 53 {
            if event.getIntegerValueField(.keyboardEventAutorepeat) != 0 { return false }
            return escape()
        }
        guard code == keyCode else { return false }
        var pressed = isDown
        if let flag {
            guard type == .flagsChanged else { return false }
            pressed = event.flags.contains(flag)
        } else if type == .keyDown {
            if event.getIntegerValueField(.keyboardEventAutorepeat) != 0 { return false }
            pressed = true
        } else if type == .keyUp {
            pressed = false
        } else {
            return false
        }
        guard pressed != isDown else { return false }
        isDown = pressed
        pressed ? onDown() : onUp()
        return false
    }
}

/// Set by the hotkey that holds Esc; the Carbon handler cannot capture context.
var escapeHotKeyPressed: (() -> Void)?

func hotkeyCallback(proxy: CGEventTapProxy, type: CGEventType, event: CGEvent,
                    info: UnsafeMutableRawPointer?) -> Unmanaged<CGEvent>? {
    // The tap lives on the main run loop, so this already runs on the main thread.
    if let info, Unmanaged<Hotkey>.fromOpaque(info).takeUnretainedValue().handle(type, event) { return nil }
    return Unmanaged.passUnretained(event)
}
