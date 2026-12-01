# Spike D — the interface in SwiftUI

Step 2 of [REBUILD-META-PLAN.md](REBUILD-META-PLAN.md). Run 2026-11-28.

**Question:** can SwiftUI do the floating box, the menu bar item and the setup window — with
the box showing over other apps without taking the keyboard from the window being dictated
into?

**Answer:** yes, with two conditions found on the way: the box needs a small AppKit wrapper,
and building without Xcode rules out one common SwiftUI feature (`@State`).

## What was built

A throwaway app in `spikes/swiftui-shell/` (about 190 lines, one file), separate from Droid
Ears:

- **Menu bar item** — SwiftUI `MenuBarExtra` with a status line, two actions and Quit.
- **Setup window** — SwiftUI content in an AppKit window, six steps, Back / Continue, a model picker with a
  progress bar, a key picker and a wake-word switch. Placeholder content.
- **Floating box** — SwiftUI content (level bars, growing text, countdown bar on a
  translucent background) inside an AppKit panel that never becomes the active window.

## Results

The self-test showed the box for 6 seconds with changing text while another app (a game, as
it happened) was in front, and asked macOS who had the keyboard:

| Check | Result |
|---|---|
| App in front before the box | the game |
| App in front while the box was shown | the game — unchanged |
| This app active while the box was shown | no |
| Box visible | yes |
| Box holding the keyboard (key window) | no |
| Box grows as text arrives | yes — 58 pt to 113 pt |
| App in front after the box was hidden | the game — unchanged |
| Menu bar item present | yes — macOS accessibility reports it at x=1152 on the main screen, next to Droid Ears' own. (The self-test's own count was wrong: it counted the box.) |
| Opening the app shows the setup window and the box | yes — added after the first try, where a menu-bar-only app looked like nothing had happened |

## Seen by the user

On 2026-11-28 the user went through all six setup steps and watched the box: it appeared at
the bottom of the screen, the text grew, the countdown ran, and typing stayed where it was.
Verdict: **good, go with SwiftUI.** Dark mode and the final look of real content were not
judged — the content was placeholder.

## Found on the way

1. **The box cannot be pure SwiftUI.** SwiftUI has no window type that stays out of the way,
   so the box is an AppKit panel (about 25 lines) with SwiftUI inside. Today's box is already
   such a panel; only its contents change.
2. **`@State` does not compile without Xcode.** In this macOS SDK `@State` needs a compiler
   plugin that ships with Xcode and not with Apple's command line tools, which is all this
   Mac has. The spike keeps view state in observable objects instead, and that compiles.
   This fits the rebuild anyway — state belongs to the core, views only show it — but it is
   a rule to write down: **no `@State` unless Xcode becomes a requirement.**
3. **macOS 14 is enough.** The first version used a SwiftUI window scene, which needs
   macOS 15 to stay closed at launch. The setup window is now made through AppKit with
   SwiftUI content inside, the same pattern as the box, and the spike targets macOS 14 again.
4. **A menu-bar-only app looks dead when opened.** With no window and no Dock icon, opening
   it showed nothing; it was opened six times before the icon was found. Opening the app
   must always show something — as Droid Ears does today.

## Not proven

- **The setup window's real work** — permission prompts, live microphone bars, the model
  download — is placeholder. Those are AppKit and system calls that do not change with
  SwiftUI.
- **The history window** (searchable table) was not built.
- **Pasting while the box is up** was not exercised; the test checks who holds the keyboard,
  which is what pasting depends on.

## What it means for the plan

- SwiftUI for the menu, the setup window and the box contents: go.
- Keep a thin AppKit layer for the panel and for anything about window behaviour.
- View state in observable objects, fed by the core.
- macOS 14 stays the minimum.
- Windows are made through AppKit and filled with SwiftUI; no SwiftUI window scenes.

> **Later:** the `spikes/` folder was deleted on 2026-11-28. Paths into it in this document no
> longer exist. The Rust toolchain moved to `tools/rust`; the check data is in `tests/data/`.
