# Rebuild inventory — what exists today and where it would go

Step 1 of [REBUILD-META-PLAN.md](REBUILD-META-PLAN.md). Read-only survey of version 0.8.2,
taken 2026-11-28. Line counts are approximate (taken from section markers). The "proposed
home" column is a proposal, not a decision — two rows depend on spikes A and C.

Homes:

- **Rust core** — logic with no macOS window or permission attached.
- **Swift shell** — thin code that must talk to a macOS API (microphone, keys, pasting, sound).
- **SwiftUI** — everything the user sees.
- **Stays** — not part of the rebuild.

## Size today

| File | Lines | What it is |
|---|---|---|
| `src/ears/Sources/ears/main.swift` | 2397 | The whole Droid Ears app, one file |
| `src/r2.swift` | 1403 | Droid server: Bluetooth, HTTP API, macros, drive mode |
| `bin/droidctl` | 913 | Bash: the one command Claude and the hooks call |
| `panel/panel.html` | 923 | Web control panel |
| `hooks/hooks.json` | 149 | Claude Code hooks → `droidctl hook …` |
| `skills/droid/SKILL.md` | 227 | What Claude reads to operate the droid |

One outside dependency: FluidAudio (Swift, pinned to a commit), macOS 14 or later.

## The app — `main.swift`

| Piece | Lines (about) | Size | Uses from macOS | Proposed home |
|---|---|---|---|---|
| Launch, arguments, config reading, app delegate | 1–153, 2294–2397 | 250 | AppKit app lifecycle | Swift shell; config reading → Rust core |
| Text helpers: name matching, edit distance, word replacements | 154–259 | 105 | Regular expressions only | **Rust core** |
| Speech model list + transcriber | 260–364 | 105 | FluidAudio (CoreML) | Swift shell (decided after spike A) |
| Floating preview box, level bars | 365–504 | 125 | AppKit panel | **SwiftUI** |
| Quietest point (where to cut long speech) | 473–487 | 15 | none | **Rust core** |
| System sound mute / restore | 505–573 | 70 | CoreAudio | Swift shell |
| History store (file of past transcriptions) | 574–616 | 40 | file only | **Rust core** |
| History window: table, search, copy | 617–766 | 150 | AppKit | **SwiftUI** |
| Droid service: starts and stops the `r2` program | 767–899 | 130 | Process | Goes away if the droid code moves into the core |
| Setup window, six steps | 900–1244 | 345 | AppKit, permission prompts | **SwiftUI** (prompts stay Swift) |
| Menu bar and main menu | 1245–1428 | 185 | AppKit | **SwiftUI** |
| Push-to-talk key and Esc | 1429–1578 | 150 | Event tap, Carbon hot key | Swift shell |
| `Ears` — see the split below | 1579–2276 | 700 | mixed | split |
| Paste keystroke, Accessibility check | 2277–2293 | 15 | CGEvent, Accessibility | Swift shell |

### Inside `Ears` (700 lines, the part that most needs splitting)

| Piece | Proposed home |
|---|---|
| Microphone capture, restart after device change, watchdog | Swift shell |
| Recording state: idle → recording → finishing | **Rust core** |
| Voice start: loudness, burst detection, "does it begin with the name" | **Rust core** |
| Silence countdown, Esc countdown, length limit | **Rust core** |
| Live preview: frozen text + redo the tail | **Rust core** |
| Settings changed from the menu (key, name, model, wake word) | **Rust core** (shell applies the key) |
| Pause and resume playing media | Swift shell |
| Paste into the front window, front-app check | Swift shell |
| Droid reaction on heard / unheard | **Rust core** |

## The droid server — `r2.swift`

| Piece | Lines (about) | Size | Proposed home |
|---|---|---|---|
| Protocol: frames, motor, head and sound commands | 60–94, 354–381 | 65 | **Rust core** |
| Macro language: parse, timeline, steps | 95–353 | 260 | **Rust core** |
| Bluetooth: find, connect, reconnect, write | 382–646 | 265 | **Rust core** (spike C passed) |
| HTTP API and panel serving (loopback only) | 647–939 | 290 | **Rust core** |
| Script mode | 940–989 | 50 | **Rust core** |
| Drive mode (keyboard driving in a terminal) | 990–1160 | 170 | **Rust core** |
| Macro storage and playback | 1161–1403 | 240 | **Rust core** |

## Around them

| Piece | Size | Proposed home |
|---|---|---|
| `droidctl`: start / stop / status, macro, config, mute | 913 total | Thin wrapper stays; logic moves behind the core's command line |
| `droidctl hook`: which reaction for which Claude event, yes / no reading of a reply | part of the above | **Rust core** |
| `droidctl app install`: build, bundle, sign with the local certificate | part of the above | Stays as a build script; gains a Rust build step |
| `panel/panel.html` | 923 | Stays, served by the core |
| `hooks/hooks.json`, `SKILL.md`, docs | — | Stay |
| `dev/mock.py`, `icon/make-icon.swift` | 119 | Stay |

## Rough totals

| Home | Lines today | Share |
|---|---|---|
| Rust core | about 1900 | 40 % |
| Swift shell | about 1000 | 21 % |
| SwiftUI | about 800 | 17 % |
| Stays (panel, wrapper, build) | about 1100 | 23 % |

Speech (about 105 lines) stays in Swift, decided after spike A, so the Rust share is about
1900 lines. Bluetooth (about 265 lines) is included: spike C passed.

## Found while reading — questions for the boundary step

1. **Two processes today.** The app and the droid server are separate programs talking over
   HTTP, and the hooks talk to the server through `droidctl`. People who use the plugin
   without the app start the server from a terminal. So the core must also build as a
   standalone program, not only as a library inside the app.
2. **Settings are a plain `key=value` file** read by both Bash and Swift, each with its own
   reader. One reader in the core would end that duplication.
3. **Pausing media depends on a helper that ships with VoiceInk.** The rebuild is the moment
   to decide whether to keep that dependency.
4. **Microphone samples cross the boundary constantly** (about 8 times a second). The
   interface has to make that cheap — a point for spike B to measure.
5. **Callbacks into the UI.** The core decides "show countdown", "hide box", "paste this";
   the shell does it. The list of those calls is the heart of the boundary.
6. **`main.swift` has no tests.** The fixed bugs are protected only by memory and the log.
   Moving the state machine to Rust is where tests become possible.
