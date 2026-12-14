import AppKit
import AppCore
import Observation
import SwiftUI

// MARK: the home session's reminders, at the top of the screen
//
// The home session sets reminders and alarms with `claude-relay remind`; Droid Ears rings
// them at their time (core: reminders.rs) and this shows the one ringing where the droid looks
// out, with Done and Snooze. A reminder comes out of the notch, chimes once and goes back after
// a few seconds; it keeps ringing (on the phones too) until it is answered or an hour passed.
// An alarm stays until Done or Snooze, here or on a phone, and sounds again now and then for a
// few minutes. What is pressed here goes into the same file the phones answer into, so each
// place takes it away at once. A question of Claude's has the notch first.

/// What the panel shows.
@Observable final class ReminderModel {
    var item: RingingReminder?
    /// How many others ring meanwhile.
    var others = 0
    @ObservationIgnored var onDone: () -> Void = {}
    @ObservationIgnored var onSnooze: () -> Void = {}
    @ObservationIgnored var onOpenHome: () -> Void = {}
}

struct ReminderView: View {
    static let width: CGFloat = 440
    var model: ReminderModel
    var place = AskPlace()

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let item = model.item {
                HStack(alignment: .top, spacing: 12) {
                    Image(systemName: item.alarm ? "alarm.fill" : "bell.fill")
                        .font(.system(size: 17, weight: .semibold)).foregroundStyle(Theme.onAccent)
                        .frame(width: 34, height: 34).background(Circle().fill(Theme.boxAccent))
                        .accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 3) {
                        HStack(spacing: 6) {
                            Text(item.alarm ? "Alarm" : "Reminder").font(Theme.tiny.weight(.bold)).foregroundStyle(Theme.boxAccent)
                            if !item.missed.isEmpty { Text("· " + item.missed).font(Theme.tiny).foregroundStyle(Theme.notchText.opacity(0.6)).lineLimit(1) }
                            Spacer(minLength: 4)
                            if model.others > 0 {
                                Text("+\(model.others) more").font(Theme.tiny).foregroundStyle(Theme.onAccent)
                                    .padding(.horizontal, 7).padding(.vertical, 2).background(Capsule().fill(Theme.boxAccent))
                            }
                        }
                        Text(item.text).font(Theme.rowTitle).foregroundStyle(Theme.notchText)
                            .lineLimit(3).fixedSize(horizontal: false, vertical: true)
                    }
                }
                HStack(spacing: 8) {
                    Button("Done") { model.onDone() }.buttonStyle(AskButton(strong: true)).fixedSize()
                    Button("Snooze 10 min") { model.onSnooze() }.buttonStyle(AskButton()).fixedSize()
                    Spacer(minLength: 0)
                    Button { model.onOpenHome() } label: { Label("Open Home", systemImage: "house.fill") }
                        .buttonStyle(AskButton()).fixedSize()
                        .help("the home session's conversation, in the Sessions window")
                }
                .font(Theme.note)
            }
        }
        .padding(.horizontal, 20)
        .padding(.top, place.inset + 8)
        .padding(.bottom, 14)
        .frame(width: ReminderView.width, alignment: .leading)
        .background(UnevenRoundedRectangle(bottomLeadingRadius: 22, bottomTrailingRadius: 22).fill(Theme.notch))
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text(model.item.map { "\($0.alarm ? "Alarm" : "Reminder"): \($0.text)" } ?? ""))
    }
}

/// The reminders that ring, one at a time, at the top of the screens chosen for the droid.
final class ReminderPanels {
    private let settings: SettingsFile
    private let model = ReminderModel()
    private var stages: [CGDirectDisplayID: (window: NotchWindow, host: NSView, place: AskPlace)] = [:]
    /// The rings known so far ("id@rang"): each is announced once.
    private var seen: Set<String> = []
    /// Those still to be shown, oldest first.
    private var queue: [String] = []
    /// The one on the screen, and until when (nil: an alarm, until it is answered).
    private var shownKey: String?
    private var until: Date?
    private var looked = Date.distantPast
    /// An alarm on the screen sounds again every `again` seconds, this many times more.
    private var soundedAt = Date.distantPast
    private var soundsLeft = 0
    private let again: TimeInterval = 30
    private var ringing: [RingingReminder] = []
    /// No sound while a recording runs: the microphone would hear it.
    var maySound: () -> Bool = { true }
    /// A question of Claude's has the notch: nothing is shown over it.
    var mayLook: () -> Bool = { true }
    var onOpenHome: () -> Void = {}

    var isShowing: Bool { stages.values.contains { $0.window.isVisible } }

    init(dataHome: String) {
        settings = SettingsFile(path: dataHome + "/config")
        model.onDone = { [unowned self] in answer { reminderDone(id: $0) } }
        model.onSnooze = { [unowned self] in answer { reminderSnooze(id: $0, minutes: 10) } }
        model.onOpenHome = { [unowned self] in onOpenHome(); if model.item?.alarm == false { close() } }
    }

    private static func key(_ r: RingingReminder) -> String { "\(r.id)@\(Int(r.rang))" }

    /// Done or Snooze, from the panel: written at once; the phones take it away too.
    private func answer(_ how: @escaping (String) -> String) {
        guard let item = model.item else { return }
        let key = Self.key(item)
        close()
        queue.removeAll { $0 == key }
        DispatchQueue.global().async {
            let problem = how(item.id)
            if !problem.isEmpty { print("REMINDERS: \(item.id): \(problem)") }
        }
    }

    /// Called ten times a second; the file is looked at once a second.
    func poll() {
        let now = Date()
        if shownKey != nil, item(alarm: true), maySound(), soundsLeft > 0, now.timeIntervalSince(soundedAt) >= again { sound(alarm: true) }
        if let until, now >= until { close() }
        guard now.timeIntervalSince(looked) >= 1 else { return }
        looked = now
        ringing = remindersRinging()
        let keys = Set(ringing.map(Self.key))
        seen.formIntersection(keys)
        for one in ringing.reversed() where !seen.contains(Self.key(one)) {
            seen.insert(Self.key(one))
            // One that rang long before the app looked (it was started later) is for the phones' lists only.
            guard one.alarm || now.timeIntervalSince1970 - one.rang < 120 else { continue }
            print("REMINDERS: \(one.alarm ? "alarm" : "reminder") \(one.id) rings")
            queue.append(Self.key(one))
            sound(alarm: one.alarm)
        }
        queue.removeAll { !keys.contains($0) }
        // Answered elsewhere (a phone, claude-relay): it goes from here too.
        if let shown = shownKey, !keys.contains(shown) { close() }
        // A question came: it has the notch; an alarm comes back after it.
        if shownKey != nil, !mayLook() {
            if let shown = shownKey, item(alarm: true) { queue.insert(shown, at: 0) }
            close()
        }
        model.others = max(0, ringing.count - 1)
        if shownKey == nil, mayLook(), let next = queue.first(where: { key in ringing.contains { Self.key($0) == key && $0.alarm } }) ?? queue.first,
           let item = ringing.first(where: { Self.key($0) == next }) {
            queue.removeAll { $0 == next }
            show(item)
        }
    }

    private func item(alarm: Bool) -> Bool { model.item?.alarm == alarm }

    private func sound(alarm: Bool) {
        soundedAt = Date()
        if alarm, shownKey == nil { soundsLeft = 10 } else if alarm { soundsLeft -= 1 }
        guard settings.get(key: "reminders_sound") != "off", maySound() else { return }
        // The Mac's own sounds: a chime for a reminder, a louder one for an alarm.
        let sound = NSSound(named: NSSound.Name(alarm ? "Sosumi" : "Glass"))
        sound?.volume = alarm ? 1 : 0.8
        sound?.play()
    }

    private func show(_ item: RingingReminder) {
        model.item = item
        shownKey = Self.key(item)
        until = item.alarm ? nil : Date().addingTimeInterval(12)
        if item.alarm { soundsLeft = 10; soundedAt = Date() }
        let screens = TopOfScreen.wanted(settings.get(key: "mac_screen"))
        let numbers = Set(screens.map(TopOfScreen.number))
        for (number, stage) in stages where !numbers.contains(number) { stage.window.close() }
        for screen in screens {
            let stage = stage(TopOfScreen.number(screen))
            stage.place.inset = TopOfScreen.notch(screen).tall
            stage.host.layoutSubtreeIfNeeded()
            let height = min(max(stage.host.fittingSize.height, stage.host.intrinsicContentSize.height, 100), screen.frame.height * 0.5)
            stage.window.open(on: screen, size: NSSize(width: ReminderView.width, height: height))
        }
    }

    private func close() {
        shownKey = nil; until = nil; soundsLeft = 0
        for stage in stages.values { stage.window.close() }
    }

    private func stage(_ number: CGDirectDisplayID) -> (window: NotchWindow, host: NSView, place: AskPlace) {
        if let have = stages[number] { return have }
        let place = AskPlace()
        let view = ClickThroughHost(rootView: ReminderView(model: model, place: place))
        view.sizingOptions = [.intrinsicContentSize]
        let made = (window: NotchWindow(content: view, clicks: true, title: "Droid Ears — reminder"), host: view as NSView, place: place)
        stages[number] = made
        return made
    }
}
