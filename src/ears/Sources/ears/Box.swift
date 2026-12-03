import AppKit
import DroidCore
import Observation
import SwiftUI

// MARK: floating preview box

/// Loudness of the last moments, as five values the bars draw.
@Observable final class LevelMeter {
    var values = [Double](repeating: 0, count: 5)
    func push(_ value: Double) {
        values.removeFirst()
        values.append(min(1, value * 14))
    }
}

/// Five bars that follow the loudness of the last moments.
struct LevelBarsView: View {
    var meter: LevelMeter
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var body: some View {
        HStack(alignment: .center, spacing: 3) {
            ForEach(0..<5, id: \.self) { index in
                RoundedRectangle(cornerRadius: 2)
                    .fill(Theme.boxAccent)
                    .frame(width: 4, height: max(4, meter.values[index] * 30))
            }
        }
        .frame(width: 34, height: 30, alignment: .leading)
        // The bars glide to each new loudness instead of jumping.
        .animation(reduceMotion ? nil : .easeOut(duration: 0.12), value: meter.values)
    }
}

/// What the box shows right now.
@Observable final class BoxModel {
    var text = ""
    var dim = false
    /// Small line under the words: which speech model is doing the work.
    var caption = ""
    /// "pastes in 2.1 s" and how much of the shrinking line is left (0…1); nil: no countdown.
    var countdownText: String?
    var countdownLeft = 0.0
    /// Something is being done with the words before they are pasted ("Translating into
    /// English…"); shown with a spinner, so that the box does not look stuck. Nil: nothing.
    var busy: String?
    /// A fixed height, for the pictures. Nil: as tall as the panel, which decides.
    var height: CGFloat?
    let meter = LevelMeter()
    /// The saved prompts: one can be picked instead of what is being said.
    var prompts: [SavedPrompt] = []
    @ObservationIgnored var onPrompt: (SavedPrompt) -> Void = { _ in }
}

struct BoxView: View {
    static let width: CGFloat = 600
    static let textWidth: CGFloat = 600 - 62 - 16
    var model: BoxModel
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack(alignment: .bottomLeading) {
            VStack(spacing: 0) {
                HStack(alignment: .center, spacing: 14) {
                    LevelBarsView(meter: model.meter)
                    Text(model.text)
                        .font(Theme.boxWords)
                        .foregroundStyle(Theme.boxText.opacity(model.dim ? 0.6 : 1))
                        .lineLimit(nil)
                        .fixedSize(horizontal: false, vertical: true)
                        .frame(width: BoxView.textWidth, alignment: .leading)
                }
                .padding(.leading, 14)
                .padding(.trailing, 16)
                .frame(maxHeight: .infinity)
                HStack(spacing: 8) {
                    if let busy = model.busy {
                        ProgressView().controlSize(.mini).tint(Theme.boxAccent)
                        Text(busy)
                            .font(Theme.countdown)
                            .foregroundStyle(Theme.boxAccent)
                    } else if let countdown = model.countdownText {
                        Text(countdown)
                            .font(Theme.countdown)
                            .foregroundStyle(Theme.boxAccent)
                    }
                    Spacer(minLength: 0)
                    if !model.prompts.isEmpty, model.busy == nil {
                        Menu {
                            ForEach(model.prompts, id: \.name) { prompt in
                                Button(prompt.name) { model.onPrompt(prompt) }
                            }
                        } label: {
                            Label("Quick prompt", systemImage: "text.badge.plus").font(Theme.tiny)
                        }
                        .menuStyle(.borderlessButton)
                        .fixedSize()
                        .foregroundStyle(Theme.boxAccent)
                        .help("Paste a saved prompt instead of what was said")
                    }
                    Text(model.caption)
                        .font(Theme.tiny)
                        .foregroundStyle(Theme.boxText.opacity(0.5))
                }
                .frame(height: 13)
                .padding(.leading, 62)
                .padding(.trailing, 16)
                .padding(.bottom, 6)
            }
            if model.countdownText != nil {
                Rectangle()
                    .fill(Theme.boxAccent)
                    .frame(width: BoxView.width * max(0, min(1, model.countdownLeft)), height: 3)
                    // It is told ten times a second how much is left; in between it glides.
                    .animation(reduceMotion ? nil : .linear(duration: 0.1), value: model.countdownLeft)
            }
        }
        .frame(width: BoxView.width, height: model.height)
    }
}

/// A small box near the bottom of the screen: sound level bars and the words heard so far.
/// It never takes the keyboard, and lets clicks through unless there are saved prompts to
/// pick from. The window is AppKit — SwiftUI has no
/// window that stays out of the way — and what it shows is SwiftUI.
final class PreviewPanel {
    private let panel: NSPanel
    private let model = BoxModel()
    private let font = NSFont.systemFont(ofSize: 14, weight: .medium)
    /// A saved prompt was picked in the box.
    var onPrompt: (SavedPrompt) -> Void {
        get { model.onPrompt }
        set { model.onPrompt = newValue }
    }

    init() {
        panel = NSPanel(contentRect: NSRect(x: 0, y: 0, width: BoxView.width, height: 70),
                        styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
        panel.level = .floating
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary]
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.ignoresMouseEvents = true
        panel.hidesOnDeactivate = false

        // Always dark, whatever the Mac is set to: the words are white.
        panel.appearance = NSAppearance(named: .darkAqua)
        let bounds = panel.contentView!.bounds
        let host = NSHostingView(rootView: BoxView(model: model))
        host.sizingOptions = []            // the panel decides the size, not the content
        host.frame = bounds
        host.autoresizingMask = [.width, .height]
        if #available(macOS 26.0, *) {
            // The system's glass. Darkened, so that the white words can be read over a
            // bright window too.
            let glass = NSGlassEffectView(frame: bounds)
            glass.autoresizingMask = [.width, .height]
            glass.cornerRadius = 16
            glass.tintColor = NSColor.black.withAlphaComponent(0.55)
            glass.contentView = host
            panel.contentView = glass
        } else {
            let blur = NSVisualEffectView(frame: bounds)
            blur.autoresizingMask = [.width, .height]
            blur.material = .hudWindow
            blur.blendingMode = .behindWindow
            blur.state = .active
            blur.wantsLayer = true
            blur.layer?.cornerRadius = 16
            blur.layer?.masksToBounds = true
            panel.contentView = blur
            blur.addSubview(host)
        }
    }

    private func heightOf(_ string: String) -> CGFloat {
        let box = (string as NSString).boundingRect(
            with: NSSize(width: BoxView.textWidth, height: 100_000),
            options: [.usesLineFragmentOrigin, .usesFontLeading], attributes: [.font: font])
        return ceil(box.height)
    }

    /// Show the words. The box grows upward line by line with the text, up to about half the
    /// screen; past that the oldest words drop off the top so the newest stay in view.
    func show(_ text: String, dim: Bool = false) {
        let screen = NSScreen.main?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let tallest = max(60, screen.height * 0.5)
        var shown = text
        var wanted = heightOf(shown)
        if wanted > tallest {
            var words = text.split(separator: " ")
            while wanted > tallest, words.count > 20 {
                words.removeFirst(max(1, words.count / 10))
                shown = "… " + words.joined(separator: " ")
                wanted = heightOf(shown)
            }
        }
        let height = max(56, wanted + 24) + 14   // 14 for the model line
        model.text = shown
        model.dim = dim
        model.caption = speechModelName
        if !panel.isVisible {
            // A new box: the prompts as they are saved now. With none, clicks go through.
            model.prompts = promptsList()
            panel.ignoresMouseEvents = model.prompts.isEmpty
        }
        let frame = NSRect(x: screen.midX - BoxView.width / 2, y: screen.minY + 96, width: BoxView.width, height: height)
        // A box that is already there grows and shrinks smoothly; a new one is simply there.
        let glide = panel.isVisible && abs(panel.frame.height - height) > 0.5 && panel.frame.minX == frame.minX
            && !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        if glide {
            NSAnimationContext.runAnimationGroup { context in
                context.duration = 0.15
                context.timingFunction = CAMediaTimingFunction(name: .easeOut)
                panel.animator().setFrame(frame, display: true)
            }
        } else if panel.frame != frame {
            panel.setFrame(frame, display: true)
        }
        panel.orderFrontRegardless()
    }

    func level(_ value: Double) { model.meter.push(value) }

    /// Show how long until the recording sends itself; nil hides it again.
    func countdown(_ remaining: Double?, of total: Double = 1,
                   text: String = "pastes in %.1f s — speak to go on") {
        guard let remaining else {
            model.countdownText = nil
            return
        }
        model.countdownText = String(format: text, max(0, remaining))
        model.countdownLeft = total > 0 ? remaining / total : 0
    }

    /// Say what is being done with the words, or nil when that is over.
    func busy(_ text: String?) { model.busy = text }

    func hide() { countdown(nil); busy(nil); panel.orderOut(nil) }
}
