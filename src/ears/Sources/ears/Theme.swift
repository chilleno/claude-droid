import AppKit
import SwiftUI

// MARK: the look, in one place

/// Every font and colour the views use that is a choice of this app. A view names what a
/// thing is ("a hint under a key"), not how big or which grey; the numbers are only here.
enum Theme {
    // MARK: text

    /// Sizes the system has a name for follow the system's text styles.
    static let body = Font.body
    /// One step down: the status line of a window, a note under a control.
    static let note = Font.callout
    /// The smallest text: a time, a ruler mark, a caption.
    static let tiny = Font.caption
    /// The small word under a key or beside a tab title.
    static let hint = Font.caption.weight(.medium)
    /// A line that counts down in the recording box.
    static let countdown = Font.caption.weight(.semibold)
    /// A small label in capitals or on a block of the timeline.
    static let label = Font.subheadline.weight(.semibold)
    /// The name of a row, a bank, a tab.
    static let rowTitle = Font.body.weight(.semibold)
    /// What a setup step found: "✓ Microphone allowed".
    static let status = Font.body.weight(.medium)
    /// A macro's steps as text.
    static let code = Font.system(.subheadline, design: .monospaced)
    /// The heading of a setup step.
    static let heading = Font.title.weight(.bold)

    // Sizes that are a design decision, with no system name.
    /// The words you said, in the history and in the setup's try-out.
    static let words = Font.system(size: 14)
    /// The words in the recording box.
    static let boxWords = Font.system(size: 14, weight: .medium)
    /// The arrow on a drive key.
    static let padGlyph = Font.system(size: 20, weight: .semibold)
    static let stop = Font.system(size: 15, weight: .heavy)

    // MARK: colours

    /// The recording box: level bars, countdown.
    static let boxAccent = Color(nsColor: .systemOrange)
    static let boxText = Color.white
    /// Droid Controls: what is on, what is playing.
    static let accent = Color.orange
    static let onAccent = Color.black
    static let connected = Color.green
    static let danger = Color.red
    /// The three states of a Claude session, as the Attention and Sessions windows show them.
    static let needsYou = Color.orange
    static let working = Color.secondary
    static let done = Color.green
    /// The dark panel Droid Controls is drawn on.
    static let panel = Color(red: 0.09, green: 0.10, blue: 0.12)
    static let panelNS = NSColor(red: 0.09, green: 0.10, blue: 0.12, alpha: 1)
    /// The Sessions window: what the user said, and what Claude said.
    static let saidByUser = Color.accentColor.opacity(0.14)
    static let saidByClaude = Color.primary.opacity(0.06)
    /// The droid that looks out of the top of the screen, and the shape it comes out of.
    static let notch = Color.black
    static let notchNS = NSColor.black
    static let notchText = Color.white
    static let droidDome = Color(white: 0.97)
    static let droidEyeRing = Color(red: 0.11, green: 0.22, blue: 0.62)
    static let droidEye = Color(red: 0.36, green: 0.72, blue: 0.98)
    /// A key or tab on the panel, and its edge.
    static let raised = Color.white.opacity(0.08)
    static let edge = Color.white.opacity(0.12)

    // The timeline.
    static let wheels = Color(red: 0.26, green: 0.52, blue: 0.96)
    static let head = Color(red: 0.62, green: 0.42, blue: 0.94)
    static let sound = Color(red: 0.24, green: 0.70, blue: 0.48)
    /// A block that breaks a rule.
    static let clash = Color(red: 0.86, green: 0.25, blue: 0.25)
    static let trackBed = Color.black.opacity(0.25)
    static let lane = Color.white.opacity(0.05)
    static let gridLine = Color.white.opacity(0.14)
    static let grip = Color.white.opacity(0.35)
}
