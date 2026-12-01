# Rebuild order and safety net

Step 4 of [REBUILD-META-PLAN.md](REBUILD-META-PLAN.md). Written 2026-11-28. Builds on the
[inventory](REBUILD-INVENTORY.md), the four spikes and the [boundary](REBUILD-BOUNDARY.md).

## How the move is made

Four rules hold for every phase.

1. **The app works after every phase.** No phase leaves Droid Ears half-moved. Each ends with
   an installed app that does everything 0.8.2 does.
2. **One kind of change at a time.** A phase either moves code or changes behaviour, never
   both. The only planned behaviour changes are the three already decided (the `tick`
   clock, live settings, a "waiting for Bluetooth permission" state) and they are named
   where they land.
3. **Old and new side by side until the new one is proven.** The Swift code a phase
   replaces is deleted in that phase's last step, after its checks pass — not before.
4. **A way back.** Every phase ends in a version number and a saved state to return to.
   The project uses no version control, by the user's decision, so the saved state is a copy
   of the source per phase in `snapshots/<version>/`; setting that up is
   the first thing to fix (phase 0).

## The phases

Size is relative: S is an afternoon's worth of change, L is the biggest piece.

| # | Phase | Size | What moves | Depends on |
|---|---|---|---|---|
| 0 | Ground | S | Nothing. A first snapshot of the source, the test scripts from this session kept as files, one command that runs the checks. | — |
| 1 | Split the Swift file | M | `main.swift` (2400 lines) becomes about ten files by subject. Not one line of logic changes. | 0 |
| 2 | Rust in the build | S | An empty core linked into the app; `droidctl app install` learns to build it. | 0 |
| 3 | Plain logic | M | Text helpers, the quietest-point cut, settings file, history file → core, each with tests. | 1, 2 |
| 4 | Droid server in Rust, standalone | L | Protocol, macros, HTTP API, Bluetooth → a Rust `r2` that replaces the Swift one. The app still starts it as a separate program. | 2 |
| 5 | Droid inside the app | S | The app runs the droid service in-process; the launcher code goes. New state: waiting for Bluetooth permission. | 4 |
| 6 | Hooks and `droidctl` | S | Which reaction for which Claude event, yes / no reading, mute and config → behind `r2`; `droidctl` becomes a thin wrapper. | 4 |
| 7 | Recording machine | L | Key, Esc, countdowns, finish, paste decision, "own" mode → core, as events in and effects out. New: `tick`, live settings. | 3 |
| 8 | Voice start and live preview | M | Burst detection, name check, frozen-text preview → core. | 7 |
| 9 | SwiftUI | M | Box contents, menu, setup window, history window — one at a time. | 1 (better after 8) |
| 10 | Clean up | S | Dead Swift removed, README and reference rewritten, version 0.9.0. | all |

### Why this order

- **0 before everything** — without a way back, a failed phase cannot be undone.
- **1 before any Rust** — splitting the file needs no new tool and makes every later move a
  small, readable change to one file instead of a cut out of a 2400-line one.
- **2 early and empty** — it is the direct proof spike B could not give: the real app,
  with Rust inside, keeps its microphone and Accessibility grants after a reinstall. If
  that fails, it fails before any code depends on it.
- **4 before 7** — the droid server sits behind HTTP, so the Rust one can be compared with
  the Swift one request by request, and the app does not care which is running. It is the
  largest piece and the safest. The recording machine has no such seam, so it goes later,
  when the build and the habits are settled.
- **7 and 8 apart** — the recording machine is where every bug fixed so far lives. It moves
  alone, with voice start following only once it is proven.
- **9 last** — SwiftUI views show state; they are simplest to write once that state has its
  final home.

### What can run at the same time

Phases 4–6 (droid) and 7–8 (ears) touch different files and can overlap. Phase 9 can start
any time after phase 1 for the history window, which shows nothing but stored rows.

## What "done" means

Every phase is done when all of these hold:

1. The full check list below passes — automated checks run, manual checks confirmed.
2. `droidctl app install` builds, signs and starts the app from a clean build folder.
3. The Swift code the phase replaced is gone.
4. The version is bumped and the state is saved.

Plus, per phase:

| # | Also done when |
|---|---|
| 0 | `snapshots/0.8.2/` holds today's source, and `bin/check` runs the automated checks in one command. |
| 1 | The log of a dictation session is word for word what 0.8.2 writes. |
| 2 | The app log shows the core's version line; key and paste work after reinstall with no permission prompt. |
| 3 | Each moved function has tests written from what the Swift one does today, including the Spanish cases; the settings file is read back unchanged, unknown keys included. |
| 4 | The same requests to the Swift and the Rust server give the same answers; panel, `droidctl` and hooks work unchanged; the real droid connects, plays, moves, runs a macro and reconnects. |
| 5 | Started from the app with no service running, the droid connects; a refused or pending Bluetooth permission is shown as such. |
| 6 | Every hook event plays the reaction it plays today; yes / no reading gives the same answer on the recorded examples. |
| 7 | Every recording behaviour in the check list passes, by test and by hand; a setting changed with `droidctl ears …` applies without restart. |
| 8 | Saying the name starts a recording, the name alone waits for the instruction, and the preview grows while speaking. |
| 9 | Each window shows and does what its AppKit version does; the box still takes no focus. |
| 10 | No Swift file holds a decision the boundary gives to the core. |

## The safety net

The checks that must keep passing. Each bug fixed so far is here, with how it is checked.
"Test" means it runs by itself in `bin/check`; "by hand" means a person must do it.

### Recording

| # | Must stay true | Came from | Checked |
|---|---|---|---|
| R1 | Esc twice within 3 s cancels the recording | fixed 2026-11-23 | Test (core, from phase 7) + script: simulated key and two Esc, log says `(cancelled)` |
| R2 | Esc does nothing to dictation when not recording, and reaches the app in front | fixed 2026-11-23 | Script: Esc while idle is seen downstream. By hand: Esc closes a dialog in another app |
| R3 | During a recording Esc does not reach the app in front | fixed 2026-11-23 | By hand only — no script can see what another app received |
| R4 | One Esc, then nothing for 3 s: recording goes on | design | Test |
| R5 | Return is never pressed | standing rule | Test: no effect exists that could press it. Script: search the Swift source for the Return key code |
| R6 | A slip of the key (under 0.3 s) transcribes nothing | today's code | Test |
| R7 | Hold-and-release pastes; tap starts, tap again pastes | today's code | Test + by hand |
| R8 | Text goes to the clipboard and the history even when it is not pasted | today's code | Test |
| R9 | In a window that is not Claude or a terminal, pasting follows the `ears_other` setting | today's code | Test |
| R10 | Saying only the name waits once for the instruction | today's code | Test (from phase 8) |
| R11 | Countdowns keep running when the microphone delivers nothing | new with `tick` | Test |
| R12 | "Own" mode hands the text to the handler instead of pasting | kept by decision | Test + by hand |

### Microphone and sound

| # | Must stay true | Came from | Checked |
|---|---|---|---|
| M1 | Changing the sound device does not crash the app — idle and mid-recording | crashes of 2026-11-21 | By hand: connect and disconnect AirPods in both states. No script can change devices |
| M2 | The microphone comes back by itself after a device change | same fix | By hand, with M1 |
| M3 | The Mac's sound is muted while recording and restored after — also after a cancel | today's code | By hand |
| M4 | Pause mode pauses and resumes media where the helper exists | kept by decision | By hand |

### Permissions and install

| # | Must stay true | Came from | Checked |
|---|---|---|---|
| P1 | Microphone and Accessibility grants survive a reinstall | signing work | Script: the signing requirement is unchanged. By hand: key and paste work straight after install |
| P2 | The signature is valid | — | Script: `codesign -v --strict` |
| P3 | The bundle holds what it needs (`droidctl`, panel, and `r2` while it is separate) | 0.8.1 | Script |
| P4 | First run on a Mac without grants opens the setup window | 0.8.0 | By hand, rarely — needs the grants removed |

### Speech

| # | Must stay true | Came from | Checked |
|---|---|---|---|
| S1 | The four test recordings give the expected text | spike A's files | Script: `ears file` against saved expected text |
| S2 | A model that is not on the Mac is downloaded when picked, and a failed download keeps the old one | 0.8.0 | By hand, rarely |

### Droid

| # | Must stay true | Came from | Checked |
|---|---|---|---|
| D1 | The bytes sent for handshake, volume, sound, head and motors are the known ones | spike C's log | Test: compare with the bytes recorded on 2026-11-28 |
| D2 | Macros parse and time out the same | today's code | Test: saved macros in, timeline out, compared with the Swift server's |
| D3 | Every HTTP route answers as today | today's code | Script: same requests to old and new server (phase 4), then against saved answers |
| D4 | Connects, plays a sound, moves the head, reconnects after off and on | spike C | By hand, with the droid |
| D5 | Built-in reactions never drive the wheels | README promise | Test |
| D6 | The service started from the app runs under the app's own Bluetooth permission | crash of 2026-11-21 | By hand |

### What the net does not catch

- **Looks.** No check sees the screen; windows and the box need eyes after phase 9.
- **Long runs.** Hours of uptime, sleep and wake, Bluetooth toggled — only use will show.
- **Other Macs.** Everything is checked on this one Mac, Apple silicon, one macOS version.

## Settled before phase 0

Answered by the user on 2026-11-28.

| Question | Decision |
|---|---|
| Version control | **None.** The user decided on 2026-11-28 that no git repository is needed. The way back is a copy of the source per phase in `snapshots/<version>/`. |
| Where Rust lives | **Inside the project**, in `tools/rust` (moved there from the spikes folder, 1.1 GB). Nothing in the home folder or shell profile. Builds set `RUSTUP_HOME` and `CARGO_HOME` to that folder. |
| The spikes folder | **Deleted.** Kept as check data in `tests/data/`: the four test recordings with their expected text, and the droid byte log from spike C. The spike programs themselves are gone; what they showed is in the four spike documents. |
