import AppKit
import DroidCore
import Foundation
import Observation
import SwiftUI

// MARK: the droid's controls

/// What the Droid window shows. `DroidWindow` fills it from the core; the views draw it and
/// report what was pressed.
@Observable final class DroidControls {
    var panel: DroidPanel?
    /// The right-hand side: 0 Sounds, 1 Macros, 2 Controller. The drive pad is always there.
    var tab = 0
    // The macro being built in the timeline editor. The editor's rules are the core's.
    @ObservationIgnored let editor = MacroEditor()
    var timeline = MacroTimeline(blocks: [], totalMs: 0, seconds: 6, text: "", problem: "add a block first", canUndo: false, canRedo: false)
    var selectedBlock: UInt32?
    /// Pixels per second of the timeline.
    var zoom = 90.0
    /// The block being dragged, and where it was when the drag began.
    @ObservationIgnored var drag: (id: UInt32, start: Double, length: Double)?
    /// The zoom when a pinch on the trackpad began.
    @ObservationIgnored var pinchFrom: Double?
    /// While a macro from the editor plays: when it began and how long it is, for the sweeping line.
    var playBegan: Date?
    var playLength = 0.0
    var macroName = ""
    var macroSteps = ""
    /// What the steps add up to, or what is wrong with them.
    var macroNote = ""
    var macroIsValid = false
    /// The drive key being held (w s a d q e), if any.
    var held: String?
    var left = 150.0
    var right = 150.0
    var head = 150.0
    /// Left and right wheel keep the same speed.
    var linkWheels = true
    var volume = 50.0
    /// The slider being dragged right now; it is not overwritten by a refresh.
    var editing: String?
    var lastPlayed: String?
    /// The sound being named right now ("bank:track"), and what has been typed for it.
    var renaming: String?
    var renameText = ""
    var message = ""
    var messageIsError = false
    /// The game controllers connected now, by name (see `DroidGamepad`).
    var pads: [String] = []
    /// The controller chosen to drive, by name; empty for none.
    var pad = ""
    /// The chosen controller is connected and drives while this window is open.
    var padLive = false
    /// What the controller is doing, in words.
    var padDoing = ""
    /// Every control of the controller, by its own names.
    var padLegend: [PadKey] = DroidGamepad.legend(nil)
    /// What each control does; chosen in the Controller tab.
    var padMap = PadMap.standard
    /// The controls held down (a stick: pushed) right now.
    var padDown: Set<PadInput> = []
    /// While the controller drives, the speeds it sets are its own: the sliders keep theirs.
    @ObservationIgnored var padDriving = false
    @ObservationIgnored var onChoosePad: (String) -> Void = { _ in }
    @ObservationIgnored var onMapPad: (PadInput, PadJob) -> Void = { _, _ in }
    @ObservationIgnored var onResetPad: () -> Void = {}
    /// The job waiting for a control to be pressed on the controller, if any.
    var padListening: PadJob?
    /// The job pointed at, in the list or on the picture: its controls light up.
    var padFocus: PadJob?
    /// The control the pointer is on, in the picture.
    var padHover: PadInput?
    /// The control whose job list is open, in the picture.
    var padEditing: PadInput?
    @ObservationIgnored var onListen: (PadJob?) -> Void = { _ in }

    @ObservationIgnored var onHold: (String) -> Void = { _ in }
    @ObservationIgnored var onRelease: () -> Void = {}
    @ObservationIgnored var onStop: () -> Void = {}
    @ObservationIgnored var onCenter: () -> Void = {}
    @ObservationIgnored var onSpeed: (String) -> Void = { _ in }
    @ObservationIgnored var onVolume: () -> Void = {}
    @ObservationIgnored var onFlag: () -> Void = {}
    @ObservationIgnored var onPlay: (SoundButton) -> Void = { _ in }
    @ObservationIgnored var onName: (SoundButton, String) -> Void = { _, _ in }
    @ObservationIgnored var onStartService: () -> Void = {}
    /// The button of the "no droid" view: start the service, or open the right settings.
    @ObservationIgnored var onFix: (DroidState) -> Void = { _ in }
    /// False for the pictures: a moving symbol would be caught at a different moment each time.
    @ObservationIgnored var animates = true
    @ObservationIgnored var onRunMacro: (DroidMacro) -> Void = { _ in }
    @ObservationIgnored var onDeleteMacro: (DroidMacro) -> Void = { _ in }
    @ObservationIgnored var onStepsChanged: () -> Void = {}
    @ObservationIgnored var onTryMacro: () -> Void = {}
    @ObservationIgnored var onSaveMacro: () -> Void = {}

    var connected: Bool { panel?.state == .connected }

    /// The sounds the keys 1 to 9 play: the first nine that are known, in the order shown.
    var keySounds: [SoundButton] {
        Array((panel?.banks ?? []).flatMap(\.sounds).filter(\.known).prefix(9))
    }

    // MARK: the timeline: one place for every change, so that taking back works the same everywhere

    /// Show the timeline after a change; a selected block that is gone is no longer selected.
    func show(_ changed: MacroTimeline) {
        timeline = changed
        if let selectedBlock, !changed.blocks.contains(where: { $0.id == selectedBlock }) { self.selectedBlock = nil }
    }
    func undo() { show(editor.undo()) }
    func redo() { show(editor.redo()) }
    /// Earlier (negative) or later by so many snap steps.
    func nudgeSelected(_ steps: Int32) { if let selectedBlock { show(editor.nudge(id: selectedBlock, steps: steps)) } }
    func duplicateSelected() {
        guard let selectedBlock else { return }
        let twin = editor.duplicate(id: selectedBlock)
        show(editor.timeline())
        if twin != 0 { self.selectedBlock = twin }
    }
    func deleteSelected() { if let selectedBlock { show(editor.delete(id: selectedBlock)) } }

    /// Start naming a sound, in the window. A number or "?" is not a name the user gave.
    func beginNaming(_ sound: SoundButton) {
        renameText = Int(sound.label) != nil || sound.label == "?" ? "" : sound.label
        renaming = "\(sound.bank):\(sound.track)"
    }
}

/// The line that names a sound, under the bank it belongs to: Return saves, Esc cancels.
struct NameSoundRow: View {
    @Bindable var controls: DroidControls
    let sound: SoundButton
    @FocusState private var typing: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 8) {
                Text("Name for “\(sound.label)”")
                TextField("the number", text: $controls.renameText)
                    .textFieldStyle(.roundedBorder)
                    .frame(maxWidth: 220)
                    .focused($typing)
                    .onSubmit { controls.onName(sound, controls.renameText) }
                    .onExitCommand { controls.renaming = nil }
                    .accessibilityLabel(Text("Name for this sound"))
                Button("Save") { controls.onName(sound, controls.renameText) }
                Button("Cancel") { controls.renaming = nil }
            }
            Text(sound.hint + (sound.hint.isEmpty ? "" : " · ") + "Leave it empty to go back to the number.")
                .font(.caption).foregroundStyle(.secondary)
        }
        .padding(8)
        .background(Theme.raised, in: RoundedRectangle(cornerRadius: 8))
        .onAppear { typing = true }
    }
}

/// A button that acts while it is held down: press starts, letting go stops.
struct HoldButton: View {
    let symbol: String
    let key: String
    let direction: String
    var controls: DroidControls

    var body: some View {
        let on = controls.held == direction
        VStack(spacing: 2) {
            Text(symbol).font(Theme.padGlyph)
            Text(key).font(Theme.hint).foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity, minHeight: 58)
        .background(RoundedRectangle(cornerRadius: 12).fill(on ? Theme.accent : Theme.raised))
        .overlay(RoundedRectangle(cornerRadius: 12).stroke(Theme.edge.opacity(on ? 0 : 1), lineWidth: 1))
        .foregroundStyle(on ? Theme.onAccent : Color.primary)
        .contentShape(RoundedRectangle(cornerRadius: 12))
        .gesture(DragGesture(minimumDistance: 0)
            .onChanged { _ in controls.onHold(direction) }
            .onEnded { _ in controls.onRelease() })
        .opacity(controls.connected ? 1 : 0.45)
        .accessibilityElement()
        .accessibilityLabel(Text("hold: \(symbol) \(key)"))
        .accessibilityAddTraits(.isButton)
    }
}

struct SpeedSlider: View {
    let title: String
    let id: String
    var controls: DroidControls
    let value: Binding<Double>

    var body: some View {
        HStack(spacing: 10) {
            Text(title).font(.caption).frame(width: 34, alignment: .leading)
            Slider(value: value, in: 40...255, step: 1) { editing in
                controls.editing = editing ? id : nil
                if !editing { controls.onSpeed(id) }
            }
            Text("\(Int(value.wrappedValue))").monospacedDigit().frame(width: 34, alignment: .trailing)
        }
    }
}

/// The drive pad: always on screen, so the droid can be driven while looking at sounds or macros.
struct DrivePad: View {
    @Bindable var controls: DroidControls

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Grid(horizontalSpacing: 8, verticalSpacing: 8) {
                GridRow {
                    HoldButton(symbol: "⟲", key: "Q  head", direction: "q", controls: controls)
                    HoldButton(symbol: "▲", key: "W", direction: "w", controls: controls)
                    HoldButton(symbol: "⟳", key: "E  head", direction: "e", controls: controls)
                }
                GridRow {
                    HoldButton(symbol: "◀", key: "A", direction: "a", controls: controls)
                    Button { controls.onStop() } label: {
                        VStack(spacing: 2) {
                            Text("STOP").font(Theme.stop)
                            Text("space").font(Theme.hint).opacity(0.8)
                        }
                        .frame(maxWidth: .infinity, minHeight: 58)
                    }
                    .buttonStyle(.plain)
                    .foregroundStyle(.white)
                    .background(RoundedRectangle(cornerRadius: 12).fill(Theme.danger))
                    .accessibilityLabel(Text("STOP"))
                    HoldButton(symbol: "▶", key: "D", direction: "d", controls: controls)
                }
                GridRow {
                    Button { controls.onCenter() } label: {
                        VStack(spacing: 2) {
                            Text("◎").font(Theme.padGlyph)
                            Text("C  center").font(Theme.hint).foregroundStyle(.secondary)
                        }
                        .frame(maxWidth: .infinity, minHeight: 58)
                    }
                    .buttonStyle(.plain)
                    .background(RoundedRectangle(cornerRadius: 12).fill(Theme.raised))
                    .overlay(RoundedRectangle(cornerRadius: 12).stroke(Theme.edge, lineWidth: 1))
                    .opacity(controls.connected ? 1 : 0.45)
                    .accessibilityLabel(Text("center head"))
                    HoldButton(symbol: "▼", key: "S", direction: "s", controls: controls)
                    Color.clear.frame(height: 1)
                }
            }
            VStack(alignment: .leading, spacing: 6) {
                SpeedSlider(title: "left", id: "left", controls: controls, value: Binding(
                    get: { controls.left },
                    set: { controls.left = $0; if controls.linkWheels { controls.right = $0 } }))
                SpeedSlider(title: "right", id: "right", controls: controls, value: Binding(
                    get: { controls.right },
                    set: { controls.right = $0; if controls.linkWheels { controls.left = $0 } }))
                SpeedSlider(title: "head", id: "head", controls: controls, value: Binding(
                    get: { controls.head }, set: { controls.head = $0 }))
                Toggle("link wheels", isOn: $controls.linkWheels)
                    .font(.caption)
            }
            Text("Hold a button or a key to move; let go to stop. Arrows drive too.")
                .font(.caption).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            Button("motor header: 0x\(controls.panel?.flag ?? "00")") { controls.onFlag() }
                .controlSize(.small)
                .help("Motor header byte of the drive commands. 0x00 is the one that works on this R2; 0x42 is there for experiments.")
        }
    }
}

/// In place of the sounds while there is no droid: what is the matter, and the one button
/// that helps, when there is one.
struct NoDroidView: View {
    var controls: DroidControls
    let words: (DroidState) -> String
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let state = controls.panel?.state ?? .off
        let (symbol, title, text, button): (String, String, String, String?) = {
            switch state {
            case .off:
                return ("power", "The droid service is not running", "Start it. This window connects by itself.", "Start droid service")
            case .looking, .connected:
                return ("dot.radiowaves.left.and.right", "Looking for the droid",
                        "Turn the droid on and its remote off. It connects by itself within a few seconds.", nil)
            case .bluetoothOff:
                return ("antenna.radiowaves.left.and.right.slash", "Bluetooth is off on this Mac",
                        "The droid is reached over Bluetooth. Turn it on and the droid connects by itself.", "Open Bluetooth Settings")
            case .waitingForBluetooth:
                return ("lock", words(state), "Droid Ears needs to be allowed to use Bluetooth to reach the droid.", "Open Bluetooth Privacy Settings")
            }
        }()
        ContentUnavailableView {
            Label { Text(title) } icon: {
                Image(systemName: symbol)
                    .symbolEffect(.variableColor.iterative, isActive: state == .looking && controls.animates && !reduceMotion)
            }
        } description: {
            Text(text)
        } actions: {
            if let button { Button(button) { controls.onFix(state) }.buttonStyle(.borderedProminent) }
        }
        .frame(maxWidth: .infinity, minHeight: 300)
    }
}

struct SoundsTab: View {
    @Bindable var controls: DroidControls

    var body: some View {
        let keys = controls.keySounds
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 6) {
                Text("Sounds").font(.headline)
                if let label = controls.panel?.personality, !label.isEmpty {
                    Text("· \(label)").foregroundStyle(.secondary)
                }
            }
            HStack(spacing: 10) {
                Text("volume").frame(width: 84, alignment: .leading)
                Slider(value: $controls.volume, in: 0...100, step: 10) { editing in
                    controls.editing = editing ? "volume" : nil
                    if !editing { controls.onVolume() }
                }
                Text((controls.panel?.volume ?? -1) < 0 && controls.editing != "volume" ? "–" : "\(Int(controls.volume))")
                    .monospacedDigit().frame(width: 34, alignment: .trailing)
            }
            ForEach(Array((controls.panel?.banks ?? []).enumerated()), id: \.offset) { _, bank in
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 8) {
                        Text(bank.name).font(Theme.rowTitle)
                        Text(bank.meta).font(.caption).foregroundStyle(.secondary)
                    }
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 62), spacing: 6)], alignment: .leading, spacing: 6) {
                        ForEach(Array(bank.sounds.enumerated()), id: \.offset) { _, sound in
                            let key = "\(sound.bank):\(sound.track)"
                            let digit = keys.firstIndex { $0.bank == sound.bank && $0.track == sound.track }.map { $0 + 1 }
                            Button { controls.onPlay(sound) } label: {
                                Text(sound.label).lineLimit(1).frame(maxWidth: .infinity)
                            }
                            // The key that plays it, small in the corner.
                            .overlay(alignment: .topLeading) {
                                if let digit {
                                    Text("\(digit)").font(Theme.tiny).foregroundStyle(.secondary)
                                        .padding(.leading, 4).padding(.top, 1).allowsHitTesting(false)
                                        .accessibilityHidden(true)
                                }
                            }
                            .buttonStyle(.bordered)
                            .tint(controls.lastPlayed == key ? .accentColor : nil)
                            .opacity(sound.known ? 1 : 0.55)
                            .help(sound.hint)
                            .contextMenu {
                                Button("Name this sound…") { controls.beginNaming(sound) }
                            }
                        }
                    }
                    if let sound = bank.sounds.first(where: { "\($0.bank):\($0.track)" == controls.renaming }) {
                        NameSoundRow(controls: controls, sound: sound)
                    }
                }
            }
            Text("Numbers = sounds listed for the personality the droid reports. “?” = untested extra slots, may be silent. Right-click a button to name it; names are kept per personality. The keys 1 to 9 play the first nine sounds (the small number in the corner).")
                .font(.caption).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .disabled(!controls.connected)
    }
}

struct MacroRow: View {
    let item: DroidMacro
    var controls: DroidControls

    var body: some View {
        let running = controls.panel?.macroName == item.name
        HStack(spacing: 10) {
            Button { controls.onRunMacro(item) } label: {
                Image(systemName: running ? "waveform" : "play.fill").frame(width: 16)
            }
            .buttonStyle(.borderedProminent)
            .tint(running ? .orange : .accentColor)
            .disabled(!controls.connected)
            .help("run this macro")
            .accessibilityLabel(Text("run \(item.name)"))
            VStack(alignment: .leading, spacing: 2) {
                Text(item.name).font(Theme.rowTitle)
                Text(item.summary).font(.caption).foregroundStyle(.secondary).lineLimit(1)
            }
            Spacer(minLength: 8)
            Button("Edit") {
                controls.macroName = item.name
                // Another macro: what was there before is not something to "take back" into it.
                controls.timeline = controls.editor.open(text: item.steps)
                controls.selectedBlock = nil
                controls.message = "editing “\(item.name)” — save to replace it"
                controls.messageIsError = false
            }
            .controlSize(.small)
            .accessibilityLabel(Text("edit \(item.name)"))
            Button("Delete") { controls.onDeleteMacro(item) }
                .controlSize(.small)
                .accessibilityLabel(Text("delete \(item.name)"))
        }
        .padding(.vertical, 3)
    }
}

struct MacrosTab: View {
    var controls: DroidControls

    var body: some View {
        let all = controls.panel?.macros ?? []
        let own = all.filter { !$0.reaction }
        let reactions = all.filter { $0.reaction }
        VStack(alignment: .leading, spacing: 12) {
            Text("Macros — press ▶ to run").font(.headline)
            if own.isEmpty {
                Label("No macros of your own yet. Build one in the editor below, or ask Claude to make one.",
                      systemImage: "square.stack.3d.up.slash")
                    .font(.callout).foregroundStyle(.secondary)
            }
            ForEach(Array(own.enumerated()), id: \.offset) { _, item in MacroRow(item: item, controls: controls) }

            DisclosureGroup("Reactions (\(reactions.count)) — what the droid does when Claude finishes, asks, works…") {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(Array(reactions.enumerated()), id: \.offset) { _, item in MacroRow(item: item, controls: controls) }
                }
                .padding(.top, 4)
            }

            Divider()
            Text("Macro editor").font(.headline)
            MacroTimelineEditor(controls: controls)
        }
    }
}

/// Which game controller drives the droid, and what its buttons do.
struct ControllerTab: View {
    var controls: DroidControls

    var body: some View {
        // The chosen one stays in the list while it is away, so the choice is not lost.
        let names = controls.pads + (controls.pad.isEmpty || controls.pads.contains(controls.pad) ? [] : [controls.pad])
        VStack(alignment: .leading, spacing: 12) {
            Text("Game controller").font(.headline)
            Picker("Drive with", selection: Binding(get: { controls.pad }, set: { controls.onChoosePad($0) })) {
                Text("None").tag("")
                ForEach(names, id: \.self) { name in
                    Text(controls.pads.contains(name) ? name : "\(name) (not connected)").tag(name)
                }
            }
            .frame(maxWidth: 380)
            if controls.padLive {
                Label(controls.padDoing.isEmpty ? "ready" : controls.padDoing, systemImage: "gamecontroller.fill")
                    .foregroundStyle(Theme.connected)
            } else if controls.pads.isEmpty {
                Text("No controller connected. Pair it in System Settings › Bluetooth, or plug it in with a cable: PlayStation, Xbox, Switch Pro and other controllers macOS knows all work.")
                    .font(.callout).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            } else if !controls.pad.isEmpty {
                Text("“\(controls.pad)” is not connected. It drives again as soon as it is.")
                    .font(.callout).foregroundStyle(.secondary)
            } else {
                Text("Choose a controller to drive with it. Only the chosen one drives.")
                    .font(.callout).foregroundStyle(.secondary)
            }
            Divider()
            HStack {
                Text("What each control does").font(.headline)
                Spacer()
                Button("Standard buttons") { controls.onResetPad() }
                    .controlSize(.small)
                    .disabled(controls.padMap == .standard)
                    .help("Give every control its job from the start again")
            }
            PadPicture(controls: controls)
                .frame(maxWidth: .infinity)
            Text(hoverLine).font(.callout).foregroundStyle(.secondary)
                .frame(maxWidth: .infinity)
            if !controls.padLegend.contains(where: { controls.padMap[$0.input] == .stop }) {
                Text("This controller has no button set to STOP. Press Set beside STOP, then a button.")
                    .font(.callout).foregroundStyle(Theme.danger)
            }
            if let job = controls.padListening {
                Label(job.isStickJob ? "Push a stick on the controller for “\(job.title)”…" : "Press a button on the controller for “\(job.title)”…",
                      systemImage: "hand.point.up.left.fill")
                    .font(Theme.rowTitle).foregroundStyle(Theme.accent)
            }
            VStack(alignment: .leading, spacing: 2) {
                ForEach(PadJob.listed, id: \.self) { job in PadJobRow(controls: controls, job: job) }
            }
            .frame(maxWidth: 480)
            Text("Set, then press a button (or push a stick) on the controller: it gets that job. Or click a control in the picture and choose. A control does one job; one button always stays STOP; one stick drives and one turns the head. The controller drives while this window is open, also with another app in front. Let go of the driving stick and the droid stops; after STOP, nothing moves until both sticks are back in the middle. Turning the controller off, or choosing None, stops the droid at once. Wheels and head move one at a time.")
                .font(.caption).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    /// What the control under the pointer does.
    private var hoverLine: String {
        guard let input = controls.padHover else { return "Point at a control to see what it does; click it to change it." }
        let name = controls.padLegend.first { $0.input == input }?.name ?? input.generic
        return "\(name): \(controls.padMap[input].title)"
    }
}

/// A drawing of a controller with every control on it, where the real one has them. Each
/// control shows its own symbol, lights up while pressed, and opens its job list on a click.
struct PadPicture: View {
    var controls: DroidControls

    static let size = CGSize(width: 500, height: 250)
    /// Where each control sits, and how big it is, in the drawing.
    static let places: [PadInput: (x: CGFloat, y: CGFloat, w: CGFloat, h: CGFloat)] = [
        .l2: (110, 20, 74, 20), .r2: (390, 20, 74, 20),
        .l1: (110, 48, 84, 18), .r1: (390, 48, 84, 18),
        .up: (115, 90, 26, 26), .down: (115, 142, 26, 26), .left: (89, 116, 26, 26), .right: (141, 116, 26, 26),
        .y: (385, 88, 28, 28), .a: (385, 144, 28, 28), .x: (357, 116, 28, 28), .b: (413, 116, 28, 28),
        .options: (215, 84, 32, 18), .menu: (285, 84, 32, 18),
        .leftStick: (190, 168, 60, 60), .rightStick: (310, 168, 60, 60),
        .l3: (190, 168, 26, 26), .r3: (310, 168, 26, 26),
    ]

    var body: some View {
        ZStack {
            // The body and its two grips.
            Group {
                RoundedRectangle(cornerRadius: 64).frame(width: 410, height: 140).position(x: 250, y: 115)
                Ellipse().frame(width: 120, height: 160).rotationEffect(.degrees(22)).position(x: 112, y: 172)
                Ellipse().frame(width: 120, height: 160).rotationEffect(.degrees(-22)).position(x: 388, y: 172)
            }
            .foregroundStyle(Color(white: 0.16))
            ForEach(controls.padLegend, id: \.self) { key in
                if let place = PadPicture.places[key.input] {
                    PadControl(controls: controls, key: key, width: place.w, height: place.h)
                        .position(x: place.x, y: place.y)
                }
            }
            // What the sticks do, under them: the jobs that matter most.
            ForEach(PadInput.sticks, id: \.self) { stick in
                if let place = PadPicture.places[stick], controls.padLegend.contains(where: { $0.input == stick }) {
                    Text(controls.padMap[stick].title).font(.caption).foregroundStyle(.secondary)
                        .fixedSize()
                        .position(x: place.x, y: place.y + 44)
                }
            }
        }
        .frame(width: PadPicture.size.width, height: PadPicture.size.height)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text("controller picture"))
    }
}

/// One control in the controller picture.
struct PadControl: View {
    var controls: DroidControls
    let key: PadKey
    let width: CGFloat
    let height: CGFloat

    var body: some View {
        let input = key.input
        let job = controls.padMap[input]
        let held = controls.padDown.contains(input)
        let focused = controls.padFocus != nil && controls.padFocus == job
        let waiting = controls.padListening.map { $0.isStickJob == input.isStick } ?? false
        let tint: Color = held ? Theme.accent
            : focused ? Theme.accent.opacity(0.55)
            : job == .stop ? Theme.danger.opacity(0.75)
            : job == .none ? Color(white: 0.24) : Color(white: 0.36)
        let shape: AnyShape = input.isStick || [.a, .b, .x, .y, .l3, .r3].contains(input) ? AnyShape(Circle())
            : [.up, .down, .left, .right].contains(input) ? AnyShape(RoundedRectangle(cornerRadius: 5)) : AnyShape(Capsule())
        ZStack {
            if input.isStick {
                // The stick's ring; its click is the knob drawn on top of it.
                Circle().strokeBorder(tint, lineWidth: 14)
            } else {
                shape.fill(tint)
                Group {
                    if let symbol = key.symbol { Image(systemName: symbol) } else { Text(input.short) }
                }
                .font(.system(size: min(width, height) * 0.5, weight: .bold))
                .foregroundStyle(held || focused ? Theme.onAccent : Color.white)
            }
            if waiting {
                shape.stroke(Theme.accent, style: StrokeStyle(lineWidth: 2, dash: [3, 3]))
            }
        }
        .frame(width: width, height: height)
        .contentShape(shape)
        .onTapGesture { controls.padEditing = input }
        .onHover { inside in
            if inside { controls.padHover = input; controls.padFocus = job }
            else if controls.padHover == input { controls.padHover = nil; controls.padFocus = nil }
        }
        .popover(isPresented: Binding(get: { controls.padEditing == input }, set: { if !$0, controls.padEditing == input { controls.padEditing = nil } })) {
            VStack(alignment: .leading, spacing: 2) {
                Text(key.name).font(.headline).padding(.bottom, 4)
                ForEach(input.isStick ? PadJob.stickJobs : PadJob.buttonJobs, id: \.self) { choice in
                    Button { controls.onMapPad(input, choice); controls.padEditing = nil } label: {
                        HStack {
                            Image(systemName: "checkmark").opacity(choice == job ? 1 : 0)
                            Text(choice.title)
                            Spacer()
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .padding(.vertical, 2)
                }
            }
            .padding(12)
            .frame(width: 220)
        }
        .help("\(key.name): \(job.title)")
        .accessibilityElement()
        .accessibilityLabel(Text("\(key.name): \(job.title)"))
        .accessibilityAddTraits(.isButton)
    }
}

/// One job, the controls that do it, and Set: press a control on the controller to give it
/// this job.
struct PadJobRow: View {
    var controls: DroidControls
    let job: PadJob

    var body: some View {
        let keys = controls.padMap.inputs(for: job).compactMap { input in controls.padLegend.first { $0.input == input } }
        let waiting = controls.padListening == job
        HStack(spacing: 10) {
            Text(job.title).font(Theme.rowTitle)
                .foregroundStyle(job == .stop ? Theme.danger : Color.primary)
                .frame(width: 140, alignment: .leading)
            HStack(spacing: 4) {
                if keys.isEmpty { Text("—").foregroundStyle(.secondary) }
                ForEach(keys, id: \.self) { key in
                    HStack(spacing: 3) {
                        if let symbol = key.symbol { Image(systemName: symbol) } else { Text(key.input.short).font(Theme.hint) }
                        Button { controls.onMapPad(key.input, .none) } label: { Image(systemName: "xmark").font(.system(size: 8, weight: .bold)) }
                            .buttonStyle(.plain).foregroundStyle(.secondary)
                            .accessibilityLabel(Text("take \(job.title) away from \(key.name)"))
                    }
                    .padding(.horizontal, 6).padding(.vertical, 2)
                    .background(Capsule().fill(controls.padDown.contains(key.input) ? Theme.accent.opacity(0.6) : Theme.raised))
                    .help(key.name)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Button(waiting ? "Cancel" : "Set") { controls.onListen(waiting ? nil : job) }
                .controlSize(.small)
                .buttonStyle(.bordered)
                .tint(waiting ? Theme.accent : nil)
                .disabled(!controls.padLive)
                .help(controls.padLive ? "Then press the control on the controller" : "Choose a connected controller first")
                .accessibilityLabel(Text(waiting ? "cancel setting \(job.title)" : "set \(job.title)"))
        }
        .padding(.horizontal, 6).padding(.vertical, 2)
        .background(RoundedRectangle(cornerRadius: 6).fill(controls.padFocus == job ? Theme.accent.opacity(0.15) : Color.clear))
        .onHover { inside in
            if inside { controls.padFocus = job } else if controls.padFocus == job { controls.padFocus = nil }
        }
    }
}

/// A big tab, like a mode button on a controller.
struct ModeButton: View {
    let title: String
    let shortcut: String
    let index: Int
    var controls: DroidControls

    var body: some View {
        let on = controls.tab == index
        Button { controls.tab = index } label: {
            HStack(spacing: 6) {
                Text(title).font(Theme.rowTitle)
                Text(shortcut).font(Theme.hint).opacity(0.6)
            }
            .padding(.horizontal, 14)
            .frame(height: 30)
        }
        .buttonStyle(.plain)
        .foregroundStyle(on ? Theme.onAccent : Color.primary)
        .background(Capsule().fill(on ? Theme.accent : Theme.raised))
        .accessibilityLabel(Text(title))
    }
}

struct DroidView: View {
    var controls: DroidControls
    /// The state in words, as the menu shows it.
    let words: (DroidState) -> String
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        VStack(spacing: 0) {
            // What the droid is doing, and the one button that always stops it.
            HStack(alignment: .center, spacing: 10) {
                if controls.panel?.state == .looking || controls.panel?.state == .waitingForBluetooth {
                    // Still trying: a symbol that moves, in place of the dot.
                    Image(systemName: "dot.radiowaves.left.and.right")
                        .symbolEffect(.variableColor.iterative, isActive: controls.animates && !reduceMotion)
                        .foregroundStyle(Theme.accent).frame(width: 18)
                        .accessibilityHidden(true)
                } else {
                    Circle().fill(controls.connected ? Theme.connected : Theme.accent).frame(width: 10, height: 10)
                        .frame(width: 18)
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(words(controls.panel?.state ?? .off)).font(Theme.rowTitle)
                    Text(controls.panel?.personality.isEmpty == false ? controls.panel!.personality : " ")
                        .font(.caption).foregroundStyle(.secondary)
                }
                Spacer()
                if controls.padLive {
                    Label(controls.pad, systemImage: "gamecontroller.fill")
                        .font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
                if let running = controls.panel?.macroName {
                    Text("▶ \(running)").font(.caption).foregroundStyle(Theme.accent)
                }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 10)
            Divider()
            HStack(alignment: .top, spacing: 0) {
                DrivePad(controls: controls)
                    .padding(16)
                    .frame(width: 270)
                Divider()
                VStack(alignment: .leading, spacing: 0) {
                    HStack(spacing: 8) {
                        ModeButton(title: "Sounds", shortcut: "⌘1", index: 0, controls: controls)
                        ModeButton(title: "Macros", shortcut: "⌘2", index: 1, controls: controls)
                        ModeButton(title: "Controller", shortcut: "⌘3", index: 2, controls: controls)
                        Spacer()
                    }
                    .padding(.horizontal, 16)
                    .padding(.top, 12)
                    ScrollView {
                        Group {
                            if controls.tab == 1 { MacrosTab(controls: controls) }
                            else if controls.tab == 2 { ControllerTab(controls: controls) }
                            else if controls.connected { SoundsTab(controls: controls) }
                            else if controls.panel == nil { ProgressView().controlSize(.small).frame(maxWidth: .infinity, minHeight: 300) }
                            else { NoDroidView(controls: controls, words: words) }
                        }
                        .padding(16)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
            }
            Divider()
            Text(controls.message.isEmpty ? " " : controls.message)
                .font(.caption)
                .foregroundStyle(controls.messageIsError ? Theme.danger : Color.secondary)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 16)
                .padding(.vertical, 6)
        }
        .frame(minWidth: 760, minHeight: 500)
        .background(Theme.panel)
    }
}

/// A window that hands every key to the controls first. (An event monitor did not get the
/// drive keys reliably; the window's own event path does.)
final class DroidKeysWindow: NSWindow {
    /// True when the key was a drive key and is used up.
    var onKey: (NSEvent) -> Bool = { _ in false }
    /// ⌘, ⌥ or ⌃ went down.
    var onModifier: () -> Void = {}
    /// Command keys come here first, before the menu bar: ⌘D belongs to the timeline while
    /// a block is selected, and to the menu otherwise. Only while this window is the one in
    /// front: AppKit offers command keys to the other windows too.
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if isKeyWindow, event.type == .keyDown, event.modifierFlags.contains(.command), onKey(event) { return true }
        return super.performKeyEquivalent(with: event)
    }
    override func sendEvent(_ event: NSEvent) {
        if event.type == .flagsChanged, !event.modifierFlags.intersection([.command, .option, .control]).isEmpty { onModifier() }
        if event.type == .keyDown || event.type == .keyUp, onKey(event) { return }
        super.sendEvent(event)
    }
}

/// The app's own window for driving the droid and playing its sounds. It talks to the droid
/// service in the core — the one in this app, or one started from a terminal — so no browser
/// is needed. A held button or key repeats a short move four times a second; the droid stops
/// by itself as soon as this window stops asking, whatever the reason.
final class DroidWindow: NSObject, NSWindowDelegate {
    private let service: DroidService
    private let controls = DroidControls()
    let window: DroidKeysWindow
    /// Calls into the core wait for the droid service: off the main thread, and in order.
    private let work = DispatchQueue(label: "local.claude-droid.controls")
    /// Only while the droid service is not this app's own (off, or another program's): then
    /// nobody tells this window about changes, and it asks every two seconds.
    private var refreshTimer: Timer?
    /// One look at the state at a time; a change that arrives meanwhile means one more look.
    private var refreshing = false, refreshWanted = false
    private var holdTimer: Timer?
    /// The game controller chosen in the Controller tab, if any, drives too.
    private var gamepad: DroidGamepad!

    init(service: DroidService) {
        self.service = service
        window = DroidKeysWindow(contentRect: NSRect(x: 0, y: 0, width: 860, height: 600),
                                 styleMask: [.titled, .closable, .resizable, .miniaturizable], backing: .buffered, defer: true)
        super.init()
        window.title = "Droid Controls"
        window.isReleasedWhenClosed = false
        window.minSize = NSSize(width: 760, height: 500)
        window.delegate = self
        // A controller, not a settings pane: always dark, the title bar part of the panel.
        window.appearance = NSAppearance(named: .darkAqua)
        window.titlebarAppearsTransparent = true
        window.backgroundColor = Theme.panelNS
        window.contentViewController = NSHostingController(rootView: DroidView(controls: controls, words: DroidService.words))
        window.setContentSize(NSSize(width: 860, height: 600))
        window.center()
        window.onKey = { [unowned self] event in key(event) }
        // With ⌘ held macOS never reports that another key was let go, and with ⌥ the keys
        // mean something else here: a modifier going down ends any driving at once.
        window.onModifier = { [unowned self] in if controls.held != nil { release() } }

        controls.onHold = { [unowned self] direction in hold(direction) }
        controls.onRelease = { [unowned self] in release() }
        controls.onStop = { [unowned self] in release(); controls.playBegan = nil; say("stopped") }
        controls.onCenter = { [unowned self] in ask { $0.centerHead() } }
        controls.onSpeed = { [unowned self] motor in sendSpeed(motor) }
        controls.onVolume = { [unowned self] in
            let level = UInt8(clamping: Int(controls.volume))
            ask { $0.setVolume(level: level) }
        }
        controls.onFlag = { [unowned self] in
            let next = controls.panel?.flag == "42" ? "00" : "42"
            ask { $0.setMotorFlag(flag: next) }
        }
        controls.onPlay = { [unowned self] sound in
            controls.lastPlayed = "\(sound.bank):\(sound.track)"
            ask(failure: "could not play") { $0.playSound(bank: sound.bank, track: sound.track) }
        }
        controls.onName = { [unowned self] sound, text in name(sound, text) }
        controls.onStartService = { [unowned self] in service.start { _ in self.refresh() } }
        controls.onFix = { [unowned self] state in
            switch state {
            case .off: service.start { _ in self.refresh() }
            case .bluetoothOff: open("x-apple.systempreferences:com.apple.BluetoothSettings")
            case .waitingForBluetooth: open("x-apple.systempreferences:com.apple.preference.security?Privacy_Bluetooth")
            case .looking, .connected: break
            }
        }
        // The core says when something changed; the window looks again only then.
        service.onChange = { [weak self] in if self?.window.isVisible == true { self?.refresh() } }
        controls.onRunMacro = { [unowned self] item in
            ask(failure: "could not run \(item.name)") { $0.runMacro(name: item.name) }
        }
        controls.onDeleteMacro = { [unowned self] item in deleteMacro(item) }
        controls.onStepsChanged = { [unowned self] in describeSteps() }
        controls.onTryMacro = { [unowned self] in
            let timeline = controls.timeline
            guard timeline.problem.isEmpty else { say(timeline.problem, bad: true); return }
            let host = service.host
            work.async { [weak self] in
                let problem = host.tryMacro(steps: timeline.text)
                DispatchQueue.main.async {
                    guard let self else { return }
                    if problem.isEmpty {
                        // A line sweeps the timeline while it plays.
                        self.controls.playLength = timeline.totalMs
                        self.controls.playBegan = Date()
                        DispatchQueue.main.asyncAfter(deadline: .now() + timeline.totalMs / 1000 + 0.3) { [weak self] in
                            if let began = self?.controls.playBegan, Date().timeIntervalSince(began) * 1000 >= timeline.totalMs { self?.controls.playBegan = nil }
                        }
                    } else { self.say("cannot run: \(problem)", bad: true) }
                    self.refresh()
                }
            }
        }
        controls.onSaveMacro = { [unowned self] in
            let name = controls.macroName.trimmingCharacters(in: .whitespaces), steps = controls.timeline.text
            guard !name.isEmpty else { say("give the macro a name first", bad: true); return }
            guard controls.timeline.problem.isEmpty else { say(controls.timeline.problem, bad: true); return }
            let host = service.host
            work.async { [weak self] in
                let problem = host.saveMacro(name: name, steps: steps)
                DispatchQueue.main.async {
                    self?.say(problem.isEmpty ? "saved \(name)" : "could not save: \(problem)", bad: !problem.isEmpty)
                    self?.refresh()
                }
            }
        }
        gamepad = DroidGamepad(controls: controls, host: service.host, work: work)
        gamepad.refresh = { [unowned self] in refresh() }
        gamepad.tell = { [unowned self] text, bad in say(text, bad: bad) }
    }

    func show() {
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        gamepad.windowOpened()
        refresh()
    }

    private func open(_ address: String) { if let url = URL(string: address) { NSWorkspace.shared.open(url) } }

    /// Ask every two seconds, or stop asking.
    private func poll(_ wanted: Bool) {
        if wanted, refreshTimer == nil {
            refreshTimer = Timer.scheduledTimer(withTimeInterval: 2, repeats: true) { [weak self] _ in self?.refresh() }
        } else if !wanted, refreshTimer != nil {
            refreshTimer?.invalidate(); refreshTimer = nil
        }
    }

    // MARK: talking to the core

    /// Run one call to the droid service off the main thread, show its problem if it has one,
    /// and look at the state again.
    private func ask(failure: String = "", _ call: @escaping (DroidHost) -> String) {
        let host = service.host
        work.async { [weak self] in
            let problem = call(host)
            DispatchQueue.main.async {
                if !problem.isEmpty { self?.say(failure.isEmpty ? problem : "\(failure): \(problem)", bad: true) }
                self?.refresh()
            }
        }
    }

    private func refresh() {
        guard !refreshing else { refreshWanted = true; return }
        refreshing = true
        let host = service.host
        work.async { [weak self] in
            let panel = host.panel()
            DispatchQueue.main.async {
                guard let self else { return }
                self.refreshing = false
                self.show(panel)
                if self.refreshWanted { self.refreshWanted = false; self.refresh() }
            }
        }
    }

    private func show(_ panel: DroidPanel) {
        controls.panel = panel
        poll(window.isVisible && !panel.here)
        // A slider being dragged keeps the value under the finger; while the controller
        // drives, the speeds are the controller's and the sliders keep their own.
        if !controls.padDriving { showSpeeds(panel) }
        if controls.editing != "volume", panel.volume >= 0 { controls.volume = Double(panel.volume) }
        if panel.state != .connected, controls.held != nil { release() }
    }

    private func showSpeeds(_ panel: DroidPanel) {
        if controls.editing != "left" { controls.left = Double(panel.left) }
        if controls.editing != "right" { controls.right = Double(panel.right) }
        if controls.editing != "head" { controls.head = Double(panel.head) }
        if panel.left != panel.right { controls.linkWheels = false }
    }

    private func say(_ text: String, bad: Bool = false) {
        controls.message = text
        controls.messageIsError = bad
        DispatchQueue.main.asyncAfter(deadline: .now() + 4) { [weak self] in
            if self?.controls.message == text { self?.controls.message = "" }
        }
    }

    // MARK: hold to move

    private func hold(_ direction: String) {
        guard controls.held != direction else { return }
        guard controls.connected else { say("no droid connected", bad: true); return }
        print("DROID: holding \(direction)")
        controls.held = direction
        holdTimer?.invalidate()
        let host = service.host
        let send = { [weak self] in
            guard let self else { return }
            self.work.async { _ = host.drive(direction: direction) }
        }
        send()
        // In the common modes: while a mouse button is held the run loop is tracking the
        // mouse, and a timer in the default mode would not fire until it is let go.
        let timer = Timer(timeInterval: 0.25, repeats: true) { _ in send() }
        RunLoop.main.add(timer, forMode: .common)
        holdTimer = timer
    }

    private func release() {
        holdTimer?.invalidate()
        holdTimer = nil
        if controls.held != nil { print("DROID: released") }
        controls.held = nil
        let host = service.host
        work.async { _ = host.halt() }
    }

    private func sendSpeed(_ motor: String) {
        let left = UInt8(clamping: Int(controls.left)), right = UInt8(clamping: Int(controls.right)), head = UInt8(clamping: Int(controls.head))
        let linked = controls.linkWheels
        ask { host in
            switch motor {
            case "head": return host.setSpeeds(left: nil, right: nil, head: head)
            case "left": return host.setSpeeds(left: left, right: linked ? left : nil, head: nil)
            default: return host.setSpeeds(left: linked ? right : nil, right: right, head: nil)
            }
        }
    }

    /// A key while this window is in front. True when it was a drive key (and is used up).
    private func key(_ event: NSEvent) -> Bool {
        let arrows: [UInt16: String] = [126: "w", 125: "s", 123: "a", 124: "d"]
        let letter = event.charactersIgnoringModifiers?.lowercased() ?? ""
        let direction = arrows[event.keyCode] ?? (["w", "a", "s", "d", "q", "e"].contains(letter) ? letter : nil)
        // Letting go of the key that drives always stops the droid — whatever else is held
        // down by then, and wherever the cursor has gone meanwhile.
        if event.type == .keyUp, let direction, controls.held == direction { release(); return true }
        // ⌘1 ⌘2 ⌘3: Sounds, Macros, Controller.
        if event.type == .keyDown, event.modifierFlags.intersection([.command, .control, .option]) == .command,
           let number = Int(event.charactersIgnoringModifiers ?? ""), (1...3).contains(number) {
            controls.tab = number - 1
            return true
        }
        // Nothing below is for a text field: there the keys type, and ⌘Z is the field's own.
        guard !(window.firstResponder is NSText) else { return false }
        // The timeline editor's keys, on the Macros tab.
        if event.type == .keyDown, controls.tab == 1 {
            let held = event.modifierFlags.intersection([.command, .control, .option, .shift])
            if letter == "z", held == .command { controls.undo(); return true }
            if letter == "z", held == [.command, .shift] { controls.redo(); return true }
            if controls.selectedBlock != nil {
                if letter == "d", held == .command { controls.duplicateSelected(); return true }
                // ⌥← ⌥→ move the block one snap step, with ⇧ five. Plain arrows drive the droid.
                if [123, 124].contains(event.keyCode), held == .option || held == [.option, .shift] {
                    controls.nudgeSelected((event.keyCode == 123 ? -1 : 1) * (held.contains(.shift) ? 5 : 1))
                    return true
                }
                // Delete or Backspace.
                if [51, 117].contains(event.keyCode), held.isEmpty { controls.deleteSelected(); return true }
            }
        }
        // The drive keys work everywhere in this window.
        guard event.modifierFlags.intersection([.command, .control, .option]).isEmpty else { return false }
        // 1 to 9 on the Sounds tab: the first nine sounds.
        if event.type == .keyDown, controls.tab == 0, controls.connected,
           let digit = Int(event.charactersIgnoringModifiers ?? ""), (1...9).contains(digit) {
            let sounds = controls.keySounds
            if !event.isARepeat, digit <= sounds.count { controls.onPlay(sounds[digit - 1]) }
            return true
        }
        if event.type == .keyDown {
            if letter == " " { controls.onStop(); return true }
            if letter == "c" { if !event.isARepeat { controls.onCenter() }; return true }
            if let direction { hold(direction); return true }
        } else if direction != nil {
            return true
        }
        return false
    }

    // MARK: macros

    /// Say what the steps being typed add up to, or what is wrong with them. Asks the core's
    /// macro parser only; nothing is sent to the droid.
    private func describeSteps() {
        let steps = controls.macroSteps.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !steps.isEmpty else { controls.macroNote = ""; controls.macroIsValid = false; return }
        let problem = service.host.checkMacro(steps: steps)
        controls.macroIsValid = problem.isEmpty
        controls.macroNote = problem.isEmpty ? service.host.describeMacro(steps: steps) : problem
    }

    private func deleteMacro(_ item: DroidMacro) {
        let alert = NSAlert()
        alert.messageText = "Delete the macro “\(item.name)”?"
        alert.informativeText = item.reaction
            ? "It is a reaction. Without it the droid uses its built-in reaction for that event."
            : "This cannot be undone."
        alert.addButton(withTitle: "Delete")
        alert.addButton(withTitle: "Cancel")
        present(alert, on: window) { [weak self] delete in
            if delete { self?.ask(failure: "could not delete") { $0.deleteMacro(name: item.name) } }
        }
    }

    // MARK: naming a sound

    /// Save the name typed in the window. Empty goes back to the number.
    private func name(_ sound: SoundButton, _ name: String) {
        controls.renaming = nil
        guard let chip = controls.panel?.chip, chip >= 0 else { return }
        ask(failure: "could not name the sound") { $0.nameSound(chip: chip, bank: sound.bank, track: sound.track, name: name) }
    }

    // MARK: the window

    /// Back in front, or back from the Dock: what was missed while it was away is fetched.
    func windowDidBecomeKey(_ notification: Notification) { refresh() }
    func windowDidDeminiaturize(_ notification: Notification) { refresh() }

    func windowDidResignKey(_ notification: Notification) {
        // Never keep driving for a window that is no longer in front.
        if controls.held != nil { release() }
    }

    func windowWillClose(_ notification: Notification) {
        if controls.held != nil { release() }
        gamepad.windowClosed()
        refreshTimer?.invalidate(); refreshTimer = nil
    }
}
