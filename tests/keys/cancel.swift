// Check R1: tapping the push-to-talk key starts a recording and Esc twice cancels it.
// Presses simulated keys, so the app must be running and you must not be mid-dictation.
// While the recording runs Esc belongs to Droid Ears, so the two presses reach no other app.
// usage: swift cancel.swift KEY LOGFILE PID   KEY: right_command | right_option | right_control | right_shift
import AppKit
import ApplicationServices
import Foundation

let keys: [String: (CGKeyCode, UInt64)] = [
    "right_command": (54, CGEventFlags.maskCommand.rawValue | 0x10),
    "right_option": (61, CGEventFlags.maskAlternate.rawValue | 0x40),
    "right_control": (62, CGEventFlags.maskControl.rawValue | 0x2000),
    "right_shift": (60, CGEventFlags.maskShift.rawValue | 0x04),
]
let arguments = CommandLine.arguments
guard arguments.count == 4, let pid = Int32(arguments[3]), let (code, flags) = keys[arguments[1]] else {
    print("SKIP key \(arguments.count > 1 ? arguments[1] : "?") cannot be simulated"); exit(2)
}
guard AXIsProcessTrusted() else { print("SKIP this program may not send keys (Accessibility)"); exit(2) }
let logPath = arguments[2]
func logSize() -> Int { (try? FileManager.default.attributesOfItem(atPath: logPath)[.size] as? Int) ?? 0 }
func logSince(_ offset: Int) -> String {
    guard let handle = FileHandle(forReadingAtPath: logPath) else { return "" }
    handle.seek(toFileOffset: UInt64(offset))
    return String(data: handle.readDataToEndOfFile(), encoding: .utf8) ?? ""
}

let source = CGEventSource(stateID: .hidSystemState)
func tapKey() {
    for down in [true, false] {
        let event = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: down)!
        event.type = .flagsChanged
        event.flags = down ? CGEventFlags(rawValue: flags) : []
        event.post(tap: .cghidEventTap)
        usleep(80_000)
    }
}
func escape() {
    for down in [true, false] {
        CGEvent(keyboardEventSource: source, virtualKey: 53, keyDown: down)!.post(tap: .cghidEventTap)
        usleep(20_000)
    }
}

let before = logSize()
tapKey()                       // a short tap latches the recording on
// Only press Esc if the recording really started; otherwise the Esc would land in the app in
// front. The sign is the dictation box on screen: the app's one window above the normal layer.
// (The log says nothing at the start of a recording when no sound had to be muted or paused.)
func boxOnScreen() -> Bool {
    let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
    return windows.contains {
        ($0[kCGWindowOwnerPID as String] as? Int32) == pid && (($0[kCGWindowLayer as String] as? Int) ?? 0) > 0
    }
}
// Give a busy Mac up to 6 s to show it, then let the recording run a moment.
var shown = false
for _ in 0..<30 where !shown { usleep(200_000); shown = boxOnScreen() }
guard shown else { print("FAIL the key tap started no recording (no dictation box on screen after 6 s)"); exit(1) }
sleep(1)
escape()
usleep(800_000)
escape()
sleep(2)
let after = logSince(before)
if after.contains("(cancelled)") { print("PASS tap, Esc, Esc cancelled the recording"); exit(0) }
// Never leave a recording running unnoticed. A second tap would paste what was heard into the
// window in front, so say so instead and let the person cancel it.
print(boxOnScreen() ? "FAIL Esc twice did not cancel — A RECORDING IS STILL RUNNING, cancel it by hand"
                    : "FAIL no \"(cancelled)\" in the log after Esc twice")
exit(1)
