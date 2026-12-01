# Rebuild boundary — what the Rust core does and what the Swift shell does

Step 3 of [REBUILD-META-PLAN.md](REBUILD-META-PLAN.md). Written 2026-11-28 from today's code
(version 0.8.2) and the four spike results. This is a design to build against, not built
code; names may change once it meets the compiler.

## The rule

**The core decides, the shell does.**

- The **Rust core** holds every decision and every piece of state that is not a macOS
  object: is a recording running, should this text be pasted, which reaction does the droid
  play, what is in the settings. It never opens a window, never asks for a permission,
  never touches the microphone or the keyboard.
- The **Swift shell** owns everything macOS hands out: microphone, keys, pasting, sound,
  windows, permission prompts, the speech model. It reports what happened and carries out
  what the core asks. It takes no decisions of its own.

A test for any line of code: *could it run on a machine with no screen and no microphone?*
If yes, it belongs in the core.

## Two halves of the core, two styles

The core has two parts that behave differently, so they get different interfaces.

| | Ears (dictation) | Droid (server) |
|---|---|---|
| Nature | A state machine. Reacts to events, has no life of its own. | A service. Runs by itself: scans, reconnects, answers HTTP, plays macros. |
| Interface style | **Events in, effects out.** Each call returns the list of things the shell must now do. | **Start, stop, status**, plus a listener the core calls when the state changes. |
| Threads | None of its own. Called from the main thread only. | Its own thread; the listener is called from there and the shell hops to the main thread. |
| Why | No callbacks means no re-entrancy and no locks to get wrong, and tests are plain: feed events, compare effects. | It must keep going while the app does nothing — the same as today's separate `r2` program. |

## Ears: events in

Every call carries the time (`now`, milliseconds on a clock that never jumps), so the core
never reads a clock itself and tests can run a ten-minute recording in a millisecond.

| Event | Sent by the shell when | Carries |
|---|---|---|
| `audio` | a chunk arrives from the microphone (about 8 a second) | samples at 16 kHz, `now` |
| `tick` | 10 times a second, always — even if the microphone has stalled | `now` |
| `key_down` / `key_up` | the push-to-talk key changes | `now` |
| `escape` | Esc is pressed (the shell only holds Esc while told to) | `now` |
| `toggle_recording` | "Start recording / Stop and paste" is chosen in the menu | `now` |
| `transcribed` | the speech model finished a job the core asked for | job id, text, and for a final text the app in front |
| `mic_state` | the microphone stops or starts delivering | working or not |
| `handler_answered` | the separate-Claude handler finished ("own" mode only) | job id, what it printed |
| `setting_changed` | the user changes something in the menu or setup | key, value |
| `settings_file_changed` | the settings file was edited from outside (`droidctl …`) | — |

`tick` is new. Today countdowns only move when sound arrives, so a stalled microphone
freezes them; with `tick` they keep running.

## Ears: effects out

What a call may return. The shell carries them out in order and does nothing else.

| Effect | The shell must |
|---|---|
| `show_box { text, dim }` / `hide_box` | show, update or hide the floating box |
| `box_level { level }` | move the level bars |
| `box_countdown { remaining, total, kind }` / `clear_countdown` | show or clear the countdown; `kind` is silence, Esc or length limit — the shell picks the words |
| `hold_escape { on }` | take Esc as a system hot key, or give it back |
| `transcribe { job, kind, samples }` | run the speech model and answer with `transcribed`; `kind` is preview, final or name check |
| `quiet_sound { on, how }` | `how` is mute or pause, from the user's setting: mute the Mac's sound, or pause what is playing through the media helper — and undo it when `on` is false |
| `copy { text }` | put the text on the clipboard |
| `run_handler { job, text }` | "own" mode only: hand the text to `droidctl heard` and answer with `handler_answered` |
| `paste` | press Cmd-V in the window in front — **never Return** |
| `history_changed` | refresh the history window if it is open |
| `apply_key { name }` | watch a different push-to-talk key |
| `settings_changed` | redraw the menu |
| `log { line }` | write the line to `ears.log` |

There is no effect for the droid's "heard" and "unheard" reactions: the core owns the droid
and plays them itself.

## Who owns what

| State | Owner | Notes |
|---|---|---|
| Recording phase: idle, recording, finishing | Core | |
| Samples of the recording in progress, and the last 6 s while idle | Core | |
| Noise floor, burst detection, "was the name said" | Core | |
| Silence, Esc and length-limit countdowns | Core | driven by `tick` |
| Live preview: frozen text and the part still being redone | Core | |
| Name matching, word replacements | Core | |
| Which apps count as "Claude or a terminal", and the paste-elsewhere rule | Core | the shell only reports the app in front |
| Settings file `~/.droid-depot/config` | Core | one reader and writer instead of two |
| History file | Core | the shell asks for rows to show |
| Droid link, macros, reactions, HTTP API | Core | |
| Which reaction a Claude hook event plays; the yes / no reading of a reply | Core | moves out of the Bash script |
| Audio engine, device changes, microphone watchdog | Shell | reports `mic_state` |
| Key tap and the Esc hot key | Shell | |
| Speech model: loaded or not, downloaded or not, download progress | Shell | FluidAudio's business; the core stores only the chosen model's id |
| System sound and media pause | Shell | whether the pause helper exists is reported to the core at start, so the setting can be offered or hidden |
| Windows, menu, box | Shell | |
| Permissions: microphone, Accessibility, Bluetooth | Shell | Bluetooth is *used* by the core but *asked for* by the shell's `Info.plist` |

## Speech: the one interface that stays inside Swift

Decided after spike A. The core never sees a model, only job ids and text.

```swift
protocol SpeechEngine {
    var models: [SpeechModel] { get }                     // id, name, installed
    func use(_ id: String, progress: (Double) -> Void) async throws   // download if needed, load
    func transcribe(_ samples: [Float]) async -> String
    func unloadIfIdle(after seconds: Double) async
}
```

The Rust route proven in spike A fits behind the same four calls if it is ever wanted.

## Droid: the service interface

| Call | Does |
|---|---|
| `droid_start(port, panel_path, listener)` | start scanning, serving HTTP on the loopback address, reconnecting |
| `droid_stop()` | stop the motors, close the link, stop serving |
| `droid_status()` | service running, Bluetooth on / off / not permitted yet, droid connected, personality, volume, running macro |
| `listener.droid_changed(status)` | called by the core on every change |

Rules that follow from the spikes:

- **"Waiting for Bluetooth permission" is a state of its own.** Spike C showed the library
  goes silent while the prompt is up; the core must report it rather than look hung.
- **The HTTP API does not change** — the same 17 routes (`/status`, `/move`, `/sound`,
  `/macro/run`, `/notify`, `/working` and the rest). The web panel, `droidctl` and the
  Claude hooks keep working untouched.

## One core, two programs

| Program | Contains | For |
|---|---|---|
| **Droid Ears.app** | Swift shell + the whole core as a linked library | everyone who installs the app; the droid service runs inside the app under its own Bluetooth permission |
| **`r2`** (standalone) | the core's droid half with a command line: `serve`, `scan`, `drive`, `script`, and new `hook EVENT`, `config`, `mute` | people who use the plugin without the app, and the Claude hooks |

- Only one of them can serve port 8377. As today: whoever starts first serves; the other
  sees the port answering and uses it.
- `droidctl` stays as the command Claude and the hooks call, but shrinks to a thin wrapper:
  the hook logic, settings reading and reply classification move behind `r2`.

## What the interface looks like in Rust

A sketch in the shape that passed spike B (UniFFI generates the Swift side):

```rust
#[derive(uniffi::Object)]
pub struct Ears { /* state behind one lock */ }

#[uniffi::export]
impl Ears {
    #[uniffi::constructor]
    pub fn new(data_dir: String) -> Arc<Self>;

    pub fn audio(&self, samples: Vec<f32>, now: u64) -> Vec<Effect>;
    pub fn tick(&self, now: u64) -> Vec<Effect>;
    pub fn key_down(&self, now: u64) -> Vec<Effect>;
    pub fn key_up(&self, now: u64) -> Vec<Effect>;
    pub fn escape(&self, now: u64) -> Vec<Effect>;
    pub fn toggle_recording(&self, now: u64) -> Vec<Effect>;
    pub fn transcribed(&self, job: u64, text: String, front_app: Option<String>, now: u64) -> Vec<Effect>;
    pub fn mic_state(&self, working: bool, now: u64) -> Vec<Effect>;
    pub fn handler_answered(&self, job: u64, answer: String, now: u64) -> Vec<Effect>;
    pub fn setting_changed(&self, key: String, value: String) -> Vec<Effect>;
    pub fn settings_file_changed(&self) -> Vec<Effect>;

    pub fn settings(&self) -> Settings;                       // for the menu and setup window
    pub fn history(&self, search: String, limit: u32) -> Vec<Heard>;
}

#[derive(uniffi::Enum)]
pub enum Effect {
    ShowBox { text: String, dim: bool }, HideBox,
    BoxLevel { level: f32 },
    BoxCountdown { remaining: f32, total: f32, kind: Countdown }, ClearCountdown,
    HoldEscape { on: bool },
    Transcribe { job: u64, kind: JobKind, samples: Vec<f32> },
    QuietSound { on: bool, how: Quiet },
    Copy { text: String }, Paste,
    RunHandler { job: u64, text: String },
    HistoryChanged, ApplyKey { name: String }, SettingsChanged,
    Log { line: String },
}
```

Spike B measured the cost of passing a chunk this way at 13 µs — nothing that matters at 8
chunks a second.

## How one dictation flows

Push-to-talk, hold and release:

1. Key goes down → shell sends `key_down` → core answers `show_box("Listening…")`,
   `hold_escape(on)`, `quiet_sound(on)`.
2. Chunks arrive → `audio` → `box_level`; every 0.8 s also `transcribe(preview)`.
3. Preview text comes back → `transcribed` → `show_box(text)`.
4. Key comes up → `key_up` → `clear_countdown`, `hold_escape(off)`, `transcribe(final)`.
5. Final text comes back with the app in front → `transcribed` → `show_box(text)`,
   `copy(text)`, `history_changed`, `quiet_sound(off)`, then `paste` — or a `log` line
   saying why it was not pasted — and `hide_box`. The droid plays "heard" from inside the core.
   In "own" mode step 5 ends with `run_handler` instead of `paste`; the handler's answer
   comes back as `handler_answered` and the core decides what follows.

Esc twice: `escape` → `box_countdown(kind: Esc)`; `escape` again within 3 s → `hide_box`,
`hold_escape(off)`, `quiet_sound(off)`, and the samples are dropped.

## Decisions taken on this design

Answered by the user on 2026-11-28.

| # | Question | Decision |
|---|---|---|
| 1 | Keep "own" mode, where what you say goes to a separate Claude that answers by itself instead of being pasted? | **Keep it.** The rebuild supports both paths, as today, with the settings `ears_mode`, `voice_model`, `voice_speak`, `voice_banner`. |
| 2 | Sound while recording | **Mirror today exactly:** mute (the default), pause, or off. Pause keeps using the helper that ships with VoiceInk and is offered only where that helper is found. |
| 3 | Settings changed from outside while the app runs | **Applied live.** The core watches the settings file; no restart. |

## Not settled here

- **The exact Rust module layout** — left to the plan.
- **Whether the standalone `r2` and the app can share one running droid service** more
  gracefully than "first one wins" — kept as today for now.
- **Launch at login and update checks** — outside the rebuild.
