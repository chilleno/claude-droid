import AppKit
import QuartzCore

/// A window that grows out of the notch and goes back into it. The window itself changes
/// size — from the notch's own width and height to the size of what it shows — and what it
/// shows stays put behind it, pinned to the top edge, so it is uncovered rather than
/// stretched. (Growing the content inside a window that is already full-size did not move
/// at all in a window that never has the keyboard.)
final class NotchWindow {
    let panel: NSPanel
    private let clip = NSView()
    private let content: NSView
    private var closing = false
    /// What it is asked to be right now; an animation on its way there is not started again.
    private var target = NSRect.zero

    /// `clicks`: the content takes clicks; without, they go through to what is underneath.
    init(content: NSView, clicks: Bool, title: String = "") {
        self.content = content
        panel = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 200, height: 32),
                        styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
        panel.title = title
        panel.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.mainMenuWindow)) + 2)
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary]
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = false
        panel.hidesOnDeactivate = false
        panel.ignoresMouseEvents = !clicks
        panel.becomesKeyOnlyIfNeeded = true
        // The shape: black, square at the top where it meets the screen's edge, round below.
        clip.wantsLayer = true
        clip.layer?.backgroundColor = Theme.notchNS.cgColor
        clip.layer?.cornerRadius = 20
        clip.layer?.maskedCorners = [.layerMinXMinYCorner, .layerMaxXMinYCorner]
        clip.layer?.masksToBounds = true
        clip.autoresizingMask = [.width, .height]
        panel.contentView = clip
        clip.addSubview(content)
    }

    var isVisible: Bool { panel.isVisible && !closing }

    private static var still: Bool { NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }

    /// The notch itself, as a rectangle at the top of the screen.
    private func notchRect(_ screen: NSScreen) -> NSRect {
        let notch = TopOfScreen.notch(screen)
        return NSRect(x: screen.frame.midX - notch.wide / 2, y: screen.frame.maxY - notch.tall, width: notch.wide, height: notch.tall)
    }

    /// Keep the content at its full size, centred and against the top edge, whatever size
    /// the window has at the moment.
    private func pin(_ size: NSSize) {
        content.autoresizingMask = [.minXMargin, .maxXMargin, .minYMargin]
        content.frame = NSRect(x: (clip.bounds.width - size.width) / 2, y: clip.bounds.height - size.height,
                               width: size.width, height: size.height)
    }

    private func animate(to frame: NSRect, seconds: Double, bounce: Bool, then: @escaping () -> Void = {}) {
        if NotchWindow.still { panel.setFrame(frame, display: true); then(); return }
        NSAnimationContext.runAnimationGroup({ context in
            context.duration = seconds
            // Out: fast, a little past the end and back. In: plain.
            context.timingFunction = bounce ? CAMediaTimingFunction(controlPoints: 0.3, 1.18, 0.4, 1)
                                            : CAMediaTimingFunction(name: .easeIn)
            panel.animator().setFrame(frame, display: true)
        }, completionHandler: then)
    }

    /// What it shows comes in a moment after the shape starts to grow, and goes first.
    private func fade(to alpha: CGFloat, seconds: Double, after: Double = 0) {
        if NotchWindow.still { content.alphaValue = alpha; return }
        DispatchQueue.main.asyncAfter(deadline: .now() + after) { [weak self] in
            guard let self else { return }
            // Closed again meanwhile: stay faded out.
            if alpha > 0, self.closing { return }
            NSAnimationContext.runAnimationGroup { context in
                context.duration = seconds
                self.content.animator().alphaValue = alpha
            }
        }
    }

    /// Show the content at this size on this screen: out of the notch when it was away, and
    /// smoothly to the new size when it was there already.
    func open(on screen: NSScreen, size: NSSize) {
        let full = NSRect(x: screen.frame.midX - size.width / 2, y: screen.frame.maxY - size.height, width: size.width, height: size.height)
        if panel.isVisible, !closing, target == full { return }
        let fresh = !panel.isVisible || closing
        closing = false
        target = full
        if fresh {
            panel.setFrame(notchRect(screen), display: false)
            pin(size)
            content.alphaValue = 0
            panel.orderFrontRegardless()
            animate(to: full, seconds: 0.55, bounce: true)
            fade(to: 1, seconds: 0.25, after: 0.14)
        } else {
            pin(size)
            animate(to: full, seconds: 0.18, bounce: false)
        }
    }

    /// Back into the notch, then away.
    func close() {
        guard panel.isVisible, !closing else { return }
        closing = true
        target = .zero
        let screen = panel.screen ?? NSScreen.main
        guard let screen else { panel.orderOut(nil); closing = false; return }
        fade(to: 0, seconds: 0.12)
        animate(to: notchRect(screen), seconds: 0.30, bounce: false) { [weak self] in
            guard let self, self.closing else { return }
            self.panel.orderOut(nil)
            self.closing = false
        }
    }
}
