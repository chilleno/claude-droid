# SwiftUI: what it offers and what to do with it

Written 2026-11-30, against Droid Ears 0.9.5. All eight steps are built. Step 8 has not been looked at on screen yet.

## Where the app stands

Five things are drawn with SwiftUI today: the recording box, the history window, the setup
window, the Droid Controls window and the timeline editor. Each sits inside an AppKit
window and is fed by an observable model. Everything else is AppKit: both menus, every
dialog (8 `NSAlert`), the windows themselves, the key handling.

What the review found, in numbers:

| Finding | Count |
|---|---|
| Hand-written `Binding(get:set:)` | 16 |
| Font sizes written as numbers | 28 |
| Colours written as numbers or AppKit names | 29 |
| Modal AppKit dialogs | 8 |
| Places that use a repeating timer | 9 |
| Settings that have no window, only menu entries or `droidctl config` | all of them (until step 2) |

## What this Mac can build

The Mac has Apple's Command Line Tools, not Xcode. Each feature below was put through the
compiler here (type-check only, macOS 14 target), so the table is measured, not assumed.

| Works | Does not work without Xcode |
|---|---|
| `@Observable`, `@Bindable`, `@Environment(Type.self)` | `@State` |
| `@FocusState`, `@AppStorage` | `#Preview` |
| `Form`, `LabeledContent`, `Table`, `searchable`, `toolbar` | `@Entry` |
| `Canvas`, `TimelineView`, `Charts`, `TipKit` | Swift Testing |
| Symbol effects, content transitions, phase animators | |
| `onKeyPress` with key-down and key-up | |
| `MenuBarExtra`, `Settings` and `Window` scenes, `commands` | |
| `glassEffect` (macOS 26 and later, behind an availability check) | |

Two consequences:

- **`@Bindable` works.** The 16 hand-written bindings exist because `@State` does not work
  and it was assumed nothing of the kind did. Most can go.
- **No previews.** Step 1 below is the substitute.

## The plan

Ordered so that each step makes the next one safer. Sizes: S is up to half a day, M one to
two days, L more.

### 1. Pictures of every view, made without opening a window — done (0.9.5)

- **What was built:** `ears pictures OUT` draws 17 pictures from fixed example data: the
  box (2), the six setup steps, the history (3), the Droid window (4) and the timeline
  editor (2). `bin/check` compares them with the ones kept in `tests/pictures` (check V1);
  `bin/check --keep-pictures` keeps the new ones after someone has looked at them.
- **How:** each view sits in a window that is never shown and draws itself into a bitmap
  of fixed size and scale. This turned out better than `ImageRenderer`, which the plan
  first named: lists, sliders, pickers and text fields are all drawn.
- **Measured:** four runs in a row gave identical pictures. A swapped picture, a missing
  one, an extra one and one of another size were each reported.
- **Limits:** the pictures show the views, not the windows around them (title bars, the
  box's blurred background). The kept ones belong to this Mac and macOS 27; another system
  may draw text slightly differently, and the check then says which system they came from.
- **Seen in the pictures, not fixed:** at the normal zoom the short blocks of the timeline
  cut their labels ("hea…", and "…" for a sound). A candidate for step 6.

### 2. A real Settings window — done (0.9.6)

- **What was built:** one window, opened with ⌘, or "Settings…" in the waveform menu, with
  four tabs. Every change is saved at once and takes effect within a second.
  - *General:* open at login, update check, update address, "Check now", update the plugin.
  - *Dictation:* key, how it is pressed, start by name, names, silence length, the Mac's
    sound while recording, paste into every app. The speech model is shown with a button
    that opens the setup step where it is changed.
  - *Droid:* the six switches for Claude Code, and one tick per reaction (18 events).
  - *Replacements:* the rules of `replacements.txt` as rows; Save puts them in use at once.
- **New for the user:** how the key is pressed, the other names, pasting into every app,
  the single reactions and the replacements had no interface before.
- **Left the menu:** the key, silence and sound submenus, and the login and update entries.
  The menu keeps recording, start by name, history, the droid and the window openers.
- **In the core:** the on / off switches are one list that `droidctl config` and the window
  both go by; reading and saving replacement rules (the file's "#" lines stay); the mute
  list. 100 tests.
- **Checked on the installed app**, through accessibility, reading the settings file after
  each change: update switch, a refused and an accepted update address, how the key is
  pressed (the app logged the change), silence length, paste switch, names, the key itself
  (to F19 and back), a droid switch, one reaction (and `droidctl` saw the same list), a
  rule added, a broken rule left out, a rule removed. The settings were put back as before.
- **Not checked:** ⌘, itself, the look of the real window on screen, that a saved rule
  changes the next dictation (the rule is in the tests, a spoken sentence was not tried),
  the login switch from this window, and the two buttons that open dialogs.
- **Not in the window:** `ears_mode` (session / own). "Own" needs the app restarted to
  work, so a switch would promise more than it does. It stays in `droidctl config`.

### 3. Tidy-up with no change in behaviour — done (0.9.6)

- **Bindings:** the ten that only read and wrote a value are now the short `$model.value`
  form (`@Bindable`). Twelve stay hand-written because the write does something more: it
  saves a setting, calls the core's timeline editor, or tells the setup window.
- **One `Theme.swift`:** 14 named fonts and 18 named colours; no view holds a font size or
  a colour value any more. Ten of the fonts are the system's own text styles (body,
  callout, caption, subheadline, title) instead of point sizes; four sizes that are a
  design choice (the box's words, the drive keys, STOP) keep their number, in the theme.
- **Setup window:** the speech model's state is `notAsked / downloading / loading / ready /
  failed` instead of the numbers 0–4, and the compiler now checks that every state is
  handled.
- **Verified:** all 21 pictures are identical to the ones kept before the change, so the
  switch to system text styles moved nothing. The checks pass. Two changed bindings were
  tried on the installed app (names, start by name).
- **Not covered by a picture:** the macro's steps as text (the one use of the `code` font;
  that part of the editor is folded shut in the pictures), and the setup window while a
  model loads or fails. The download flow itself was not run again.

### 4. Dialogs inside their window — done (0.9.7)

- **What was built:** a dialog asked for from a window now comes down from that window's
  title bar. Only that window waits; the rest of the app goes on, and the app is no longer
  pulled in front of what the user is doing.
  - *Settings:* the answer to "Check now…" (four different ones), the update offer, the
    question before the plugin update and its result.
  - *Droid Controls:* "delete this macro?", and "the droid service could not be started"
    when that window is open.
- **Naming a sound** is no dialog any more: right-click, and a line opens under the sound's
  bank with the field, Save and Cancel. Return saves, Esc cancels.
- **How:** one function (`Dialogs.swift`) shows a dialog on a window when that window is on
  screen, and by itself otherwise. The plan named SwiftUI's own confirmation dialogs; on a
  Mac they draw the same sheet, and one way for all seven places is less to get wrong.
- **Stays a dialog of its own:** microphone denied, the Accessibility explanation, the
  update offer from the menu bar, and any answer whose window was closed meanwhile.
- **Changed text:** "There is nowhere to check yet" now points to the field in Settings,
  not to a terminal command.
- **Checked on the installed app**, through accessibility, with another app in front: the
  "Check now…" answer and the plugin question (cancelled) appeared as sheets on Settings,
  the other app stayed in front, the menu still answered while a sheet was open. A macro
  made for the test was deleted through the sheet; Cancel on a real macro left it alone.
  The macros and settings are as before.
- **Not checked:** naming a sound on a real droid (the sounds are greyed out with no droid
  connected; there is a picture of the line, `droid-naming-sound`, 22 pictures now), the
  plugin update itself and its result sheet, the "could not start" sheet, and the look of
  the sheets on screen.

### 5. History window — done (0.9.8)

- **What was built:**
  - The search field sits in the window's toolbar (`searchable`). The window opens with
    the cursor in it, through `@FocusState`; the code that walked the view tree is gone.
  - ⌘F anywhere in the app (Edit > Find in Voice History) opens the window on the field.
  - Entries are grouped by day: Today, Yesterday, then the date. Each shows its time.
  - Two proper empty views: "Nothing said yet" and the system's "No Results for …".
  - Right-click on an entry: Copy, Paste again, Delete…. A double click still copies.
    The Delete key deletes the selected entry. Deleting asks first, in a sheet.
  - *Paste again* hides Droid Ears, so the app used before is in front, and pastes there
    with the ears' own Cmd-V. Return is not pressed.
- **In the core:** `remove` takes one entry out of the history. Only its line leaves the
  file; lines the program cannot read and lines added meanwhile stay, and the file is
  written beside itself and moved over, never half. 102 tests.
- **Checked on the installed app**, through accessibility: the search field is in the
  toolbar and has the cursor when the window opens, also when opened with the ⌘F entry; a
  search narrowed 51 entries to 1, a search for nothing known showed the empty view. The
  history file is byte for byte as before.
- **Not checked, and why:** the right-click menu and the Delete key. Accessibility cannot
  open a right-click menu on these rows, and a real click or key press would have landed
  in whatever app was in front at the time. So *Copy*, *Paste again* and *Delete…*
  from the menu, the delete sheet and the Delete key were never pressed. What deleting
  does to the file is covered by the core's tests; the way from the menu to it is not.
  Also not checked: the ⌘F key itself (only its menu entry), macOS 14, where the cursor
  does not go to the field by itself.
- **Tried and taken out:** an Edit > Delete entry. It stayed greyed out in every test, so
  it would have been a dead menu entry.
- **Pictures:** the three of the history changed, one is new (`history-empty`); 23 now.
  The toolbar is part of the window, so the search field is not in them.

### 6. Timeline editor — done (0.9.9)

- **Undo and redo:** ⌘Z and ⇧⌘Z, and two buttons beside the zoom. Every change can be
  taken back, also Clear and loading a macro, up to 100 steps. A whole drag is one step.
- **Keys for the selected block:** ⌥← and ⌥→ move it one snap step (with ⇧ five), ⌘D
  duplicates, Delete removes (as before). The plan said plain arrows; those drive the
  droid in this window, so the block keys take ⌥.
- **Pinch to zoom** on the trackpad, beside the slider.
- **Labels are no longer cut off.** A block too narrow for its label shows a short one: an
  arrow for a move, the number for a sound. This was the "hea…" seen in step 1.
- **Where the undo lives:** in the core, not in SwiftUI's undo manager as the plan said.
  The timeline's rules are the core's, so its past is too, and it can be tested there:
  what joins into one step, that a block comes back with its id, that a new change ends
  "do again". 104 tests.
- **Checked on the installed app**, through accessibility: add, add, duplicate, delete,
  then Undo three times, Redo, Clear, Undo. Each time the blocks were the ones expected.
  Macros, settings and history are as before.
- **Not checked:** the keys themselves (⌘Z, ⇧⌘Z, ⌥ arrows, ⌘D) and the pinch. A real key
  press or gesture would have landed in whatever app was in front at the time. The
  keys call the same functions as the buttons that were pressed. Also not checked: that
  a drag by mouse is one step on the real window (the rule is tested in the core).
- **Left out:** drawing ruler and grid with one `Canvas`. Nobody has found the lanes slow,
  and it was not measured.
- **Found on the way:** one settings picture had been kept with a control drawn as
  hovered, because the mouse pointer happened to be over that spot. The picture window
  now takes no mouse events. That this cures it could not be tried (it needs the pointer
  on that spot); three runs in a row were identical.

### 7. Droid Controls window — done (0.9.10)

- **Status pushed, not polled.** The core tells the window when something it shows has
  changed, and the window looks again only then. Before, it asked for everything every
  two seconds. The core already reported link, volume, running macro and moving; it now
  also counts the rest the window shows (speeds, macros, sound names, the last sound, the
  motor header), so a macro saved from a terminal or the web panel appears at once.
- **The timer is kept for one case:** when the droid service is not this app's own (it is
  off, or another program serves the port). Then nobody tells the window anything.
- **A proper "no droid" view** in place of greyed-out sounds: what is the matter, and the
  one button that helps — *Start droid service*, *Open Bluetooth Settings* or *Open
  Bluetooth Privacy Settings*. While looking there is no button, only what to do.
- **A moving symbol** while looking for the droid or waiting for Bluetooth, in the header
  and in that view. It stands still with "reduce motion" on.
- **Keys 1 to 9** play the first nine known sounds on the Sounds tab. Each of those
  buttons shows its key as a small number in the corner.
- **Not done:** "no macros yet" stays one line (now with a symbol). The editor is right
  below it, so a big empty view with a button would only push the editor down.
- **Stays AppKit**, as planned: the window that catches the keys, and the hold timer.
- **Checked on the installed app**, through accessibility: stopping the service from the
  menu turned the window to the "not running" view within a second; its button started
  the service again. Four macros saved and deleted from a terminal: all eight changes
  showed in the window within 0.4 s (asking every two seconds would have missed most).
  Macros and settings are as before. 105 core tests, one new.
- **Not checked:** everything that needs a droid — the number keys, the key numbers on
  real sounds, and that speeds and volume follow changes made elsewhere. Also the two
  Bluetooth buttons (they open System Settings), the moving symbol on screen, and the
  window beside a droid server started from a terminal (the kept timer).
- **Pictures:** the Droid ones changed, one is new (`droid-bluetooth-off`); 24 now. For
  the pictures the symbol stands still.

### 8. The recording box — built (0.9.11), not yet seen

- **The box grows and shrinks smoothly** when the words need another line, instead of
  jumping. A box that appears is simply there.
- **The level bars glide** to each new loudness.
- **The countdown line shrinks evenly** between the ten updates a second.
- **macOS 26 and later: the system's glass** behind the words, darkened so that the white
  words can be read over a bright window too. Older systems keep the blur they had.
- **"Reduce motion"** switches all three movements off.
- **Stays AppKit**, as planned: the panel.
- **A way to look at it:** `Droid Ears box [SECONDS]` (the program inside the app) shows
  the box with example words, then the countdown. Nothing is recorded, typed or pasted.
- **Checked:** the 24 pictures are identical (they show the box's content, not the glass
  or the movement). The demo ran for eight seconds; the window was there, 600 wide, 70
  points tall while listening and 72 with two lines of words.
- **Not checked — this needs the user's eyes:** how the glass looks, whether the words
  read well over bright and dark windows, and whether the three movements feel right.
  Capturing the screen was refused (this session may not record it), so none of it was
  seen. A real dictation was not made either: it would have pasted into whatever app was in front.

### After the eight steps: a review (0.9.12)

A second reader went through all of it before it was committed and found six things, all
fixed; `docs/rebuild/REBUILD-PROGRESS.md` lists them. The one that mattered: a drive key
let go while ⌘ or ⌥ was down did not stop the droid. Step 6 had made that easier to hit by
giving ⌥ and the arrows a meaning.

## Looked at and not recommended

| Idea | Why not |
|---|---|
| SwiftUI app lifecycle with `MenuBarExtra` | It compiles, but the program is also a command-line tool (`ears file`, `ears type`, `ears check`) and decides at start whether it is an app. A rewrite of start-up and both menus, for menus that look the same afterwards. Revisit only if the menus grow. |
| Charts (words per day and the like) | Nobody asked for statistics. |
| TipKit hints | The setup window already explains the three things worth a hint. |
| Installing Xcode to get `@State` and previews | Everyone who builds from source would then need Xcode (about 12 GB) instead of the Command Line Tools. `@Bindable` and step 1 cover most of the gap. |
| Translating the app | Possible later; it needs every text moved into a table first. Separate decision. |

## Order and size

| Step | Size | Risk | User sees |
|---|---|---|---|
| 1 Pictures of every view — done | S | none | nothing |
| 2 Settings window — done | M | low | a lot |
| 3 Tidy-up — done | S–M | low | nothing |
| 4 Dialogs in their window — done | S | low | a little |
| 5 History — done | S | low | some |
| 6 Timeline undo and keys — done | M | medium | some |
| 7 Droid window — done | S–M | medium | a little |
| 8 Recording box — built, not yet seen | S | medium | some |

Steps 2, 5 and 6 need small additions to the Rust core; the rest is Swift only. Every step
ends with `bin/check`, the pictures from step 1, and a reinstall.
