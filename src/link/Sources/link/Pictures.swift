import AppKit
import ClaudeSetup
import SwiftUI

/// Droid Link's window with made-up contents, drawn into a file: how it is looked at
/// without opening it, and what the checks compare.
enum Pictures {
    @MainActor static func draw(to file: String) -> Bool {
        _ = NSApplication.shared
        let model = LinkModel()
        model.receiver = "MacBook Pro"; model.reachable = true; model.last = "MacBook Pro answered the permission for Bash"
        model.found = [FoundMac(id: "MacBook Pro", name: "MacBook Pro", address: "macbook.local:8378")]
        model.chosen = "MacBook Pro"; model.myName = "Mac mini"; model.fingerprint = "3fa9-c1e2"
        model.claudeProgram = "/usr/local/bin/claude"
        model.profiles = [ProfileRow(id: "a", name: "~/.claude", removable: false, link: .installed),
                          ProfileRow(id: "b", name: "~/.claude-work", removable: false, link: .old)]
        let (width, height, scale) = (560, 860, 2)
        let size = NSSize(width: width, height: height)
        let host = NSHostingView(rootView: LinkView(model: model).frame(width: size.width, height: size.height).environment(\.colorScheme, .light))
        host.frame = NSRect(origin: .zero, size: size)
        let window = NSWindow(contentRect: host.frame, styleMask: [.borderless], backing: .buffered, defer: false)
        window.appearance = NSAppearance(named: .aqua)
        window.isReleasedWhenClosed = false
        // Never shown; it takes no mouse events and sits on the side of the screen the
        // pointer is not on, so that nothing is drawn as hovered.
        window.ignoresMouseEvents = true
        if let screen = NSScreen.main {
            let left = NSEvent.mouseLocation.x > screen.frame.midX
            window.setFrameOrigin(NSPoint(x: left ? screen.frame.minX : screen.frame.maxX - size.width, y: screen.frame.minY))
        }
        window.contentView = host
        host.layoutSubtreeIfNeeded()
        RunLoop.current.run(until: Date().addingTimeInterval(0.4))
        host.layoutSubtreeIfNeeded()
        guard let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: width * scale, pixelsHigh: height * scale, bitsPerSample: 8,
                                            samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0) else { return false }
        bitmap.size = size
        host.cacheDisplay(in: host.bounds, to: bitmap)
        window.contentView = nil
        guard let data = bitmap.representation(using: .png, properties: [:]) else { return false }
        return (try? data.write(to: URL(fileURLWithPath: file))) != nil
    }
}
