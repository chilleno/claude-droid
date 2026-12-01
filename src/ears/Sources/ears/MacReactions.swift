import AVFoundation
import AppKit
import DroidCore
import Observation
import SwiftUI

// MARK: what this Mac does itself for a reaction
//
// When Claude finishes or needs you, the plugin's hook asks the droid to react. This Mac can
// react too: a sound of its own when no droid took the reaction, and a small droid that
// looks out of the top of the screen. Which reactions, and whether at all, is decided in the
// core (`MacSounds` in hooks.rs); the hook writes what was decided into a file, and this
// app does it.

// MARK: the sounds

/// One chirp: a tone that glides from one pitch to another.
private struct Chirp {
    let from: Double, to: Double
    /// Seconds it sounds, and seconds of silence after it.
    let length: Double, gap: Double
    /// How fast and how far the pitch trembles (0: steady).
    var warble = 0.0, depth = 0.0
    /// 0: a pure tone; towards 1: rougher.
    var rough = 0.0
    var loud = 1.0
}

/// Droid-like sounds made here, from nothing but arithmetic: a different little phrase for
/// each reaction. They are this app's own; no recording of any real droid is in them.
enum DroidBeeps {
    private static let rate = 44100.0

    private static func phrase(_ event: String) -> [Chirp] {
        switch event {
        case "done":        return [Chirp(from: 880, to: 1320, length: 0.09, gap: 0.03), Chirp(from: 1100, to: 1650, length: 0.09, gap: 0.03),
                                    Chirp(from: 1500, to: 2200, length: 0.16, gap: 0, warble: 28, depth: 0.03)]
        case "yes":         return [Chirp(from: 1200, to: 1800, length: 0.07, gap: 0.03), Chirp(from: 1800, to: 2400, length: 0.07, gap: 0.04),
                                    Chirp(from: 2300, to: 2300, length: 0.18, gap: 0, warble: 34, depth: 0.06)]
        case "no":          return [Chirp(from: 620, to: 520, length: 0.14, gap: 0.05, rough: 0.25), Chirp(from: 470, to: 330, length: 0.26, gap: 0, rough: 0.25)]
        case "permission":  return [Chirp(from: 900, to: 1150, length: 0.10, gap: 0.07), Chirp(from: 900, to: 1500, length: 0.12, gap: 0.07),
                                    Chirp(from: 1300, to: 2100, length: 0.20, gap: 0)]
        case "question":    return [Chirp(from: 1000, to: 900, length: 0.08, gap: 0.03), Chirp(from: 950, to: 2000, length: 0.24, gap: 0, warble: 22, depth: 0.025)]
        case "idle":        return [Chirp(from: 700, to: 760, length: 0.12, gap: 0.10, loud: 0.7), Chirp(from: 700, to: 640, length: 0.18, gap: 0, loud: 0.7)]
        case "hello":       return [Chirp(from: 1000, to: 1600, length: 0.08, gap: 0.02), Chirp(from: 1600, to: 1200, length: 0.07, gap: 0.02),
                                    Chirp(from: 1200, to: 2000, length: 0.14, gap: 0)]
        case "goodbye":     return [Chirp(from: 1700, to: 1400, length: 0.10, gap: 0.04), Chirp(from: 1300, to: 1000, length: 0.10, gap: 0.04),
                                    Chirp(from: 950, to: 600, length: 0.22, gap: 0)]
        case "prompt":      return [Chirp(from: 1500, to: 1700, length: 0.05, gap: 0, loud: 0.6)]
        case "error":       return [Chirp(from: 420, to: 380, length: 0.10, gap: 0.04, rough: 0.6), Chirp(from: 420, to: 380, length: 0.10, gap: 0.04, rough: 0.6),
                                    Chirp(from: 360, to: 220, length: 0.30, gap: 0, rough: 0.6)]
        case "agent-start": return [Chirp(from: 1100, to: 1400, length: 0.05, gap: 0.03, loud: 0.7), Chirp(from: 1400, to: 1900, length: 0.07, gap: 0, loud: 0.7)]
        case "agent-done":  return [Chirp(from: 1900, to: 1400, length: 0.05, gap: 0.03, loud: 0.7), Chirp(from: 1400, to: 1100, length: 0.07, gap: 0, loud: 0.7)]
        case "compact":     return [Chirp(from: 2200, to: 500, length: 0.45, gap: 0, warble: 16, depth: 0.02, loud: 0.7)]
        case "working":     return [Chirp(from: 1250, to: 1350, length: 0.035, gap: 0, loud: 0.4)]
        default:            return [Chirp(from: 1000, to: 1400, length: 0.10, gap: 0)]
        }
    }

    /// The reaction's phrase as samples between -1 and 1.
    static func samples(_ event: String) -> [Float] {
        var out: [Float] = []
        for chirp in phrase(event) {
            let count = Int(chirp.length * rate)
            var phase = 0.0
            for index in 0..<count {
                let t = Double(index) / rate, part = Double(index) / Double(max(1, count - 1))
                // The pitch glides, eased, and trembles a little when the chirp warbles.
                let eased = part * part * (3 - 2 * part)
                var pitch = chirp.from + (chirp.to - chirp.from) * eased
                if chirp.warble > 0 { pitch *= 1 + chirp.depth * sin(2 * .pi * chirp.warble * t) }
                phase += 2 * .pi * pitch / rate
                var value = sin(phase)
                if chirp.rough > 0 { value = (1 - chirp.rough) * value + chirp.rough * (value >= 0 ? 1 : -1) * 0.6 }
                // In and out over a few milliseconds, so that nothing clicks.
                let edge = min(1, Double(index) / (0.006 * rate), Double(count - 1 - index) / (0.012 * rate))
                out.append(Float(value * edge * chirp.loud * 0.32))
            }
            out.append(contentsOf: [Float](repeating: 0, count: Int(chirp.gap * rate)))
        }
        return out
    }

    /// The samples as a sound file in memory (16 bit, one channel).
    static func wav(_ event: String) -> Data {
        let samples = samples(event)
        var data = Data()
        func put<T: FixedWidthInteger>(_ value: T) { withUnsafeBytes(of: value.littleEndian) { data.append(contentsOf: $0) } }
        let bytes = UInt32(samples.count * 2)
        data.append(contentsOf: Array("RIFF".utf8)); put(36 + bytes)
        data.append(contentsOf: Array("WAVEfmt ".utf8)); put(UInt32(16)); put(UInt16(1)); put(UInt16(1))
        put(UInt32(rate)); put(UInt32(rate) * 2); put(UInt16(2)); put(UInt16(16))
        data.append(contentsOf: Array("data".utf8)); put(bytes)
        for sample in samples { put(Int16(max(-1, min(1, sample)) * 32767)) }
        return data
    }

    private static var player: AVAudioPlayer?

    /// Play the reaction's sound once. A sound still playing is cut short by the next.
    static func play(_ event: String) {
        guard let next = try? AVAudioPlayer(data: wav(event)) else { print("MAC: no sound could be made for \(event)"); return }
        player?.stop()
        player = next
        next.play()
    }
}

// MARK: which screen

/// Where the droid looks out and the questions are asked, with several screens connected.
enum TopOfScreen {
    static func number(_ screen: NSScreen) -> CGDirectDisplayID {
        (screen.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber)?.uint32Value ?? 0
    }

    /// The screens for a `mac_screen` setting:
    /// - "notch" (also when not set): the MacBook's own screen, the one with the real notch;
    ///   on a Mac without one, or with the lid closed, the screen being worked on;
    /// - "active": the screen being worked on (the one with the keyboard focus);
    /// - "all": every screen.
    static func wanted(_ setting: String?) -> [NSScreen] {
        let active = NSScreen.main ?? NSScreen.screens.first
        switch setting {
        case "all": return NSScreen.screens
        case "active": return active.map { [$0] } ?? []
        default:
            let own = NSScreen.screens.first { CGDisplayIsBuiltin(number($0)) != 0 }
            return (own ?? active).map { [$0] } ?? []
        }
    }

    /// How far down the notch (or the menu bar) reaches on this screen, and how wide the
    /// notch is — on a screen without one, the width of a small tab.
    static func notch(_ screen: NSScreen) -> (tall: CGFloat, wide: CGFloat) {
        let tall = max(screen.safeAreaInsets.top, screen.frame.maxY - screen.visibleFrame.maxY, 24)
        var wide: CGFloat = 180
        if let left = screen.auxiliaryTopLeftArea, let right = screen.auxiliaryTopRightArea, screen.safeAreaInsets.top > 0 {
            wide = max(80, screen.frame.width - left.width - right.width)
        }
        return (tall, wide)
    }
}

// MARK: the droid at the top of the screen

/// What the little droid says, and in which mood.
@Observable final class NotchModel {
    var shown = false
    var title = ""
    var detail = ""
    /// 0 pleased, 1 asking, 2 unhappy.
    var mood = 0
    /// How far down the screen's own notch (or the menu bar) reaches.
    var inset: CGFloat = 32
    /// How small it is while inside the notch, as a part of its full size.
    var startWide: CGFloat = 0.55
    var startTall: CGFloat = 0.3
}

/// The small droid of this app's own icon: a white dome with one blue eye, and a band under
/// it that lights up in the colour of its mood. Not any droid from a film.
struct LittleDroid: View {
    let mood: Int
    var body: some View {
        let light: Color = mood == 0 ? Theme.connected : mood == 1 ? Theme.boxAccent : Theme.danger
        VStack(spacing: 2) {
            ZStack {
                // The dome, and the eye in the middle of it.
                UnevenRoundedRectangle(topLeadingRadius: 18, bottomLeadingRadius: 2, bottomTrailingRadius: 2, topTrailingRadius: 18)
                    .fill(Theme.droidDome)
                    .frame(width: 36, height: 20)
                Circle().fill(Theme.droidEyeRing).frame(width: 12, height: 12).offset(y: 1)
                Circle().fill(Theme.droidEye).frame(width: 7, height: 7).offset(y: 1)
                Circle().fill(Theme.droidDome).frame(width: 2.5, height: 2.5).offset(x: 1.5, y: -0.5)
            }
            // The band: the mood.
            Capsule().fill(light).frame(width: 36, height: 4)
        }
        .frame(width: 36, height: 26)
        .rotationEffect(.degrees(mood == 1 ? -9 : 0), anchor: .bottom)
        .accessibilityHidden(true)
    }
}

/// The black shape that grows down out of the notch, with the droid and what it says.
struct NotchView: View {
    static let width: CGFloat = 330, height: CGFloat = 96
    var model: NotchModel
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 12) {
                LittleDroid(mood: model.mood)
                    .offset(y: model.shown ? 0 : -30)
                VStack(alignment: .leading, spacing: 1) {
                    Text(model.title).font(Theme.rowTitle).foregroundStyle(Theme.notchText).lineLimit(1)
                    if !model.detail.isEmpty {
                        Text(model.detail).font(Theme.tiny).foregroundStyle(Theme.notchText.opacity(0.6)).lineLimit(1)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 22)
            .padding(.top, model.inset + 6)
            .padding(.bottom, 12)
        }
        .frame(width: NotchView.width)
        .background(UnevenRoundedRectangle(bottomLeadingRadius: 20, bottomTrailingRadius: 20).fill(Theme.notch))
        .clipShape(UnevenRoundedRectangle(bottomLeadingRadius: 20, bottomTrailingRadius: 20))
        // It grows out of the top edge and goes back into it.
        .scaleEffect(x: model.shown ? 1 : model.startWide, y: model.shown ? 1 : model.startTall, anchor: .top)
        .opacity(model.shown ? 1 : 0)
        .animation(reduceMotion ? nil : .spring(duration: 0.38, bounce: 0.28), value: model.shown)
        .frame(width: NotchView.width, height: NotchView.height, alignment: .top)
    }
}

/// The window the droid looks out of: above the menu bar, at the notch where the screen has
/// one and at the middle of the top edge where it has none. It never takes the keyboard and
/// lets clicks through.
final class NotchPanel {
    private let panel: NSPanel
    private let model = NotchModel()
    private var hiding: DispatchWorkItem?

    init() {
        panel = NSPanel(contentRect: NSRect(x: 0, y: 0, width: NotchView.width, height: NotchView.height),
                        styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
        panel.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.mainMenuWindow)) + 2)
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary]
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = false
        panel.ignoresMouseEvents = true
        panel.hidesOnDeactivate = false
        let host = NSHostingView(rootView: NotchView(model: model))
        host.sizingOptions = []
        panel.contentView = host
    }

    /// The words for a reaction, and its mood.
    static func words(_ event: String) -> (title: String, detail: String, mood: Int) {
        switch event {
        case "done":        return ("Claude has finished", "", 0)
        case "yes":         return ("Claude says yes", "and has finished", 0)
        case "no":          return ("Claude says no", "and has finished", 2)
        case "permission":  return ("Claude needs your OK", "it is waiting for a permission", 1)
        case "question":    return ("Claude has a question", "it is waiting for your answer", 1)
        case "idle":        return ("Claude is waiting for you", "", 1)
        case "error":       return ("Something went wrong", "a step in Claude failed", 2)
        case "hello":       return ("A Claude session started", "", 0)
        case "goodbye":     return ("A Claude session ended", "", 0)
        case "prompt":      return ("Claude got your message", "", 0)
        case "agent-start": return ("A helper agent started", "", 0)
        case "agent-done":  return ("A helper agent finished", "", 0)
        case "compact":     return ("Claude is tidying its memory", "", 1)
        default:            return ("Claude: \(event)", "", 0)
        }
    }

    /// Let the droid look out on this screen for this reaction, for a few seconds.
    func show(_ event: String, on screen: NSScreen) {
        let words = NotchPanel.words(event)
        model.title = words.title; model.detail = words.detail; model.mood = words.mood
        // It starts at the notch's own size, where the screen has one.
        let notch = TopOfScreen.notch(screen)
        model.inset = notch.tall
        model.startWide = min(1, notch.wide / NotchView.width)
        model.startTall = min(1, notch.tall / (notch.tall + 44))
        panel.setFrame(NSRect(x: screen.frame.midX - NotchView.width / 2, y: screen.frame.maxY - NotchView.height,
                              width: NotchView.width, height: NotchView.height), display: true)
        panel.orderFrontRegardless()
        hiding?.cancel()
        // Shown on the next turn of the run loop, so that it grows instead of just being there.
        DispatchQueue.main.async { self.model.shown = true }
        let hide = DispatchWorkItem { [weak self] in
            self?.model.shown = false
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { [weak self] in
                if self?.model.shown == false { self?.panel.orderOut(nil) }
            }
        }
        hiding = hide
        DispatchQueue.main.asyncAfter(deadline: .now() + 3.4, execute: hide)
    }
}

// MARK: taking the reactions from the hook

/// Reads what the plugin's hook left for this Mac and does it. The file holds one line per
/// reaction: "seconds-since-1970 event sound|- notch|-".
final class MacReactions {
    private let file: String
    private let settings: SettingsFile
    /// One panel for each screen the droid has looked out on.
    private var panels: [CGDirectDisplayID: NotchPanel] = [:]
    private var lastWorking = Date.distantPast
    /// False while a recording runs: a beep then would be heard by the microphone.
    var maySound: () -> Bool = { true }
    /// False while a question is shown in the same place.
    var mayLook: () -> Bool = { true }

    init(dataHome: String) {
        file = dataHome + "/mac-sounds.queue"
        settings = SettingsFile(path: dataHome + "/config")
    }

    /// The droid looks out on the screens chosen in Settings.
    private func look(_ event: String) {
        for screen in TopOfScreen.wanted(settings.get(key: "mac_screen")) {
            let number = TopOfScreen.number(screen)
            if panels[number] == nil { panels[number] = NotchPanel() }
            panels[number]?.show(event, on: screen)
        }
    }

    /// What is in the file and still fresh; the file is emptied by reading it.
    static func take(from file: String, now: Double) -> [(event: String, sound: Bool, notch: Bool)] {
        guard let text = try? String(contentsOfFile: file, encoding: .utf8) else { return [] }
        try? FileManager.default.removeItem(atPath: file)
        var out: [(String, Bool, Bool)] = []
        for line in text.split(separator: "\n") {
            let parts = line.split(separator: " ")
            guard parts.count == 4, let at = Double(parts[0]), now - at < 5, now - at > -5,
                  parts[1].allSatisfy({ $0.isLetter || $0 == "-" }) else { continue }
            out.append((String(parts[1]), parts[2] == "sound", parts[3] == "notch"))
        }
        return out
    }

    /// Called a few times a second. Looking costs one question to the file system.
    func poll() {
        guard FileManager.default.fileExists(atPath: file) else { return }
        let fresh = MacReactions.take(from: file, now: Date().timeIntervalSince1970)
        // Several at once: the last one speaks for all of them.
        for item in fresh { print("MAC: \(item.event)\(item.sound ? " sound" : "")\(item.notch ? " notch" : "")") }
        if let sound = fresh.last(where: { $0.sound }) { self.sound(sound.event) }
        if let look = fresh.last(where: { $0.notch }), mayLook() { self.look(look.event) }
    }

    private func sound(_ event: String) {
        guard maySound() else { print("MAC: no sound while recording"); return }
        if event == "working" {
            // It comes with every step Claude takes: one tick every twenty seconds is plenty.
            guard Date().timeIntervalSince(lastWorking) > 20 else { return }
            lastWorking = Date()
        }
        DroidBeeps.play(event)
    }

    /// Both at once, for trying it out.
    func demo(_ event: String, sound: Bool = true, notch: Bool = true) {
        if sound { DroidBeeps.play(event) }
        if notch { look(event) }
    }
}
