import AppCore
import SwiftUI

// MARK: the screens
//
// A phone on a stand is read from across a room: few things, large, on black. One thing at
// a time has the screen, the most pressing first: a photo being taken, a question, text
// Claude shows, the words being heard, and otherwise the home screen: the time, what waits
// for an answer, and what each session is doing.

enum Look {
    static let ground = Color.black
    static let card = Color(white: 0.12)
    static let quiet = Color(white: 0.62)
    static let accent = Color(red: 0.85, green: 0.47, blue: 0.34)
    static let good = Color(red: 0.30, green: 0.78, blue: 0.47)
    static let bad = Color(red: 0.93, green: 0.36, blue: 0.33)
}

public struct EyesView: View {
    @Bindable var model: EyesModel
    public init(model: EyesModel) { self.model = model }

    public var body: some View {
        ZStack {
            Look.ground.ignoresSafeArea()
            if model.mac == nil { PairView(model: model) } else { paired }
            if model.looking { LookingSign() }
            // While the droid follows, a touch anywhere stops it: no button to find.
            if model.following, !model.looking {
                Color.clear.contentShape(Rectangle()).ignoresSafeArea().onTapGesture { model.onStopFollowing() }
                    .accessibilityLabel(Text("Stop following")).accessibilityAddTraits(.isButton)
            }
        }
        // What Claude did passes over the top for a moment, on whichever layer is in front.
        .modifier(Toasts(model: model, shown: !model.sessionsOpen && !model.settingsOpen && !model.looking))
        // Watched without following: a bar that stays above whatever else is shown.
        .safeAreaInset(edge: .top, spacing: 0) { if model.watched, !model.following, model.mac != nil { WatchedBar(mac: model.mac ?? "your Mac", stop: model.onStopWatching) } }
        .foregroundStyle(.white)
        .preferredColorScheme(.dark)
        .sheet(isPresented: $model.settingsOpen) { DeviceSettings(model: model) }
        .sheet(isPresented: $model.sessionsOpen) { SessionsSheet(model: model) }
        // Said by VoiceOver as it comes, without moving its cursor: nothing to answer.
        .onChange(of: model.toast?.id) { _, id in
            if id != nil, let toast = model.toast { AccessibilityNotification.Announcement(toast.spoken).post() }
        }
    }

    private var paired: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                Circle().fill(model.there ? Look.good : Look.bad).frame(width: 10, height: 10)
                Text(model.there ? (model.mac ?? "") : "Looking for \(model.mac ?? "the Mac")…").font(.headline).lineLimit(1)
                if model.following { Text("Following").font(.headline).padding(.horizontal, 10).padding(.vertical, 3).background(Look.accent, in: Capsule()) }
                Spacer()
                if model.attending, !model.following { AttentionButton(model: model) }
                Button { model.settingsOpen = true } label: { Image(systemName: "gearshape").font(.title3) }
                    .buttonStyle(.plain).foregroundStyle(Look.quiet).accessibilityLabel(Text("Settings"))
            }
            .padding(.horizontal, 20).padding(.vertical, 12)
            if !model.there, !model.note.isEmpty {
                Text(model.note).font(.callout).foregroundStyle(Look.quiet).padding(.horizontal, 20).frame(maxWidth: .infinity, alignment: .leading)
            }
            if !model.macBanner.isEmpty { VersionBanner(text: model.macBanner).padding(.horizontal, 20).padding(.bottom, 4) }
            Spacer(minLength: 0)
            Group {
                if model.attentionOpen { AttentionPage(model: model) }
                // An alarm of the home session stays on the screen until it is answered, here or anywhere.
                else if let alarm = model.alarm { AlarmCard(alarm: alarm, others: model.ringing.count - 1, done: { model.onReminderDone(alarm.id) }, snooze: { model.onReminderSnooze(alarm.id) }) }
                else if let ask = model.current { AskCard(model: model, ask: ask, more: model.asks.count - 1, answer: model.onAnswer, draft: model.draft).id(ask.id) }
                else if model.talking || model.understanding { TalkCard(model: model) }
                else if model.listening || !model.words.isEmpty { heard }
                else if let shown = model.shown { ShownCard(shown: shown, dismiss: model.onDismissShown) }
                else { Home(model: model) }
            }
            .padding(20)
            Spacer(minLength: 0)
            if !model.following, model.current == nil, !model.attentionOpen { bottom }
        }
    }

    /// Whether this device takes part, and the way to Claude's sessions.
    private var bottom: some View {
        VStack(spacing: 12) {
            if model.attending {
                if !model.talkNote.isEmpty { Text(model.talkNote).font(.callout).foregroundStyle(Look.bad).multilineTextAlignment(.center) }
                TalkButton(model: model, showsTarget: true)
                HStack(spacing: 12) {
                    Button { model.sessionsOpen = true } label: { Label("Sessions", systemImage: "bubble.left.and.bubble.right") }
                        .buttonStyle(Big(colour: Look.card)).disabled(!model.there)
                    Button { model.onAttend(false) } label: { Label("Stop listening", systemImage: "ear.trianglebadge.exclamationmark") }
                        .buttonStyle(Big(colour: Look.card))
                }
            } else {
                Button { model.onAttend(true) } label: { Label("Listen here", systemImage: "ear") }
                    .buttonStyle(Big(colour: Look.accent))
            }
        }
        .padding(.horizontal, 20).padding(.bottom, 16)
    }

    private var heard: some View {
        VStack(spacing: 18) {
            Image(systemName: "waveform").font(.system(size: 54)).foregroundStyle(model.listening ? Look.accent : Look.quiet)
                // Still in a picture: a moving sign is drawn differently each time.
                .symbolEffect(.variableColor.iterative, isActive: model.listening && model.pretendTime == nil)
            Text(model.words.isEmpty ? "Listening…" : model.words).font(.title2).multilineTextAlignment(.center)
        }
    }
}

/// The home screen: the time; the home session apart, at the top, when the Mac keeps one;
/// and, when there is any, what waits for an answer and what each other session is doing,
/// so that who needs the user is seen at a glance.
struct Home: View {
    let model: EyesModel
    private var lists: Bool { model.attending && !model.following && (!model.asks.isEmpty || !model.sessions.isEmpty || model.hasHome) }
    var body: some View {
        if !lists { Idle(model: model) } else {
            TimelineView(.periodic(from: .now, by: 30)) { moment in
                let now = model.pretendTime ?? moment.date
                VStack(spacing: 14) {
                    Idle(model: model, small: true)
                    if model.hasHome {
                        HomeCard(model: model, now: now).frame(maxWidth: 640)
                        // Its next reminder, in a line under it.
                        if !model.nextLine(now).isEmpty {
                            Label(model.nextLine(now), systemImage: "bell").font(.subheadline).foregroundStyle(Look.quiet).lineLimit(1)
                                .frame(maxWidth: 640, alignment: .leading).padding(.horizontal, 6).padding(.top, -6)
                                .accessibilityLabel(Text("Next reminder: \(model.nextReminder), \(EyesModel.when(Date(timeIntervalSince1970: model.nextReminderAt), now))"))
                        }
                    }
                    ScrollView {
                        VStack(alignment: .leading, spacing: 18) {
                            if !model.asks.isEmpty { PendingList(model: model) }
                            if !model.sessions.isEmpty { SessionStates(model: model, now: now) }
                        }
                        .frame(maxWidth: 640)
                    }
                }
            }
        }
    }
}

/// Every question and permission that waits, oldest first; a tap opens its card.
struct PendingList: View {
    let model: EyesModel
    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Text("Waiting for you").font(.headline)
                Text("\(model.asks.count)").font(.subheadline.weight(.bold)).foregroundStyle(.black)
                    .padding(.horizontal, 8).padding(.vertical, 2).background(Look.accent, in: Capsule())
            }
            ForEach(model.asks, id: \.id) { ask in
                Button { model.opened = ask.id; model.asksAside = false } label: {
                    HStack(spacing: 12) {
                        Image(systemName: ask.kind == .permission ? "lock.shield.fill" : "questionmark.bubble.fill")
                            .font(.title3).foregroundStyle(Look.accent).frame(width: 28)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(ask.kind == .permission ? "Allow \(ask.tool)?" : (ask.questions.first?.question ?? "A question"))
                                .font(.headline).lineLimit(2).multilineTextAlignment(.leading)
                            Text(ask.session.title.isEmpty ? (ask.session.line.isEmpty ? ask.place : ask.session.line) : ask.session.title)
                                .font(.subheadline).foregroundStyle(Look.quiet).lineLimit(1)
                        }
                        Spacer(minLength: 4)
                        Image(systemName: "chevron.right").foregroundStyle(Look.quiet)
                    }
                    .padding(14).frame(maxWidth: .infinity, alignment: .leading)
                    .background(Look.accent.opacity(0.2), in: RoundedRectangle(cornerRadius: 14))
                    .overlay(RoundedRectangle(cornerRadius: 14).stroke(Look.accent.opacity(0.6)))
                }
                .buttonStyle(.plain)
            }
        }
    }
}

/// What each session is doing, in the three states of the Attention screen and its words:
/// those that need the user stand out, working ones are quiet. A tap opens what waits there,
/// or its conversation.
struct SessionStates: View {
    let model: EyesModel
    let now: Date
    var body: some View {
        // The questions no listed session owns are in the Pending list above; the home
        // session has its card at the top.
        let rows = model.regularRows(now).filter { !$0.session.isEmpty }
        if !rows.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                Text("Sessions").font(.headline)
                ForEach(rows, id: \.key) { row in AttentionRowView(model: model, row: row) }
            }
        }
    }
}

/// The home session, apart from the others and above them: the one that runs them. Its
/// name, its state, and the way to it: a tap answers what it asks, or opens its conversation
/// to write or talk to it. While it is switched on but not running, it says so.
struct HomeCard: View {
    let model: EyesModel
    let now: Date
    /// In the sessions list: a tap opens its conversation right there.
    var inList = false
    var body: some View {
        let session = model.homeSession
        let state = session?.state
        let needs = state == .needsYou
        let what = needs ? (model.homeRow(now)?.what ?? "") : ""
        let words = session?.words(now) ?? "Not running · the Mac starts it"
        let colour: Color = needs ? Look.accent : state == .done ? Look.good : Look.quiet
        Button {
            guard let session else { return }
            if inList { model.picked = session.id; model.toldNote = "" } else { model.openHome(now) }
        } label: {
            HStack(spacing: 14) {
                Image(systemName: "house.fill").font(.title2).foregroundStyle(session == nil ? Look.quiet : Color.black)
                    .frame(width: 48, height: 48).background(session == nil ? Look.card : Look.accent, in: Circle())
                VStack(alignment: .leading, spacing: 2) {
                    Text("HOME").font(.caption.weight(.bold)).foregroundStyle(session == nil ? Look.quiet : Look.accent)
                    Text(model.homeTitle).font(.title3.weight(.bold)).lineLimit(1)
                    if !what.isEmpty { Text(what).font(.subheadline).lineLimit(2).multilineTextAlignment(.leading) }
                    Text(words).font(.subheadline).foregroundStyle(colour).lineLimit(1)
                }
                Spacer(minLength: 4)
                if session != nil {
                    Image(systemName: needs ? "hand.raised.fill" : "bubble.left.fill").font(.title3)
                        .foregroundStyle(needs ? Look.accent : Look.quiet)
                }
            }
            .padding(14).frame(maxWidth: .infinity, alignment: .leading)
            .background(needs ? Look.accent.opacity(0.22) : Look.card, in: RoundedRectangle(cornerRadius: 18))
            .overlay(RoundedRectangle(cornerRadius: 18).stroke(Look.accent.opacity(session == nil ? 0.2 : needs ? 0.9 : 0.5), lineWidth: 1.5))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(session == nil)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text("Home session, \(model.homeTitle). \(what.isEmpty ? "" : what + ". ")\(words)"))
        .accessibilityHint(Text(session == nil ? "" : needs ? "Opens what it asks" : "Opens its conversation"))
        .accessibilityAddTraits(session == nil ? [] : .isButton)
    }
}

/// The way to the Attention screen, with how many need the user.
struct AttentionButton: View {
    let model: EyesModel
    var body: some View {
        TimelineView(.periodic(from: .now, by: 30)) { moment in
            let count = model.needsCount(model.pretendTime ?? moment.date)
            Button { model.attentionOpen = true } label: {
                HStack(spacing: 6) {
                    Image(systemName: count > 0 ? "hand.raised.fill" : "list.bullet")
                    Text("Attention")
                    if count > 0 {
                        Text("\(count)").font(.subheadline.weight(.bold)).foregroundStyle(.black)
                            .padding(.horizontal, 7).padding(.vertical, 1).background(Color.white, in: Capsule())
                    }
                }
                .font(.subheadline.weight(.semibold)).lineLimit(1).fixedSize().padding(.horizontal, 12).padding(.vertical, 6)
                .background(count > 0 ? Look.accent : Look.card, in: Capsule())
            }
            .buttonStyle(.plain).padding(.trailing, 8)
            .accessibilityLabel(Text(count > 0 ? "Attention, \(count) need you" : "Attention"))
        }
    }
}

/// The Mac and this app speak different versions: which one to update.
struct VersionBanner: View {
    let text: String
    var body: some View {
        Label(text, systemImage: "exclamationmark.triangle.fill").font(.callout.weight(.semibold))
            .foregroundStyle(.black).padding(12).frame(maxWidth: .infinity, alignment: .leading)
            .background(Color(red: 0.98, green: 0.78, blue: 0.30), in: RoundedRectangle(cornerRadius: 12))
            .fixedSize(horizontal: false, vertical: true)
    }
}

/// One session (or a question of none listed) in its state. Needs you stands out, with
/// what waits; a tap opens that, or the conversation.
struct AttentionRowView: View {
    let model: EyesModel
    let row: AttentionRow
    var body: some View {
        let needs = row.state == .needsYou
        let colour = needs ? Look.accent : row.state == .done ? Look.good : Look.quiet
        VStack(alignment: .leading, spacing: 6) {
            Button { model.openRow(row) } label: {
                HStack(spacing: 12) {
                    sign.frame(width: 28)
                    VStack(alignment: .leading, spacing: 2) {
                        // The home session: with a house, under the name it was given on the Mac.
                        Label { Text(row.title) } icon: { if row.home { Image(systemName: "house.fill") } }
                            .labelStyle(.titleAndIcon).font(row.state == .working ? .subheadline : .headline).lineLimit(1)
                            .foregroundStyle(row.state == .working ? Look.quiet : Color.white)
                        if needs, !row.what.isEmpty {
                            Text(row.what).font(.subheadline).lineLimit(2).multilineTextAlignment(.leading)
                        }
                        Text(row.words).font(.subheadline).lineLimit(1).foregroundStyle(colour)
                    }
                    Spacer(minLength: 4)
                    Image(systemName: "chevron.right").foregroundStyle(Look.quiet).font(.footnote)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityElement(children: .combine)
            if !row.report.request.isEmpty || !row.reportWords.isEmpty {
                ReportLines(model: model, row: row).padding(.leading, 40)
            }
        }
        .padding(.horizontal, 14).padding(.vertical, needs ? 12 : 8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(needs ? Look.accent.opacity(0.18) : Color.clear, in: RoundedRectangle(cornerRadius: 14))
        .overlay(RoundedRectangle(cornerRadius: 14).stroke(needs ? Look.accent.opacity(0.6) : Look.card))
    }

    @ViewBuilder private var sign: some View {
        switch row.state {
        case .needsYou: Image(systemName: "hand.raised.fill").font(.title3).foregroundStyle(Look.accent)
        case .done: Image(systemName: "checkmark.circle.fill").font(.title3).foregroundStyle(Look.good)
        case .working: Image(systemName: "ellipsis").font(.body).foregroundStyle(Look.quiet)
            // Still in a picture: a moving sign is drawn differently each time.
            .symbolEffect(.variableColor.iterative, isActive: model.pretendTime == nil)
        }
    }
}

/// Under a session's row: what it is on (the last request the home session handed it), and
/// its last report in a line with how long ago it came; a tap shows the whole report.
struct ReportLines: View {
    let model: EyesModel
    let row: AttentionRow
    var body: some View {
        let open = model.reportsOpen.contains(row.key)
        let state = row.report.state
        let colour = state == "blocked" || state == "needs a decision" ? Look.accent : state == "done" ? Look.good : Look.quiet
        VStack(alignment: .leading, spacing: 4) {
            if !row.report.request.isEmpty {
                Label { Text("On: \(row.report.request)").lineLimit(1) } icon: { Image(systemName: "arrow.turn.down.right") }
                    .font(.footnote).foregroundStyle(Look.quiet)
            }
            if !row.reportWords.isEmpty {
                Button { model.toggleReport(row.key) } label: {
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Image(systemName: open ? "chevron.down" : "text.bubble").font(.caption)
                        Text(row.reportWords).font(.footnote).lineLimit(open ? 3 : 1).multilineTextAlignment(.leading)
                        Spacer(minLength: 0)
                    }
                    .foregroundStyle(colour).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(Text(row.reportWords))
                .accessibilityHint(Text(open ? "Shows only its first line" : "Shows the whole report"))
                if open, !row.report.text.isEmpty {
                    Text(Words.format(row.report.text)).font(.footnote).foregroundStyle(.white)
                        .frame(maxWidth: .infinity, alignment: .leading).padding(10)
                        .background(Look.card, in: RoundedRectangle(cornerRadius: 10))
                        .textSelection(.enabled)
                }
            }
        }
    }
}

/// The Attention screen: every session of the Mac and of the computers paired with it, in
/// three groups — needs you, working, done — and what waits answered right there.
struct AttentionPage: View {
    let model: EyesModel
    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                if model.attentionAsk != nil, model.current?.id == model.attentionAsk {
                    Button { model.attentionAsk = nil; model.asksAside = true; model.opened = nil } label: { Label("Attention", systemImage: "chevron.left") }
                        .buttonStyle(.plain).foregroundStyle(Look.accent).font(.headline)
                } else { Text("Attention").font(.title2.weight(.bold)) }
                Spacer()
                Button("Done") { model.attentionOpen = false }.buttonStyle(.plain).foregroundStyle(Look.accent).font(.headline)
            }
            if let ask = model.current, ask.id == model.attentionAsk {
                AskCard(model: model, ask: ask, more: 0, answer: model.onAnswer, draft: model.draft).id(ask.id)
            } else {
                TimelineView(.periodic(from: .now, by: 30)) { moment in
                    let now = model.pretendTime ?? moment.date
                    // The home session has its card above the groups, never in them.
                    let rows = model.regularRows(now)
                    if model.hasHome { HomeCard(model: model, now: now) }
                    ScrollView {
                        VStack(alignment: .leading, spacing: 18) {
                            if rows.isEmpty {
                                Text(!model.there ? "Not connected to \(model.mac ?? "the Mac")."
                                     : model.hasHome ? "No other Claude session runs on \(model.mac ?? "the Mac") or the computers paired with it."
                                     : "No Claude session runs on \(model.mac ?? "the Mac") or the computers paired with it.")
                                    .foregroundStyle(Look.quiet).padding(.top, 30).frame(maxWidth: .infinity)
                            }
                            ForEach([AttentionState.needsYou, .working, .done], id: \.self) { state in
                                let group = rows.filter { $0.state == state }
                                if !group.isEmpty {
                                    VStack(alignment: .leading, spacing: 8) {
                                        HStack(spacing: 8) {
                                            Text(attentionHeading(state: state)).font(.headline).foregroundStyle(state == .needsYou ? Look.accent : .white)
                                            Text("\(group.count)").font(.subheadline.weight(.bold)).foregroundStyle(state == .needsYou ? .black : Look.quiet)
                                                .padding(.horizontal, 8).padding(.vertical, 1)
                                                .background(state == .needsYou ? Look.accent : Look.card, in: Capsule())
                                        }
                                        ForEach(group, id: \.key) { row in AttentionRowView(model: model, row: row) }
                                    }
                                }
                            }
                        }
                        .frame(maxWidth: 640)
                    }
                }
            }
        }
        .frame(maxWidth: 640, maxHeight: .infinity, alignment: .top)
    }
}

/// The time, and how to be heard. Small above the home screen's lists.
struct Idle: View {
    let model: EyesModel
    var small = false
    var body: some View {
        TimelineView(.periodic(from: .now, by: 20)) { moment in
            VStack(spacing: small ? 4 : 10) {
                Text(model.pretendTime ?? moment.date, format: .dateTime.hour().minute()).font(.system(size: small ? 54 : 96, weight: .thin)).monospacedDigit()
                    .lineLimit(1).minimumScaleFactor(0.3)
                if model.following {
                    Text("Touch the screen or say “stop” to stop").font(.title3.weight(.semibold)).foregroundStyle(Look.accent)
                    if model.watched { Label("The camera is shown on your Mac", systemImage: "video.fill").font(.headline).foregroundStyle(Look.accent) }
                }
                else if !model.attending { Text("Not listening here. Nothing is shown or heard until you press the button.").foregroundStyle(Look.quiet).multilineTextAlignment(.center) }
                else if model.speaking { Label("Speaking", systemImage: "speaker.wave.2.fill").foregroundStyle(Look.accent) }
                else if model.there, model.microphoneOn {
                    Text(model.names.first.map { "Press Talk, or say “\($0)”" } ?? "Press Talk to talk to Claude").foregroundStyle(Look.quiet)
                }
                else if model.there { Text("The microphone is off").foregroundStyle(Look.quiet) }
            }
        }
    }
}

/// Text Claude shows.
struct ShownCard: View {
    let shown: ShownText
    let dismiss: () -> Void
    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            if !shown.title.isEmpty { Text(shown.title).font(.title.weight(.bold)) }
            ScrollView { Text(Words.format(shown.text)).font(.title3).frame(maxWidth: .infinity, alignment: .leading) }
            Button("OK", action: dismiss).buttonStyle(Big(colour: Look.card))
        }
        .padding(22).frame(maxWidth: 640).background(Look.card, in: RoundedRectangle(cornerRadius: 22))
    }
}

/// The passing notice over a layer of the screen (`shown`: that layer is the one in front).
struct Toasts: ViewModifier {
    let model: EyesModel
    let shown: Bool
    func body(content: Content) -> some View {
        content
            .overlay(alignment: .top) {
                if shown, let toast = model.toast {
                    ToastBanner(toast: toast, opens: model.toastOpens, open: { model.openToast() }, dismiss: { model.onDismissToast() }).id(toast.id)
                }
            }
            // Still in a picture.
            .animation(model.pretendTime == nil ? .easeOut(duration: 0.25) : nil, value: model.toast?.id)
    }
}

/// A passing notice: "Fix the login finished", with the session's folder and branch under
/// it. It comes in at the top, over whatever is there, and goes by itself after a few
/// seconds; it takes no focus and asks nothing. A tap opens its session (the arrow says so),
/// or else puts it away; so does a swipe up.
struct ToastBanner: View {
    let toast: Toast
    let opens: Bool
    let open: () -> Void
    let dismiss: () -> Void
    @State private var drag: CGFloat = 0

    private var sign: (String, Color) {
        switch toast.kind {
        case "done": ("checkmark.circle.fill", Look.good)
        case "idle": ("ellipsis.bubble.fill", Look.accent)
        case "question": ("questionmark.circle.fill", Look.accent)
        case "permission": ("hand.raised.fill", Look.accent)
        case "error": ("exclamationmark.triangle.fill", Look.bad)
        case "reminder": ("bell.fill", Look.accent)
        case "alarm": ("alarm.fill", Look.accent)
        default: ("info.circle.fill", Look.quiet)
        }
    }

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: sign.0).font(.title2).foregroundStyle(sign.1).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text(toast.title).font(.headline).lineLimit(2)
                    if toast.count > 1 {
                        Text("×\(toast.count)").font(.subheadline.weight(.bold)).foregroundStyle(Look.quiet)
                            .accessibilityLabel(Text("\(toast.count) times"))
                    }
                }
                if !toast.text.isEmpty { Text(toast.text).font(.subheadline).foregroundStyle(Look.quiet).lineLimit(2) }
            }
            Spacer(minLength: 4)
            if opens { Image(systemName: "chevron.right").font(.headline).foregroundStyle(Look.quiet).accessibilityHidden(true) }
        }
        .padding(.horizontal, 16).padding(.vertical, 12)
        .frame(maxWidth: 560)
        .background(Color(white: 0.17), in: RoundedRectangle(cornerRadius: 18))
        .overlay(RoundedRectangle(cornerRadius: 18).stroke(Color.white.opacity(0.08)))
        .shadow(color: .black.opacity(0.5), radius: 12, y: 4)
        .padding(.horizontal, 12).padding(.top, 6)
        .offset(y: min(0, drag))
        .contentShape(Rectangle())
        .onTapGesture { opens ? open() : dismiss() }
        .gesture(DragGesture(minimumDistance: 8)
            .onChanged { drag = $0.translation.height }
            .onEnded { if $0.translation.height < -24 { dismiss() }; drag = 0 })
        .transition(.move(edge: .top).combined(with: .opacity))
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(opens ? .isButton : [])
        .accessibilityHint(Text(opens ? "Opens the session." : ""))
        .accessibilityAction(named: Text("Dismiss"), dismiss)
    }
}

/// An alarm of the home session that rings: it has the screen until Done or Snooze (here, at
/// the Mac's notch or on another phone), and sounds now and then while the app is open.
struct AlarmCard: View {
    let alarm: DeviceReminder
    let others: Int
    let done: () -> Void
    let snooze: () -> Void
    var body: some View {
        VStack(spacing: 18) {
            Image(systemName: "alarm.fill").font(.system(size: 54)).foregroundStyle(Look.accent).accessibilityHidden(true)
            VStack(spacing: 6) {
                Text("ALARM").font(.caption.weight(.bold)).foregroundStyle(Look.accent)
                Text(alarm.text).font(.title.weight(.bold)).multilineTextAlignment(.center).lineLimit(5).minimumScaleFactor(0.6)
                if !alarm.missed.isEmpty { Text(alarm.missed.prefix(1).uppercased() + alarm.missed.dropFirst()).font(.callout).foregroundStyle(Look.quiet) }
                if others > 0 { Text("\(others) more ringing").font(.callout).foregroundStyle(Look.quiet) }
            }
            VStack(spacing: 10) {
                Button(action: done) { Label("Done", systemImage: "checkmark").frame(maxWidth: .infinity) }.buttonStyle(Big(colour: Look.accent))
                Button(action: snooze) { Label("Snooze 10 min", systemImage: "zzz").frame(maxWidth: .infinity) }.buttonStyle(Big(colour: Look.card))
            }
        }
        .padding(24).frame(maxWidth: 560)
        .background(Look.accent.opacity(0.16), in: RoundedRectangle(cornerRadius: 24))
        .overlay(RoundedRectangle(cornerRadius: 24).stroke(Look.accent.opacity(0.8), lineWidth: 2))
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text("Alarm: \(alarm.text)"))
    }
}

/// The home session's open tasks (its tasks.md), from its conversation: read here, and one
/// ticked off is marked done there by the Mac.
public struct TasksSheet: View {
    let model: EyesModel
    public init(model: EyesModel) { self.model = model }
    public var body: some View {
        ZStack {
            Look.ground.ignoresSafeArea()
            VStack(alignment: .leading, spacing: 14) {
                HStack {
                    Text("Tasks").font(.title2.weight(.bold))
                    Spacer()
                    Button("Done") { model.tasksOpen = false }.buttonStyle(.plain).foregroundStyle(Look.accent).font(.headline)
                }
                Text("What \(model.homeTitle.isEmpty ? "Home" : model.homeTitle) keeps for you to do. Tick one when it is done.")
                    .font(.footnote).foregroundStyle(Look.quiet)
                if !model.nextLine(model.pretendTime ?? Date()).isEmpty {
                    Label(model.nextLine(model.pretendTime ?? Date()), systemImage: "bell").font(.subheadline).foregroundStyle(Look.quiet)
                }
                ScrollView {
                    VStack(spacing: 8) {
                        if model.tasks.isEmpty {
                            Text("No open tasks.").foregroundStyle(Look.quiet).padding(.top, 40)
                        }
                        ForEach(Array(model.tasks.enumerated()), id: \.offset) { _, task in
                            Button { model.onTaskDone(task) } label: {
                                HStack(alignment: .firstTextBaseline, spacing: 12) {
                                    Image(systemName: "circle").font(.title3).foregroundStyle(Look.accent)
                                    Text(Words.format(task)).font(.body).multilineTextAlignment(.leading).frame(maxWidth: .infinity, alignment: .leading)
                                }
                                .padding(.horizontal, 14).padding(.vertical, 12)
                                .background(Look.card, in: RoundedRectangle(cornerRadius: 12))
                            }
                            .buttonStyle(.plain)
                            .accessibilityLabel(Text(task))
                            .accessibilityHint(Text("Marks it done"))
                        }
                    }
                }
            }
            .padding(20)
        }
        .foregroundStyle(.white)
        .preferredColorScheme(.dark)
        .frame(minWidth: 380, minHeight: 520)
    }
}

/// The sign that the camera is being used. It cannot be missed, and nothing hides it.
struct LookingSign: View {
    var body: some View {
        ZStack {
            Look.accent.ignoresSafeArea()
            VStack(spacing: 16) {
                Image(systemName: "camera.fill").font(.system(size: 84))
                Text("Claude is looking").font(.largeTitle.weight(.bold))
                Text("One photo, because it was asked for. It is not kept.").font(.title3)
            }
            .multilineTextAlignment(.center).padding(30)
        }
        .accessibilityElement(children: .combine)
    }
}

/// The sign that the Mac shows what the camera sees. It stays for as long as that lasts,
/// above everything else, and stops it with one touch.
struct WatchedBar: View {
    let mac: String
    let stop: () -> Void
    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: "video.fill").font(.title2)
            VStack(alignment: .leading, spacing: 2) {
                Text("The camera is shown on \(mac)").font(.headline)
                Text("Only there, and it is not kept.").font(.subheadline)
            }
            Spacer(minLength: 8)
            Button("Stop", action: stop).font(.headline).padding(.horizontal, 18).padding(.vertical, 10)
                .background(Color.black.opacity(0.35), in: Capsule()).buttonStyle(.plain)
        }
        .padding(.horizontal, 18).padding(.vertical, 12)
        .frame(maxWidth: .infinity)
        .background(Look.accent)
        .accessibilityElement(children: .contain)
    }
}

/// The Talk button: a tap starts and the next tap ends; held down, letting go ends. As the
/// key on the Mac: the words are read before they are sent, and nothing sends them by itself.
struct TalkButton: View {
    let model: EyesModel
    /// On the home screen: the button says where what is said goes — the session marked with
    /// the mic, or a new session when none is.
    var showsTarget = false
    /// "Fix the login redirect · shop", or "New session".
    private var target: String {
        guard let session = model.talkTarget else { return "New session" }
        let folder = session.line.components(separatedBy: " · ").first ?? ""
        return [session.title, folder == session.title ? "" : folder].filter { !$0.isEmpty }.joined(separator: " · ")
    }
    var body: some View {
        let (title, sign, colour): (String, String, Color) =
            model.talking ? ("Tap when you are done", "stop.fill", Look.bad)
            : model.understanding ? ("Understanding…", "ellipsis", Look.card)
            : ("Talk", "mic.fill", Look.accent)
        return VStack(spacing: 3) {
            Label(title, systemImage: sign).font(.title3.weight(.semibold))
            if showsTarget, model.there {
                Label(target, systemImage: model.talkTarget == nil ? "plus.bubble" : model.talkTarget?.home == true ? "house.fill" : "arrow.right.circle")
                    .font(.footnote.weight(.medium)).lineLimit(1).opacity(0.85)
            }
        }
            .frame(maxWidth: .infinity).padding(.vertical, showsTarget && model.there ? 11 : 18).padding(.horizontal, 12)
            .background(colour, in: RoundedRectangle(cornerRadius: 14))
            .overlay(RoundedRectangle(cornerRadius: 14).stroke(Color.white.opacity(0.14)))
            .opacity(model.there && !model.understanding ? 1 : 0.5)
            .contentShape(Rectangle())
            .gesture(DragGesture(minimumDistance: 0)
                .onChanged { _ in if !model.talkPressed { model.talkPressed = true; model.onTalkDown() } }
                .onEnded { _ in model.talkPressed = false; model.onTalkUp() })
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(model.talking ? "Stop talking" : (showsTarget ? "Talk to \(target)" : "Talk")))
            .accessibilityAddTraits(.isButton)
            .accessibilityAction { model.onTalkDown(); model.onTalkUp() }
    }
}

/// While the Talk button records, and while the Mac understands what was said.
struct TalkCard: View {
    let model: EyesModel
    var body: some View {
        VStack(spacing: 18) {
            Image(systemName: model.talking ? "waveform" : "ellipsis").font(.system(size: 54)).foregroundStyle(Look.accent)
                .symbolEffect(.variableColor.iterative, isActive: model.talking && model.pretendTime == nil)
            Text(model.talkWords.isEmpty ? (model.talking ? "Speak…" : "Understanding…") : model.talkWords)
                .font(.title2).multilineTextAlignment(.center)
            Text("You read the words before they are sent.").font(.footnote).foregroundStyle(Look.quiet)
            Button("Cancel") { model.onCancelTalk() }.buttonStyle(.plain).foregroundStyle(Look.quiet).font(.headline).padding(.top, 4)
        }
    }
}

/// A button to be hit from an arm's length.
struct Big: ButtonStyle {
    var colour: Color
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.font(.title3.weight(.semibold)).frame(maxWidth: .infinity).padding(.vertical, 16)
            .background(colour.opacity(configuration.isPressed ? 0.6 : 1), in: RoundedRectangle(cornerRadius: 14))
            .overlay(RoundedRectangle(cornerRadius: 14).stroke(Color.white.opacity(0.14)))
    }
}

/// A long text shows its first lines and "Show more"; opened, all of it and "Show less".
/// How many lines are first shown: as many as `room` (points) holds, from `least` to `most`.
struct ClampedText: View {
    let text: String
    let font: Font
    var most = 6
    var least = 2
    var room: CGFloat = .infinity
    @State private var open = false
    /// How tall the text is whole, as shown, and one line of it.
    @State private var whole: CGFloat = 0
    @State private var shown: CGFloat = 0
    @State private var line: CGFloat = 0
    private var lines: Int {
        guard line > 0, room.isFinite else { return most }
        return max(least, min(most, Int(room / line)))
    }
    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(text).font(font).lineLimit(open ? nil : lines).fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { shown = $0 }
                .background(alignment: .topLeading) {
                    ZStack(alignment: .topLeading) {
                        Text(text).font(font).fixedSize(horizontal: false, vertical: true).frame(maxWidth: .infinity, alignment: .leading)
                            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { whole = $0 }
                        Text("Ag").font(font).fixedSize()
                            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { line = $0 }
                    }
                    .hidden().accessibilityHidden(true)
                }
            if open || whole > shown + 1 {
                Button { withAnimation(.easeInOut(duration: 0.2)) { open.toggle() } } label: {
                    Label(open ? "Show less" : "Show more", systemImage: open ? "chevron.up" : "chevron.down")
                }
                .buttonStyle(.plain).font(.callout.weight(.semibold)).foregroundStyle(Look.accent)
                .accessibilityHint(Text(open ? "Shows the first lines only" : "Shows all of the text"))
            }
        }
    }
}

/// A question or a permission of Claude's, answered here as at the Mac.
struct AskCard: View {
    let model: EyesModel
    let ask: AskItem
    /// How many more wait behind this one.
    let more: Int
    let answer: (AskItem, AskReply) -> Void
    @Bindable var draft: AskDraft
    /// The "Something else…" box has the keyboard: only after a tap on it, or on words that
    /// were spoken, never while voice is in use.
    @FocusState private var ownFocused: Bool
    @Environment(\.dynamicTypeSize) private var typeSize
    /// How tall what a permission would run is, laid out whole.
    @State private var detailHeight: CGFloat = 0
    /// How tall the question's scrolling part is on the screen, and its options laid out.
    @State private var viewport: CGFloat = 0
    @State private var optionsHeight: CGFloat = 0
    private static let ownBox = "own"
    private var at: Int { draft.at }
    private var picked: Set<String> { draft.picked }
    private var own: String { draft.own }

    private var from: String {
        // How many more wait is said on the button back to the list.
        return ask.session.title.isEmpty ? ask.place : ask.session.title
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 8) {
                Text(from).font(.callout).foregroundStyle(Look.quiet).lineLimit(1)
                Spacer(minLength: 4)
                // Back to the home screen: this one, and any other, waits in its Pending list.
                Button { model.asksAside = true; model.opened = nil } label: {
                    Label(more > 0 ? "All \(more + 1)" : "Later", systemImage: "list.bullet")
                }
                .buttonStyle(.plain).foregroundStyle(Look.accent).font(.callout.weight(.semibold))
            }
            if ask.kind == .permission { permission } else if at < ask.questions.count { question(ask.questions[at]) }
            // Not here: the session's own window on the Mac asks it, as without this phone.
            if !ownFocused {
                Button("Answer in the window on the Mac") { answer(ask, .terminal) }
                    .buttonStyle(.plain).foregroundStyle(Look.quiet).font(.callout).frame(maxWidth: .infinity)
            }
        }
        .padding(22).frame(maxWidth: 640).background(Look.card, in: RoundedRectangle(cornerRadius: 22))
        .onChange(of: model.talking) { _, now in if now { ownFocused = false } }
    }

    private var permission: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Allow \(ask.tool)?").font(.title.weight(.bold)).lineLimit(2).minimumScaleFactor(0.6)
            // What it would run: a short one in its box, a long one takes the room there is
            // and scrolls, with Deny and Allow always below it.
            ScrollView {
                Text(ask.detail).font(.system(.body, design: .monospaced)).frame(maxWidth: .infinity, alignment: .leading)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { detailHeight = $0 }
            }
            .frame(maxHeight: detailHeight > 220 ? .infinity : 220)
            #if os(iOS)
            .scrollIndicatorsFlash(onAppear: true)
            #endif
            HStack(spacing: 12) {
                Button("Deny") { answer(ask, .deny) }.buttonStyle(Big(colour: Look.bad.opacity(0.55)))
                Button("Allow") { answer(ask, .allow) }.buttonStyle(Big(colour: Look.good.opacity(0.7)))
            }
        }
    }

    /// The question, its options and the "Something else…" box scroll together; a long
    /// question shows its first lines, with "Show more", so that the options are seen without
    /// scrolling. Speaking an answer stays below, out of the scroll.
    @ViewBuilder private func question(_ q: AskQuestion) -> some View {
        if ask.questions.count > 1 { Text("\(at + 1) of \(ask.questions.count)").font(.callout).foregroundStyle(Look.quiet) }
        ScrollViewReader { reader in
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    // As many lines as leave the options in sight below it, with "Show more"
                    // (about 34 points); when there are too many for that, the first ones.
                    ClampedText(text: q.question, font: .title2.weight(.semibold), most: typeSize >= .xxLarge ? 4 : 6,
                                room: viewport > 0 ? viewport - min(optionsHeight, viewport * 0.75) - 14 - 34 : .infinity)
                        .id("question \(at)")
                    VStack(spacing: 10) {
                        VStack(spacing: 10) {
                            ForEach(q.options, id: \.label) { option in
                                Button {
                                    if q.multi { if picked.contains(option.label) { draft.picked.remove(option.label) } else { draft.picked.insert(option.label) } }
                                    else { give(q, option.label) }
                                } label: {
                                    VStack(alignment: .leading, spacing: 3) {
                                        HStack(alignment: .firstTextBaseline) {
                                            if q.multi { Image(systemName: picked.contains(option.label) ? "checkmark.square.fill" : "square") }
                                            Text(option.label).multilineTextAlignment(.leading)
                                        }
                                        if !option.description.isEmpty {
                                            Text(option.description).font(.callout.weight(.regular)).foregroundStyle(Look.quiet).multilineTextAlignment(.leading)
                                        }
                                    }
                                    .frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 14)
                                }
                                .buttonStyle(Big(colour: Color(white: 0.2)))
                            }
                        }
                        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { optionsHeight = $0 }
                        HStack(spacing: 10) {
                            TextField("Something else…", text: $draft.own).textFieldStyle(.plain).font(.title3).padding(12)
                                .background(Color(white: 0.2), in: RoundedRectangle(cornerRadius: 12))
                                .focused($ownFocused)
                                .onSubmit { send(q) }
                            if q.multi || !own.trimmingCharacters(in: .whitespaces).isEmpty {
                                Button("Send") { send(q) }.buttonStyle(Big(colour: Look.accent)).frame(width: 110)
                                    .disabled(picked.isEmpty && own.trimmingCharacters(in: .whitespaces).isEmpty)
                            }
                        }
                        .id(AskCard.ownBox)
                    }
                }
            }
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { viewport = $0 }
            #if os(iOS)
            .scrollIndicatorsFlash(onAppear: true)
            #endif
            // The keyboard must not cover the box: it is scrolled into view as the keyboard
            // comes, and again once the room it leaves is known.
            .onChange(of: ownFocused) { _, now in
                guard now else { return }
                withAnimation { reader.scrollTo(AskCard.ownBox, anchor: .bottom) }
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { withAnimation { reader.scrollTo(AskCard.ownBox, anchor: .bottom) } }
            }
            .onChange(of: at) { _, _ in reader.scrollTo("question \(at)", anchor: .top) }
        }
        // While the keyboard is up, the room is the box's.
        if !ownFocused { spoken }
    }

    /// "Speak an answer": the phone records until the button is pressed again, the Mac
    /// understands it, and the words wait here to be read before they are sent — as at the
    /// notch, they never go by themselves.
    @ViewBuilder private var spoken: some View {
        let mine = model.answering && (model.talking || model.understanding)
        if mine {
            HStack(alignment: .top, spacing: 12) {
                Image(systemName: model.talking ? "waveform" : "ellipsis").font(.title2).foregroundStyle(Look.accent)
                    .symbolEffect(.variableColor.iterative, isActive: model.talking && model.pretendTime == nil)
                // The last words said, when they are many: the buttons below stay on the screen.
                Text(model.talkWords.isEmpty ? (model.talking ? "Speak, then press Stop." : "Understanding…") : model.talkWords)
                    .font(.title3).lineLimit(4).truncationMode(.head).frame(maxWidth: .infinity, alignment: .leading).fixedSize(horizontal: false, vertical: true)
            }
        } else if !draft.heard.isEmpty {
            // Not editable as it is: a tap puts the words in the box above, with the keyboard.
            Button { draft.own = draft.heard; draft.heard = ""; ownFocused = true } label: {
                VStack(alignment: .leading, spacing: 4) {
                    Text("“\(draft.heard)”").font(.title3).lineLimit(4).fixedSize(horizontal: false, vertical: true).multilineTextAlignment(.leading)
                    Label("Tap to edit", systemImage: "pencil").font(.footnote).foregroundStyle(Look.quiet)
                }
                .frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityHint(Text("Puts the words in the box to edit them"))
        }
        if !draft.heardNote.isEmpty, !mine { Text(draft.heardNote).font(.callout).foregroundStyle(Look.bad) }
        HStack(spacing: 10) {
            if model.talking && model.answering {
                Button { model.onSpeakAnswer() } label: { Label("Stop", systemImage: "stop.fill") }.buttonStyle(Big(colour: Look.bad))
            } else if mine {
                Button {} label: { Label("Understanding…", systemImage: "ellipsis") }.buttonStyle(Big(colour: Color(white: 0.2))).disabled(true)
            } else {
                Button { model.onSpeakAnswer() } label: { Label(draft.heard.isEmpty ? "Speak an answer" : "Speak again", systemImage: "mic.fill") }
                    .buttonStyle(Big(colour: Color(white: 0.2)))
                    .disabled(!model.there || model.talking || model.understanding)
                if !draft.heard.isEmpty {
                    Button("Send this answer") { model.give(draft.heard) }.buttonStyle(Big(colour: Look.accent))
                }
            }
        }
    }

    /// Several choices of one question are joined with ", ", own words last.
    private func send(_ q: AskQuestion) {
        let typed = own.trimmingCharacters(in: .whitespaces)
        var parts = q.options.map(\.label).filter { picked.contains($0) }
        if !typed.isEmpty { parts.append(typed) }
        guard !parts.isEmpty else { return }
        give(q, parts.joined(separator: ", "))
    }

    private func give(_ q: AskQuestion, _ text: String) {
        draft.answers[q.question] = text
        draft.picked = []; draft.own = ""; draft.heard = ""; draft.heardNote = ""
        if at + 1 < ask.questions.count { draft.at += 1 } else { answer(ask, .answers(answers: draft.answers)) }
    }
}

/// Pairing: which Mac, and the code it shows.
struct PairView: View {
    @Bindable var model: EyesModel
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text("Droid Eyes").font(.largeTitle.weight(.bold))
                Text("A screen, a voice, ears and eyes for Claude on your Mac. On the Mac, in Droid Ears: Settings › Devices › Show a code.")
                    .foregroundStyle(Look.quiet)
                ForEach(model.found) { mac in
                    Button { model.chosen = mac.id } label: {
                        HStack { Image(systemName: model.chosen == mac.id ? "largecircle.fill.circle" : "circle"); Text(mac.name); Spacer() }.padding(.horizontal, 14)
                    }.buttonStyle(Big(colour: Look.card))
                }
                if model.found.isEmpty { Text("Looking for a Mac with Droid Ears on this network…").foregroundStyle(Look.quiet) }
                Button { model.chosen = "typed" } label: {
                    HStack { Image(systemName: model.chosen == "typed" ? "largecircle.fill.circle" : "circle"); Text("Another address"); Spacer() }.padding(.horizontal, 14)
                }.buttonStyle(Big(colour: Look.card))
                if model.chosen == "typed" {
                    TextField("mac.local or 192.168.1.20", text: $model.typedAddress).textFieldStyle(.plain).font(.title3).padding(12)
                        .background(Look.card, in: RoundedRectangle(cornerRadius: 12)).autocorrectionDisabled()
                }
                TextField("Code", text: $model.code).textFieldStyle(.plain).font(.system(.largeTitle, design: .monospaced)).padding(12)
                    .background(Look.card, in: RoundedRectangle(cornerRadius: 12))
                    #if os(iOS)
                    .keyboardType(.numberPad)
                    #endif
                Button(model.pairing ? "Pairing…" : "Pair") { model.onPair() }.buttonStyle(Big(colour: Look.accent))
                    .disabled(model.pairing || model.chosen == nil || model.code.filter(\.isNumber).count != 6)
                if !model.pairNote.isEmpty { Text(model.pairNote).foregroundStyle(Look.bad) }
                Text("This device’s key: \(model.fingerprint)").font(.footnote).foregroundStyle(Look.quiet)
            }
            .padding(24).frame(maxWidth: 560)
        }
    }
}

/// The switches on the phone itself. Off here wins over anything the Mac asks.
struct DeviceSettings: View {
    @Bindable var model: EyesModel
    var body: some View {
        Form {
            Section {
                TextField("Name", text: $model.name).onSubmit { model.onSwitches() }
            } header: { Text("This device") } footer: { Text("The Mac shows this name. Its place (kitchen, droid…) is set on the Mac.") }
            Section {
                Toggle("Camera", isOn: Binding(get: { model.cameraOn }, set: { model.cameraOn = $0; model.onSwitches() }))
                Toggle("Microphone", isOn: Binding(get: { model.microphoneOn }, set: { model.microphoneOn = $0; model.onSwitches() }))
                Toggle("Messages and questions", isOn: Binding(get: { model.messagesOn }, set: { model.messagesOn = $0; model.onSwitches() }))
            } header: { Text("What Claude may use") } footer: {
                Text("A photo is taken only when asked for, one at a time, and this screen says so while it is taken. Photos and sound are not kept. Until the name is said, no sound leaves this device. Everything goes to your Mac only, encrypted, on your own network.")
            }
            Section {
                LabeledContent("Voice", value: model.voiceName)
                Button("Hear it") { model.onTryVoice() }
            } header: { Text("Reading aloud") } footer: {
                Text((model.voiceNatural
                     ? "The most natural voice on this device for its language."
                     : "This is the small built-in voice, which sounds synthetic. For a natural one, download an Enhanced or Premium voice once: Settings › Accessibility › Spoken Content › Voices. Droid Eyes then uses it by itself.")
                     + " Answers are read in the Mac's voice when it makes one (Droid Ears › Settings › Devices); this one is used when it does not.")
            }
            Section {
                LabeledContent("Paired with", value: model.mac ?? "—")
                LabeledContent("This device’s key", value: model.fingerprint)
                Button("Forget this Mac", role: .destructive) { model.onUnpair(); model.settingsOpen = false }
            }
            Section { Button("Done") { model.onSwitches(); model.settingsOpen = false } }
        }
        .formStyle(.grouped)
        .frame(minWidth: 380, minHeight: 520)
        .modifier(Toasts(model: model, shown: model.settingsOpen))
    }
}

/// Claude's sessions on the Mac: pick one, write to it, and choose where what is said
/// aloud here goes.
public struct SessionsSheet: View {
    @Bindable var model: EyesModel
    public init(model: EyesModel) { self.model = model }
    private var session: DeviceSession? { model.sessions.first { $0.id == model.picked } }

    public var body: some View {
        ZStack {
            Look.ground.ignoresSafeArea()
            VStack(alignment: .leading, spacing: 14) {
                HStack {
                    if model.newOpen {
                        Button { model.newOpen = false; model.startNote = "" } label: { Label("Sessions", systemImage: "chevron.left") }.buttonStyle(.plain).foregroundStyle(Look.accent)
                    } else if session != nil {
                        Button { model.picked = nil; model.toldNote = "" } label: { Label("Sessions", systemImage: "chevron.left") }.buttonStyle(.plain).foregroundStyle(Look.accent)
                    } else { Text("Sessions").font(.title2.weight(.bold)) }
                    Spacer()
                    if !model.newOpen, session == nil {
                        Button { model.onNewSession() } label: { Label("New session", systemImage: "plus") }
                            .buttonStyle(.plain).foregroundStyle(Look.accent).font(.headline).disabled(!model.there)
                            .padding(.trailing, 14)
                    }
                    // In the home session's conversation: what it keeps for the user to do.
                    if model.remindersKnown, !model.newOpen, session?.home == true {
                        Button { model.tasksOpen = true } label: { Label(model.tasks.isEmpty ? "Tasks" : "Tasks \(model.tasks.count)", systemImage: "checklist") }
                            .buttonStyle(.plain).foregroundStyle(Look.accent).font(.headline)
                            .padding(.trailing, 14)
                    }
                    Button("Done") { model.sessionsOpen = false }.buttonStyle(.plain).foregroundStyle(Look.accent).font(.headline)
                }
                // A question waits on the home screen, which this sheet covers.
                if !model.asks.isEmpty, !(session?.waiting ?? false) || model.newOpen {
                    answerIt(model.asks.count == 1 ? "Claude asks you something. Answer it" : "\(model.asks.count) questions wait for you. Answer them")
                }
                if model.newOpen { newSession } else if let session { write(to: session) } else { list }
            }
            .padding(20)
        }
        // At the top, away from the writing box and the keyboard at the bottom.
        .modifier(Toasts(model: model, shown: model.sessionsOpen && !model.tasksOpen))
        .sheet(isPresented: $model.tasksOpen) { TasksSheet(model: model) }
        .foregroundStyle(.white)
        .preferredColorScheme(.dark)
        .frame(minWidth: 380, minHeight: 520)
    }

    private func colour(_ session: DeviceSession) -> Color {
        switch session.state { case .needsYou: Look.accent; case .working: Look.quiet; case .done: Look.good }
    }
    private var now: Date { model.pretendTime ?? Date() }

    private var list: some View {
        ScrollView {
            VStack(spacing: 10) {
                if model.starting { startProgress }
                if !model.startNote.isEmpty {
                    if model.startFailed { startProblem } else {
                        Label(model.startNote, systemImage: "checkmark.circle.fill")
                            .foregroundStyle(Look.good).font(.callout).frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
                // The home session first, apart: the one that runs the others.
                if model.hasHome { HomeCard(model: model, now: now, inList: true).padding(.bottom, 6) }
                if model.otherSessions.isEmpty {
                    Text(model.hasHome ? "No other Claude session runs on \(model.mac ?? "the Mac") right now." : "No Claude session runs on \(model.mac ?? "the Mac") right now.")
                        .foregroundStyle(Look.quiet).padding(.top, model.hasHome ? 16 : 40)
                }
                ForEach(model.otherSessions, id: \.id) { session in
                    Button { model.picked = session.id; model.toldNote = "" } label: {
                        HStack(spacing: 12) {
                            Circle().fill(colour(session)).frame(width: 12, height: 12)
                            VStack(alignment: .leading, spacing: 3) {
                                Label { Text(session.title) } icon: { if session.home { Image(systemName: "house.fill") } }
                                    .labelStyle(.titleAndIcon).font(.title3.weight(.semibold)).lineLimit(2).multilineTextAlignment(.leading)
                                Text(session.statusLine(now)).font(.subheadline).foregroundStyle(Look.quiet).lineLimit(1)
                            }
                            Spacer(minLength: 4)
                            if session.chosen { Image(systemName: "mic.fill").foregroundStyle(Look.accent).accessibilityLabel(Text("what is said aloud goes here")) }
                            Image(systemName: "chevron.right").foregroundStyle(Look.quiet)
                        }
                        .padding(16).frame(maxWidth: .infinity, alignment: .leading)
                        .background(Look.card, in: RoundedRectangle(cornerRadius: 14))
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }

    /// A new session: one of the Mac's recent project folders, and what to say first. The
    /// Mac opens a new iTerm2 tab with Claude there.
    @ViewBuilder private var newSession: some View {
        Text("New session").font(.title2.weight(.bold))
        Text("Claude starts in a new iTerm2 tab on \(model.mac ?? "the Mac"), in the folder you pick.").font(.footnote).foregroundStyle(Look.quiet)
        ScrollView {
            VStack(spacing: 8) {
                if model.foldersLoading {
                    Text("Asking \(model.mac ?? "the Mac") for its folders…").foregroundStyle(Look.quiet).padding(.top, 30)
                } else if model.folders.isEmpty {
                    Text(model.foldersNote.isEmpty ? "No recent project folder was found on the Mac." : model.foldersNote)
                        .foregroundStyle(Look.quiet).padding(.top, 30).multilineTextAlignment(.center)
                }
                ForEach(model.folders, id: \.path) { folder in
                    let picked = model.newFolder == folder.path
                    Button { model.newFolder = folder.path; model.startNote = "" } label: {
                        HStack(spacing: 12) {
                            Image(systemName: picked ? "checkmark.circle.fill" : "folder").font(.title3)
                                .foregroundStyle(picked ? Look.accent : Look.quiet).frame(width: 26)
                            VStack(alignment: .leading, spacing: 2) {
                                // The profile Claude starts with there, when not the default one.
                                HStack(spacing: 5) {
                                    Text(folder.name).font(.headline).lineLimit(1)
                                    if !folder.profile.isEmpty { Text("· \(folder.profile)").font(.subheadline).foregroundStyle(Look.quiet).lineLimit(1) }
                                }
                                Text(folder.path).font(.caption).foregroundStyle(Look.quiet).lineLimit(1).truncationMode(.head)
                            }
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, 14).padding(.vertical, 11).frame(maxWidth: .infinity, alignment: .leading)
                        .background(picked ? Look.accent.opacity(0.22) : Look.card, in: RoundedRectangle(cornerRadius: 12))
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(picked ? .isSelected : [])
                }
            }
        }
        .frame(maxHeight: .infinity)
        WordsField(model: model, placeholder: "First message (optional)…", text: $model.firstMessage, spoken: $model.firstSpoken, lines: 1...4)
        if model.starting { startProgress }
        if !model.startNote.isEmpty, model.startFailed { startProblem }
        Button { model.onStart() } label: { Label(model.starting ? "Starting Claude…" : "Start", systemImage: "play.fill").frame(maxWidth: .infinity) }
            .buttonStyle(Big(colour: Look.accent))
            .disabled(model.starting || model.newFolder == nil || !model.there)
    }

    /// While Claude starts on the Mac: what it is at, as far as the phone can tell, and for
    /// how long, counted every second.
    private var startProgress: some View {
        TimelineView(.periodic(from: .now, by: 1)) { context in
            let now = model.pretendTime ?? context.date
            HStack(spacing: 12) {
                ProgressView().tint(Look.accent)
                Text(model.startStage(now)).font(.callout)
                Spacer(minLength: 4)
                Text("\(model.startSeconds(now)) s").font(.callout.monospacedDigit()).foregroundStyle(Look.quiet)
            }
            .padding(.horizontal, 14).padding(.vertical, 11).frame(maxWidth: .infinity, alignment: .leading)
            .background(Look.card, in: RoundedRectangle(cornerRadius: 12))
            .accessibilityElement(children: .combine)
        }
    }

    /// Why Claude did not start, in the Mac's words, and the same start again.
    private var startProblem: some View {
        VStack(alignment: .leading, spacing: 10) {
            Label(model.startNote, systemImage: "exclamationmark.triangle.fill").foregroundStyle(Look.bad).font(.callout)
                .fixedSize(horizontal: false, vertical: true)
            Button { model.onRetry() } label: { Label("Retry", systemImage: "arrow.clockwise") }
                .buttonStyle(.plain).foregroundStyle(Look.accent).font(.headline)
                .disabled(!model.there)
        }
        .padding(14).frame(maxWidth: .infinity, alignment: .leading)
        .background(Look.bad.opacity(0.14), in: RoundedRectangle(cornerRadius: 12))
    }

    @ViewBuilder private func write(to session: DeviceSession) -> some View {
        HStack(spacing: 10) {
            Circle().fill(colour(session)).frame(width: 12, height: 12)
            VStack(alignment: .leading, spacing: 2) {
                Text(session.title).font(.title3.weight(.bold)).lineLimit(1)
                Text(session.statusLine(now)).font(.footnote).foregroundStyle(Look.quiet).lineLimit(1)
            }
            Spacer(minLength: 4)
            Button { model.onChoose(session.chosen ? "" : session.id) } label: { Image(systemName: session.chosen ? "mic.fill" : "mic").font(.title3) }
                .buttonStyle(.plain).foregroundStyle(session.chosen ? Look.accent : Look.quiet)
                .accessibilityLabel(Text(session.chosen ? "Marked: its answers are read here" : "Mark it: read its answers here"))
        }
        if session.chosen { Label("Its answers are read aloud here", systemImage: "speaker.wave.2.fill").font(.footnote).foregroundStyle(Look.accent) }
        else { Text("Tap the mic to hear its answers here.").font(.footnote).foregroundStyle(Look.quiet) }
        // The home session's conversation: what is written may be for another session,
        // which the home session passes on.
        if session.home, model.offersRelay { RelayPicker(model: model, home: session, now: now) }
        // The home session, on a Mac that runs it in a terminal of its own: that terminal,
        // as Claude Code shows itself there; or what was last said, as before.
        if session.home, model.homeTerminal {
            Picker("Show", selection: Binding(get: { model.showTerminal }, set: { model.showTerminal = $0 })) {
                Text("Chat").tag(false)
                Text("Terminal").tag(true)
            }
            .pickerStyle(.segmented)
            if model.showTerminal { HomeTerminalBox(model: model).frame(minHeight: 260) } else { chat }
        } else {
            chat
        }
        // The question waits on the home screen, which this sheet covers.
        if session.waiting { answerIt("Claude asks you something here. Answer it") }
        if session.whyNot.isEmpty, session.home, let preview = model.lensPreview {
            // What the lenses made, in place of the box, until it is sent, edited or let go.
            LensPreviewCard(model: model, preview: preview)
        } else if session.whyNot.isEmpty {
            let via = session.home && model.offersRelay ? model.relayTarget : nil
            if let via {
                Label("To: \(via.title) via \(session.title)", systemImage: "arrow.turn.up.right")
                    .font(.callout.weight(.semibold)).foregroundStyle(Look.accent).lineLimit(1)
            }
            if session.home, model.lensesShown { LensRow(model: model) }
            WordsField(model: model, placeholder: via.map { "Write to \($0.title)…" } ?? "Write to Claude…", text: $model.writing, spoken: $model.writingSpoken, lines: 1...5,
                       label: via.map { "Message for \($0.title), passed on by \(session.title)" } ?? "Message for \(session.title)")
            if !model.talkNote.isEmpty { Text(model.talkNote).font(.callout).foregroundStyle(Look.bad) }
            HStack(spacing: 12) {
                TalkButton(model: model)
                Button { model.onTell() } label: {
                    Label(model.rewriting ? "Rewriting…" : model.telling ? "Sending…" : "Send", systemImage: "paperplane.fill")
                }
                    .buttonStyle(Big(colour: Look.accent))
                    .disabled(model.telling || model.talking || model.rewriting || model.writing.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
            // The lenses that rewrite it when it is sent (or rewrote it already: Edit).
            if session.home, model.lensesShown, let lensed = model.writingLensed?.lenses ?? (model.lensesOn ? model.lenses : nil) {
                Label(model.writingLensed != nil ? "\(lensed.tag) · sent as it is" : "Send rewrites it first: \(lensed.tag)", systemImage: "camera.filters")
                    .font(.footnote.weight(.medium)).foregroundStyle(Look.accent).lineLimit(1)
                    .frame(maxWidth: .infinity, alignment: .trailing)
            }
        } else {
            Text(session.whyNot).font(.callout).foregroundStyle(Look.quiet).padding(14).frame(maxWidth: .infinity, alignment: .leading)
                .background(Look.card, in: RoundedRectangle(cornerRadius: 14))
        }
        if !model.toldNote.isEmpty {
            Label(model.toldNote, systemImage: model.toldFailed ? "exclamationmark.triangle.fill" : "checkmark.circle.fill")
                .foregroundStyle(model.toldFailed ? Look.bad : Look.good).font(.callout)
        }
    }

    /// The way back to the home screen, where the question's card is.
    private func answerIt(_ words: String) -> some View {
        Button { model.asksAside = false; model.sessionsOpen = false } label: {
            Label(words, systemImage: "hand.raised.fill").frame(maxWidth: .infinity, alignment: .leading)
        }
        .buttonStyle(.plain).foregroundStyle(Look.accent).font(.callout.weight(.semibold)).padding(12)
        .background(Look.accent.opacity(0.18), in: RoundedRectangle(cornerRadius: 12))
    }

    /// What was last said in the session: the user's words to the right, Claude's to the
    /// left, the newest at the bottom and in view.
    private var chat: some View {
        ScrollViewReader { reader in
            ScrollView {
                VStack(spacing: 10) {
                    if model.lines.isEmpty {
                        Text("Nothing said yet, or still loading…").font(.footnote).foregroundStyle(Look.quiet).padding(.top, 30)
                    }
                    ForEach(Array(model.lines.enumerated()), id: \.offset) { index, line in
                        HStack {
                            if line.user { Spacer(minLength: 40) }
                            VStack(alignment: line.user ? .trailing : .leading, spacing: 4) {
                                // Rewritten with lenses: their tag; a tap shows the words as
                                // written, when this phone kept them.
                                if line.user, !line.lenses.isEmpty {
                                    let original = model.original(of: line)
                                    Button { model.originalShown = model.originalShown == index ? nil : index } label: {
                                        Label(line.lenses, systemImage: "camera.filters").font(.caption.weight(.semibold))
                                            .foregroundStyle(Look.accent)
                                    }
                                    .buttonStyle(.plain).disabled(original == nil)
                                    .accessibilityHint(Text(original == nil ? "Rewritten by \(model.lensKinds.name)" : "Shows what you wrote"))
                                    if model.originalShown == index, let original {
                                        Text(original).font(.footnote).foregroundStyle(Look.quiet)
                                            .padding(.horizontal, 10).padding(.vertical, 6)
                                            .background(Look.card, in: RoundedRectangle(cornerRadius: 10))
                                    }
                                }
                                Text(Words.format(line.text)).font(.callout)
                                    .padding(.horizontal, 12).padding(.vertical, 9)
                                    .background(line.user ? Look.accent.opacity(0.55) : Look.card, in: RoundedRectangle(cornerRadius: 12))
                                    .textSelection(.enabled)
                            }
                            if !line.user { Spacer(minLength: 40) }
                        }
                        .id(index)
                    }
                }
                .frame(maxWidth: .infinity)
            }
            .onChange(of: model.lines.count) { _, count in if count > 0 { reader.scrollTo(count - 1, anchor: .bottom) } }
            .onAppear { if !model.lines.isEmpty { reader.scrollTo(model.lines.count - 1, anchor: .bottom) } }
        }
        .frame(maxHeight: .infinity)
    }
}

/// Above the home session's writing box: the lenses, one language and one expert (each may be
/// off), as two menus in one row; and whether what they make is shown before it is sent.
struct LensRow: View {
    let model: EyesModel
    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: "camera.filters").font(.footnote.weight(.semibold)).foregroundStyle(model.lensesOn ? Look.accent : Look.quiet)
                .accessibilityLabel(Text(model.lensKinds.name))
            menu("Language", model.lenses.language, model.lensKinds.languages) { model.lenses.language = $0 }
            menu("Expert", model.lenses.expert, model.lensKinds.experts) { model.lenses.expert = $0 }
            Spacer(minLength: 0)
            Menu {
                Toggle("Check before sending", isOn: Binding(get: { model.lensCheck }, set: { model.lensCheck = $0; model.onLensChoose() }))
            } label: {
                Image(systemName: model.lensCheck ? "eye" : "eye.slash").font(.footnote.weight(.semibold)).foregroundStyle(Look.quiet)
                    .padding(6).contentShape(Rectangle())
            }
            .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize()
            .accessibilityLabel(Text(model.lensCheck ? "Check before sending: on" : "Check before sending: off"))
        }
        .disabled(model.rewriting)
    }

    private func menu(_ row: String, _ chosen: String, _ all: [LensItem], _ pick: @escaping (String) -> Void) -> some View {
        let label = all.first { $0.id == chosen }?.label
        return Menu {
            Picker(row, selection: Binding(get: { chosen }, set: { pick($0); model.onLensChoose() })) {
                Text("Off").tag(model.lensKinds.off)
                ForEach(all, id: \.id) { lens in Text(lens.label).tag(lens.id) }
            }
        } label: {
            HStack(spacing: 4) {
                Text(label ?? "\(row): Off").font(.footnote.weight(.semibold)).lineLimit(1)
                Image(systemName: "chevron.down").font(.caption2.weight(.bold))
            }
            .foregroundStyle(label == nil ? Look.quiet : Color.white)
            .padding(.horizontal, 10).padding(.vertical, 6)
            .background(label == nil ? Look.card : Look.accent.opacity(0.35), in: Capsule())
        }
        .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize()
        .accessibilityLabel(Text("\(model.lensKinds.name), \(row.lowercased()): \(label ?? "off")"))
    }
}

/// What the lenses made of what was written, in place of the box until it is decided: the
/// text to send, the words as written (folded), and Send, Edit, Send original. Or why
/// nothing came of it, and the words as written, to send as they are.
struct LensPreviewCard: View {
    let model: EyesModel
    let preview: LensPreview
    @State private var original = false
    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Label("\(model.lensKinds.name): \(preview.lenses.tag)", systemImage: "camera.filters")
                .font(.callout.weight(.semibold)).foregroundStyle(Look.accent).lineLimit(1)
            if !preview.error.isEmpty {
                Text("\(model.lensKinds.name) couldn’t run: \(preview.error).").font(.callout).foregroundStyle(Look.bad)
                Text("Nothing was sent. What you wrote:").font(.footnote).foregroundStyle(Look.quiet)
                Text(preview.original).font(.callout).frame(maxWidth: .infinity, alignment: .leading)
                    .padding(12).background(Look.ground.opacity(0.6), in: RoundedRectangle(cornerRadius: 10))
                HStack(spacing: 12) {
                    Button("Cancel") { model.onLensDecide(.cancel) }.buttonStyle(Big(colour: Look.card))
                    Button("Send original") { model.onLensDecide(.original) }.buttonStyle(Big(colour: Look.accent))
                }
            } else {
                ScrollView {
                    Text(Words.format(preview.last)).font(.callout).textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading).padding(12)
                }
                .frame(maxHeight: 240).fixedSize(horizontal: false, vertical: true)
                .background(Look.ground.opacity(0.6), in: RoundedRectangle(cornerRadius: 10))
                Button { original.toggle() } label: {
                    Label(original ? "Hide what you wrote" : "What you wrote", systemImage: original ? "chevron.down" : "chevron.right")
                        .font(.footnote.weight(.semibold)).foregroundStyle(Look.quiet)
                }
                .buttonStyle(.plain)
                if original { Text(preview.original).font(.footnote).foregroundStyle(Look.quiet).frame(maxWidth: .infinity, alignment: .leading) }
                Button { model.onLensDecide(.send) } label: { Label("Send", systemImage: "paperplane.fill") }.buttonStyle(Big(colour: Look.accent))
                HStack(spacing: 12) {
                    Button("Edit") { model.onLensDecide(.edit) }.buttonStyle(Big(colour: Look.card))
                    Button("Send original") { model.onLensDecide(.original) }.buttonStyle(Big(colour: Look.card))
                }
                Button("Cancel") { model.onLensDecide(.cancel) }.buttonStyle(.plain).foregroundStyle(Look.quiet).font(.callout.weight(.semibold))
                    .frame(maxWidth: .infinity)
            }
        }
        .padding(14)
        .background(Look.card, in: RoundedRectangle(cornerRadius: 14))
        .overlay(RoundedRectangle(cornerRadius: 14).stroke(Look.accent.opacity(0.6), lineWidth: 1.5))
    }
}

/// At the top of the home session's conversation: who what is written there is for. The
/// home session itself, or another session (this Mac's or a paired computer's), to which the
/// home session passes it on word for word. Picked again each time the conversation opens.
struct RelayPicker: View {
    let model: EyesModel
    let home: DeviceSession
    let now: Date
    var body: some View {
        let target = model.relayTarget
        Menu {
            Button { model.relay(to: nil) } label: {
                Label("\(home.title) itself", systemImage: target == nil ? "checkmark" : "house.fill")
            }
            Divider()
            ForEach(model.otherSessions, id: \.id) { other in
                Button { model.relay(to: other) } label: {
                    if target?.id == other.id { Label(other.title, systemImage: "checkmark") } else { Text(other.title) }
                    Text(other.statusLine(now))
                }
            }
        } label: {
            HStack(spacing: 10) {
                Image(systemName: target == nil ? "house.fill" : "arrow.turn.up.right").font(.body.weight(.semibold))
                    .foregroundStyle(target == nil ? Look.quiet : Look.accent).frame(width: 22)
                VStack(alignment: .leading, spacing: 1) {
                    Text(target == nil ? "To \(home.title)" : "To \(target?.title ?? "") via \(home.title)").font(.callout.weight(.semibold)).lineLimit(1)
                    Text(target.map { $0.words(now) + ($0.line.isEmpty ? "" : " · " + $0.line) } ?? "Or pick a session for \(home.title) to pass it on to")
                        .font(.footnote).foregroundStyle(target.map { $0.state == .needsYou ? Look.accent : Look.quiet } ?? Look.quiet).lineLimit(1)
                }
                Spacer(minLength: 4)
                Image(systemName: "chevron.up.chevron.down").font(.footnote.weight(.semibold)).foregroundStyle(Look.quiet)
            }
            .padding(.horizontal, 12).padding(.vertical, 9)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Look.card, in: RoundedRectangle(cornerRadius: 12))
            .overlay(RoundedRectangle(cornerRadius: 12).stroke(target == nil ? Color.clear : Look.accent.opacity(0.7), lineWidth: 1.5))
            .contentShape(Rectangle())
        }
        .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden)
        .foregroundStyle(.white)
        .accessibilityLabel(Text(target.map { "Writing to \($0.title), passed on by \(home.title)" } ?? "Writing to \(home.title)"))
        .accessibilityHint(Text("Picks the session what you write goes to"))
    }
}

/// A box to write in that voice fills without the keyboard. While the user speaks it shows
/// the words as they come; words that came by voice stay shown, not editable, until they are
/// tapped, and only then does the keyboard come up (it used to cover the words and the
/// buttons while the user was talking).
struct WordsField: View {
    let model: EyesModel
    let placeholder: String
    @Binding var text: String
    @Binding var spoken: Bool
    var lines: ClosedRange<Int>
    var label: String?
    @FocusState private var focused: Bool
    /// The spoken words were tapped: the box that replaces them takes the keyboard.
    @State private var editing = false
    /// The Talk button records, or the Mac understands it (an answer to a question has its
    /// own place on the card).
    private var live: Bool { (model.talking || model.understanding) && !model.answering }

    var body: some View {
        Group {
            if live {
                Text(model.talkWords.isEmpty ? (model.talking ? "Speak…" : "Understanding…") : model.talkWords)
                    .font(.body).foregroundStyle(Look.accent).frame(maxWidth: .infinity, alignment: .leading)
            } else if spoken, !text.isEmpty {
                Button { spoken = false; editing = true } label: {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(text).multilineTextAlignment(.leading).frame(maxWidth: .infinity, alignment: .leading)
                        Label("Tap to edit", systemImage: "pencil").font(.footnote).foregroundStyle(Look.quiet)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(Text(label ?? placeholder)).accessibilityValue(Text(text)).accessibilityHint(Text("Opens the keyboard to edit the words"))
            } else {
                TextField(placeholder, text: $text, axis: .vertical)
                    .lineLimit(lines).textFieldStyle(.plain)
                    .focused($focused)
                    .accessibilityLabel(Text(label ?? placeholder))
                    // Just tapped to edit: the keyboard comes now, and only now.
                    .onAppear { if editing { editing = false; DispatchQueue.main.async { focused = true } } }
            }
        }
        .padding(14)
        .background(Look.card, in: RoundedRectangle(cornerRadius: 14))
        // Voice begins: the keyboard goes down.
        .onChange(of: model.talking) { _, now in if now { focused = false } }
    }
}

/// Claude writes Markdown: bold, italics and code are shown as such, not as signs.
enum Words {
    static func format(_ text: String) -> AttributedString {
        (try? AttributedString(markdown: text, options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace))) ?? AttributedString(text)
    }
}
