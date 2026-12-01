// Check R2: while nothing is being recorded, Esc is not taken by Droid Ears.
// Sends one real Esc and watches for it further down the line. That Esc also reaches the
// app in front — run this only when an Esc there does no harm.
// usage: swift escape-idle.swift
import ApplicationServices
import Foundation

guard AXIsProcessTrusted() else { print("SKIP this program may not send keys (Accessibility)"); exit(2) }
var seen = false
let mask = CGEventMask(1 << CGEventType.keyDown.rawValue)
let callback: CGEventTapCallBack = { _, _, event, info in
    if event.getIntegerValueField(.keyboardEventKeycode) == 53 {
        info!.assumingMemoryBound(to: Bool.self).pointee = true
    }
    return Unmanaged.passUnretained(event)
}
guard let tap = CGEvent.tapCreate(tap: .cgSessionEventTap, place: .tailAppendEventTap, options: .listenOnly,
                                  eventsOfInterest: mask, callback: callback, userInfo: &seen) else {
    print("SKIP cannot watch the keyboard from here"); exit(2)
}
CFRunLoopAddSource(CFRunLoopGetCurrent(), CFMachPortCreateRunLoopSource(nil, tap, 0), .commonModes)
CGEvent.tapEnable(tap: tap, enable: true)
DispatchQueue.global().asyncAfter(deadline: .now() + 0.5) {
    let source = CGEventSource(stateID: .hidSystemState)
    for down in [true, false] {
        CGEvent(keyboardEventSource: source, virtualKey: 53, keyDown: down)!.post(tap: .cghidEventTap)
    }
}
DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) {
    print(seen ? "PASS Esc passed through while idle" : "FAIL Esc did not come through while idle")
    exit(seen ? 0 : 1)
}
CFRunLoopRun()
