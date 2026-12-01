import AppKit
import DroidCore
import Foundation
import SwiftUI

// MARK: the macro timeline editor

/// Colours of the three lanes, and red for a block that breaks a rule.
private func laneColor(_ lane: UInt8, clash: Bool) -> Color {
    if clash { return Theme.clash }
    switch lane {
    case 0: return Theme.wheels   // wheels
    case 1: return Theme.head   // head
    default: return Theme.sound  // sound
    }
}

private let rulerHeight: CGFloat = 20
private let laneHeight: CGFloat = 40

/// One block: drag it to change when it starts, drag its right edge to change how long it lasts.
struct TimelineBlock: View {
    let block: MacroBlock
    var controls: DroidControls

    var body: some View {
        let px = controls.zoom
        let width = max(block.lengthMs / 1000 * px, block.lane == 2 ? 30 : 14)
        let selected = controls.selectedBlock == block.id
        ZStack(alignment: .trailing) {
            RoundedRectangle(cornerRadius: 6)
                .fill(laneColor(block.lane, clash: block.clash).opacity(block.resizable || block.lane == 2 ? 1 : 0.6))
            // The whole label when it fits, else the short one: never a cut-off word.
            ViewThatFits(in: .horizontal) {
                Text(block.label).lineLimit(1).fixedSize().padding(.horizontal, 6)
                Text(block.short).lineLimit(1).fixedSize().padding(.horizontal, 3)
                Color.clear
            }
            .font(Theme.label)
            .foregroundStyle(.white)
            .frame(maxWidth: .infinity, alignment: .leading)
            if block.resizable {
                // The right edge: drag to make the move longer or shorter.
                Rectangle()
                    .fill(Theme.grip)
                    .frame(width: 6)
                    .clipShape(RoundedRectangle(cornerRadius: 3))
                    .padding(.vertical, 6)
                    .padding(.trailing, 2)
                    .contentShape(Rectangle().inset(by: -4))
                    .highPriorityGesture(DragGesture(minimumDistance: 1, coordinateSpace: .global)
                        .onChanged { drag in
                            if controls.drag?.id != block.id { controls.drag = (block.id, block.startMs, block.lengthMs); controls.selectedBlock = block.id }
                            guard let from = controls.drag else { return }
                            controls.show(controls.editor.resize(id: block.id, lengthMs: from.length + drag.translation.width / px * 1000))
                        }
                        .onEnded { _ in controls.drag = nil; controls.editor.settle() })
            }
        }
        .frame(width: width, height: laneHeight - 8)
        .overlay(RoundedRectangle(cornerRadius: 6).stroke(Color.white, lineWidth: selected ? 2 : 0))
        .contentShape(Rectangle())
        .onTapGesture { controls.selectedBlock = block.id }
        .gesture(DragGesture(minimumDistance: 2, coordinateSpace: .global)
            .onChanged { drag in
                if controls.drag?.id != block.id { controls.drag = (block.id, block.startMs, block.lengthMs); controls.selectedBlock = block.id }
                guard let from = controls.drag else { return }
                controls.show(controls.editor.moveTo(id: block.id, startMs: from.start + drag.translation.width / px * 1000))
            }
            .onEnded { _ in controls.drag = nil; controls.editor.settle() })
        .help(block.hint)
        .accessibilityElement()
        .accessibilityLabel(Text("block: \(block.hint)"))
        .accessibilityAddTraits(.isButton)
    }
}

/// Ruler, three lanes, the blocks on them, and the line that sweeps across while a macro plays.
struct TimelineLanes: View {
    var controls: DroidControls

    var body: some View {
        let px = controls.zoom
        let seconds = Int(controls.timeline.seconds)
        let width = Double(seconds) * px
        HStack(alignment: .top, spacing: 0) {
            VStack(alignment: .leading, spacing: 0) {
                Color.clear.frame(height: rulerHeight)
                ForEach(["wheels", "head", "sound"], id: \.self) { name in
                    Text(name).font(.caption).foregroundStyle(.secondary).frame(height: laneHeight)
                }
            }
            .frame(width: 52, alignment: .leading)
            ScrollView(.horizontal, showsIndicators: true) {
                ZStack(alignment: .topLeading) {
                    ForEach(0..<seconds, id: \.self) { second in
                        Rectangle().fill(Theme.gridLine).frame(width: 1, height: rulerHeight + laneHeight * 3)
                            .offset(x: Double(second) * px)
                        Text("\(second)s").font(Theme.tiny).foregroundStyle(.secondary)
                            .offset(x: Double(second) * px + 4, y: 3)
                    }
                    ForEach(0..<3, id: \.self) { lane in
                        Rectangle().fill(Theme.lane)
                            .frame(width: width, height: laneHeight - 4)
                            .offset(y: rulerHeight + CGFloat(lane) * laneHeight + 2)
                            .onTapGesture { controls.selectedBlock = nil }
                    }
                    ForEach(controls.timeline.blocks, id: \.id) { block in
                        TimelineBlock(block: block, controls: controls)
                            .offset(x: block.startMs / 1000 * px, y: rulerHeight + CGFloat(block.lane) * laneHeight + 4)
                    }
                    if let began = controls.playBegan {
                        SwiftUI.TimelineView(.animation) { moment in
                            let elapsed = moment.date.timeIntervalSince(began)
                            Rectangle().fill(Theme.accent)
                                .frame(width: 2, height: rulerHeight + laneHeight * 3)
                                .offset(x: elapsed * px)
                                .opacity(elapsed * 1000 <= controls.playLength ? 1 : 0)
                        }
                    }
                }
                .frame(width: width, height: rulerHeight + laneHeight * 3 + 6, alignment: .topLeading)
            }
        }
        .padding(8)
        .background(RoundedRectangle(cornerRadius: 10).fill(Theme.trackBed))
        // Two fingers apart or together on the trackpad: zoom, like the slider.
        .simultaneousGesture(MagnifyGesture()
            .onChanged { pinch in
                if controls.pinchFrom == nil { controls.pinchFrom = controls.zoom }
                controls.zoom = min(240, max(30, (controls.pinchFrom ?? controls.zoom) * pinch.magnification))
            }
            .onEnded { _ in controls.pinchFrom = nil })
    }
}

/// The details of the selected block.
struct BlockInspector: View {
    var controls: DroidControls

    var body: some View {
        let block = controls.timeline.blocks.first { $0.id == controls.selectedBlock }
        if let block {
            let editor = controls.editor
            VStack(alignment: .leading, spacing: 8) {
                HStack(spacing: 10) {
                    let choices = editor.choices(kind: block.kind)
                    if choices.count > 1 {
                        Picker("", selection: Binding(get: { block.kind }, set: { controls.timeline = editor.setKind(id: block.id, kind: $0) })) {
                            ForEach(choices, id: \.kind) { choice in Text(choice.label).tag(choice.kind) }
                        }
                        .labelsHidden()
                        .fixedSize()
                    } else {
                        Text(choices.first?.label ?? block.label).font(Theme.rowTitle)
                    }
                    Stepper(value: Binding(get: { block.startMs / 1000 }, set: { controls.timeline = editor.moveTo(id: block.id, startMs: $0 * 1000) }),
                            in: 0...120, step: 0.05) {
                        Text("starts \(block.startMs / 1000, specifier: "%.2f") s").monospacedDigit()
                    }
                    .fixedSize()
                    if block.resizable {
                        Stepper(value: Binding(get: { block.lengthMs / 1000 }, set: { controls.timeline = editor.resize(id: block.id, lengthMs: $0 * 1000) }),
                                in: 0.1...10, step: 0.05) {
                            Text("lasts \(block.lengthMs / 1000, specifier: "%.2f") s").monospacedDigit()
                        }
                        .fixedSize()
                    } else if block.lane != 2 {
                        Text("lasts \(block.lengthMs / 1000, specifier: "%.2f") s").foregroundStyle(.secondary).monospacedDigit()
                    }
                }
                HStack(spacing: 10) {
                    if block.resizable || block.kind == "hc" {
                        Toggle("own speed", isOn: Binding(
                            get: { block.speed != nil },
                            set: { controls.timeline = editor.setSpeed(id: block.id, speed: $0 ? 150 : nil) }))
                        if let speed = block.speed {
                            Slider(value: Binding(get: { Double(speed) }, set: { controls.timeline = editor.setSpeed(id: block.id, speed: UInt8(clamping: Int($0))) }),
                                   in: 0...255, step: 5)
                                .frame(width: 140)
                            Text("\(speed)").monospacedDigit().frame(width: 30, alignment: .trailing)
                        } else {
                            Text("uses the speed slider").font(.caption).foregroundStyle(.secondary)
                        }
                    }
                    if block.kind == "rt" {
                        Stepper(value: Binding(get: { block.percent ?? 100 }, set: { controls.timeline = editor.setPercent(id: block.id, percent: $0 == 100 ? nil : $0) }),
                                in: 50...200, step: 5) {
                            Text("\(Int(block.percent ?? 100)) % of the way back").monospacedDigit()
                        }
                        .fixedSize()
                    }
                    if block.kind == "snd" {
                        Picker("", selection: Binding(get: { Int(block.bank) }, set: { controls.timeline = editor.setSound(id: block.id, bank: UInt8(clamping: $0), number: block.number) })) {
                            ForEach(Array(editor.banks().enumerated()), id: \.offset) { index, name in Text("\(index) · \(name)").tag(index) }
                        }
                        .labelsHidden()
                        .fixedSize()
                        Stepper(value: Binding(get: { Int(block.number) }, set: { controls.timeline = editor.setSound(id: block.id, bank: block.bank, number: UInt8(clamping: $0)) }),
                                in: 1...99) {
                            Text("sound \(block.number)").monospacedDigit()
                        }
                        .fixedSize()
                        Button("♪ hear") { controls.onPlay(SoundButton(bank: block.bank, track: block.number - 1, label: "", known: true, hint: "")) }
                            .disabled(!controls.connected)
                    }
                    Spacer(minLength: 0)
                    Button("Duplicate") { controls.duplicateSelected() }.help("⌘D")
                    Button("Delete") { controls.deleteSelected() }.help("the Delete key")
                }
            }
            .font(Theme.note)
        } else {
            Text(controls.timeline.blocks.isEmpty ? "Empty. Add a block with the buttons above." : "Select a block to change its details.")
                .font(.caption).foregroundStyle(.secondary)
        }
    }
}

/// The whole editor: add blocks, arrange them in time, try the result on the droid, save it.
struct MacroTimelineEditor: View {
    @Bindable var controls: DroidControls

    private func add(_ title: String, _ kind: String, lane: UInt8) -> some View {
        Button(title) {
            let id = controls.editor.add(kind: kind)
            controls.show(controls.editor.timeline())
            if id != 0 { controls.selectedBlock = id }
        }
        .buttonStyle(.bordered)
        .tint(laneColor(lane, clash: false))
        .controlSize(.small)
        .accessibilityLabel(Text("add \(kind)"))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Text("Name").frame(width: 44, alignment: .leading)
                TextField("macro name, e.g. happy spin", text: $controls.macroName)
                    .textFieldStyle(.roundedBorder)
                    .frame(maxWidth: 280)
            }
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 6) {
                    add("+ forward", "fw", lane: 0); add("+ backward", "bk", lane: 0)
                    add("+ spin ◀", "sl", lane: 0); add("+ spin ▶", "sr", lane: 0); add("+ return", "rt", lane: 0)
                }
                HStack(spacing: 6) {
                    add("+ head ◀", "hl", lane: 1); add("+ head ▶", "hr", lane: 1); add("+ center head", "hc", lane: 1)
                    add("+ sound", "snd", lane: 2)
                }
            }
            TimelineLanes(controls: controls)
            HStack(spacing: 10) {
                Text("zoom").font(.caption).foregroundStyle(.secondary)
                Slider(value: $controls.zoom, in: 30...240)
                    .frame(width: 160)
                Text("\(controls.timeline.totalMs / 1000, specifier: "%.2f") s long")
                    .font(.caption).foregroundStyle(.secondary).monospacedDigit()
                Spacer()
                Button("Undo") { controls.undo() }
                    .disabled(!controls.timeline.canUndo).help("take the last change back (⌘Z)")
                Button("Redo") { controls.redo() }
                    .disabled(!controls.timeline.canRedo).help("do it again (⇧⌘Z)")
            }
            BlockInspector(controls: controls)
            HStack(spacing: 8) {
                Button("▶ Try it") { controls.onTryMacro() }
                    .disabled(!controls.connected)
                    .help("play this on the droid without saving it")
                Button("Save") { controls.onSaveMacro() }
                    .buttonStyle(.borderedProminent)
                Button("Clear") {
                    controls.show(controls.editor.clear())
                    controls.macroName = ""
                }
                if !controls.timeline.problem.isEmpty, !controls.timeline.blocks.isEmpty {
                    Text(controls.timeline.problem).font(.caption).foregroundStyle(Theme.danger)
                }
                Spacer()
            }
            DisclosureGroup("As text") {
                VStack(alignment: .leading, spacing: 6) {
                    Text(controls.timeline.text.isEmpty ? "—" : controls.timeline.text)
                        .font(Theme.code)
                        .textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                    HStack(alignment: .top, spacing: 8) {
                        TextField("paste steps here, e.g. sr:2000:150+snd:1:3,wait:500,hc", text: Binding(
                            get: { controls.macroSteps },
                            set: { controls.macroSteps = $0; controls.onStepsChanged() }), axis: .vertical)
                            .textFieldStyle(.roundedBorder)
                            .font(Theme.code)
                            .lineLimit(1...4)
                        Button("Load into the timeline") {
                            controls.timeline = controls.editor.load(text: controls.macroSteps)
                            controls.selectedBlock = nil
                        }
                        .disabled(!controls.macroIsValid)
                    }
                    if !controls.macroNote.isEmpty {
                        Text(controls.macroNote).font(.caption)
                            .foregroundStyle(controls.macroIsValid ? Color.secondary : Theme.danger)
                    }
                }
                .padding(.top, 4)
            }
            .font(.caption)
            Text("Time runs left to right. Add a block, drag it to when it should start, drag its right edge to make it longer or shorter. Blocks on different lanes can overlap — that is how things happen at the same time; blocks on the same lane cannot (they turn red). “return” drives the wheel moves before it backwards, by time, so roughly. Head moves shorter than about 0.4 s barely show.\nKeys: ⌘Z takes a change back, ⇧⌘Z does it again. For the selected block: ⌥← and ⌥→ move it a step (with ⇧ five steps), ⌘D duplicates, Delete removes. Pinch on the trackpad to zoom.")
                .font(.caption).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}
