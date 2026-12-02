# droid-depot — your Droid Depot droid as a Claude Code sidekick

A Claude Code plugin for the Disney Droid Depot droids (the build-your-own R-series and
BB-series droids from Galaxy's Edge). Once installed:

- **The droid tells you what Claude is doing.** While Claude works it looks around and beeps
  every few seconds. It plays a sound and moves its head when Claude finishes a turn — with
  its own reaction for a yes and for a no — and a different one when Claude needs you
  (permission prompt, question, waiting for input). On by default, nothing to set up.
- **Claude can operate the droid.** "Spin R2 and play a happy sound", "make a macro where he
  shakes his head", "set the volume to 60".
- **Macros.** Short sequences of moves, head turns, sounds and pauses — steps one after another
  or at the same time. Describe one to Claude, or build it in the web panel.
- **Talk to Claude.** Hold a key, or say the droid's name, and speak: a small box shows the
  words as you say them, and the text lands in your Claude window as your message. Speech
  recognition runs on your Mac (Parakeet v3 — Spanish, English and 23 more languages).
- **A web panel** at <http://127.0.0.1:8377/> with a drive pad, a button for every sound, and a
  timeline macro editor: drag blocks on three lanes (wheels, head, sound), stretch them, and
  watch a playhead run across while the droid performs.

Tested with an R-series droid on macOS. BB-series droids use the same protocol but were not
tried.

## Requirements

- A Mac with Bluetooth.
- For the droid alone: nothing more — a ready-built droid server ships with the plugin
  (Apple silicon).
- For the ears (voice input) built from source: Apple's command line tools
  (`xcode-select --install`) and Rust (<https://rustup.rs>).
- Claude Code.
- A Droid Depot droid.

## Just the app, no building

**[Download Droid Ears](https://github.com/chilleno/claude-droid/releases/latest)** — the
dictation app, which also drives the droid. Take `Droid-Ears-VERSION.dmg` from the newest
release, open it, drag the app to Applications, and open it. No terminal is needed at any
point. It needs a Mac with Apple silicon and macOS 14 or later, and neither Claude Code nor
any developer tools.

**No droid is needed.** Dictation, the history and the settings work on their own; the droid
is an extra. A setup window leads through the first run: the two permissions, the speech
model, the key and name, and — only for people who have Claude Code and a droid — one button
that adds this plugin to Claude Code. The plugin rides inside the app, so that button
downloads nothing and replaces the two `claude plugin` commands below.

**The first time, macOS refuses to open it**, because the app is not registered with Apple.
Open System Settings › Privacy & Security, press *Open Anyway* next to Droid Ears, and
confirm. This is needed once. The note inside the image says the same, and what the first
run looks like ([docs/INSTALL-APP.txt](docs/INSTALL-APP.txt)).

To make a release: `droidctl app dmg` (the image lands in `~/.droid-depot/dist/`), then
`gh release create vVERSION ~/.droid-depot/dist/Droid-Ears-VERSION.dmg --title "Droid Ears
VERSION"`. The download link above always opens the newest release.
Make every release on the same Mac: the app is signed with that Mac's own certificate, and
people keep the permissions they gave only while the certificate stays the same.

**Settings.** ⌘, or *Settings…* in the waveform menu opens one window for everything: the
key and how it is pressed, the names, the silence that ends a recording, the droid's
reactions one by one, and the words to put right before pasting. Changes are saved at once.

**Open at login and the update check.** Both are switches in Settings > General: *Open Droid
Ears at login* (macOS keeps this one; it is also under System Settings > General > Login
Items) and *Check for updates automatically* (on by default; `droidctl config updates off`).
The check fetches a few lines of text once a day and, when they name a newer version, adds a
line to the menu that opens the download in the browser. Nothing is downloaded or installed
by the app itself. It only asks when it has an address: `droidctl config update_feed
https://ADDRESS` sets it on this Mac, and an image made after that has the address built
in. `droidctl app dmg` writes the feed file, `latest.txt`, beside the image; fill in where
the image can be downloaded and put the file at that address.

**Say it in one language, paste it in another.** *Settings › Dictation › Translate before
pasting* puts what you say in Spanish into English before it is pasted (or the other way
round). What you say in the target language is left as it is. The Mac's own translator does
it, on the Mac, for free: nothing is sent anywhere and no model is downloaded by the app. It
adds about a second. Needs macOS 26.4 or later; the Mac may have to download the two
languages once (System Settings › General › Language & Region › Translation Languages).
Your replacements apply before and after, so a term the translator keeps getting wrong can
be put right there. The history keeps the translation.

**Claude Code, wherever it is.** *Settings › General › Claude Code* shows where the `claude`
program was found and every Claude Code profile on the Mac, each with *Connect* (adds the
plugin, from inside the app) or "plugin connected". A profile is a folder Claude Code is
started with (`CLAUDE_CONFIG_DIR`); `~/.claude` and the folders beside it named
`~/.claude-something` are found by themselves, and *Add a folder…* takes any other. If
Claude Code is installed somewhere unusual, *Choose…* points the app at the program. The
plugin inside the app is updated with the app, so there is nothing to update by hand.

## Install the plugin

With Droid Ears installed, its setup window does this for you (*Setup…* in the waveform
menu, step 6). By hand, from GitHub:

```bash
claude plugin marketplace add chilleno/claude-droid
```

```bash
claude plugin install droid-depot@droid-depot
```

From a folder on your Mac:

```bash
claude plugin marketplace add /path/to/droid-depot
```

```bash
claude plugin install droid-depot@droid-depot
```

To try it for one session without installing:

```bash
claude --plugin-dir /path/to/droid-depot
```

## First use

1. Switch the droid **on** and its remote **off**. The droid accepts one Bluetooth link, so the
   remote and this plugin cannot both hold it.
2. Start Claude Code and say: **"start my droid"**.
3. macOS asks whether your terminal app may use Bluetooth — allow it. (With the Droid Ears
   app running, the app holds the droid and macOS asks for the app instead.)
4. Claude reports that the droid is connected. From now on it reacts when Claude finishes or
   needs you.

If the droid is off, Claude tells you so and asks you to switch it on; the server keeps
looking and connects by itself once the droid appears. After that first start, the server is
started automatically with every Claude session.

## Everyday use

Ask Claude in plain words. Some examples:

- "Play the droid's sounds one by one so I can name them."
- "Make a macro called *celebrate*: spin right for two seconds while playing a sound, then
  center the head."
- "When you finish a task, use my *celebrate* macro instead."
- "Turn droid notifications off." / "…back on."
- "Stop the droid server, I want to use the remote."

Or open the panel: <http://127.0.0.1:8377/>.

### Reactions

The droid reacts to what happens in Claude Code. Each moment plays the macro `notify-<event>`;
until you save one, a built-in reaction (head and sound only) plays.

| Macro | Plays when |
|---|---|
| `notify-connect` | the droid connects |
| `notify-hello` / `notify-goodbye` | a Claude session starts / ends |
| `notify-prompt` | you send a message |
| `notify-working…` | every few seconds while Claude works (any macro whose name starts this way; one is picked at random) |
| `notify-error` | a command or tool fails |
| `notify-agent-start` / `notify-agent-done` | Claude launches a sub-agent / it reports back |
| `notify-compact` | a long session compacts its memory |
| `notify-done` | Claude finishes a turn |
| `notify-yes` / `notify-no` | Claude's reply starts with a clear yes / a clear no |
| `notify-permission` | Claude waits for your permission |
| `notify-question` | Claude asks you a question |
| `notify-idle` | Claude has been waiting for you for a while |

They are ordinary macros — edit them in the panel or ask Claude to change them. The built-in
ones never use the wheels, so a reaction cannot drive the droid off your desk. A reaction is
skipped while you are driving the droid or running a macro yourself.

Switch single reactions off with `droidctl mute EVENT` (for example `mute prompt`, `mute
working`), all of them with `droidctl config notifications off`.

**Without a droid, the Mac reacts itself.** With Droid Ears running, a reaction that reaches
no droid becomes a short droid-like sound from the Mac, and a small droid looks out of the
top of the screen (out of the notch, where the screen has one) to say what happened: "Claude
has finished", "Claude has a question". With a droid connected the droid makes the sound and
the Mac stays quiet; the small droid still shows. By default the Mac does this only when
Claude has finished or is waiting for you — what happens while Claude works is fun from a
droid and noise from a laptop. Choose the reactions, or switch either part off, under
*Notifications…* in the waveform menu; the ▶ beside each lets you hear and see it. The sounds are
made by the app itself, from arithmetic: no recording of a real droid is in them.

**Answer Claude without switching windows.** When Claude asks a question or wants a
permission while you are in another app, it appears at the top of the screen with its
choices: click one, or press *Speak an answer* and say your own (you see what was understood
before it is sent). A permission shows what would be run, with *Allow* and *Deny*. The
answer goes back to Claude through the plugin's hook — nothing is typed into a terminal.
There is no time limit; *Answer in the terminal* puts it aside and Claude then asks in its
own window. Several questions, from several sessions, wait in a line. While Claude's
window, a terminal or an editor is in front, nothing changes: you are asked there as
always — unless you choose *Always* under *Notifications…*, which suits people who keep
Claude's window in front on one screen and work on another. Switch it off under *Notifications…* in the waveform menu. Needs a new Claude session
after the plugin is updated, so that the new hooks are loaded.

**Which screen.** With several screens, the small droid and the questions appear on the
MacBook's own screen, the one with the real notch, and grow out of it. *Notifications… › On which screen* changes that to the screen you are working on, or to every
screen. On a Mac without a built-in screen it is the screen you are working on.

**Notifications, in one place.** *Notifications…* in the waveform menu (or the last tab of
Settings) holds all of this, at any time after setup: what the Mac does, which reactions,
on which screen, and the sound — the set (the app's droid beeps, the Mac's own alert sounds,
or your own files, one per reaction in `~/.droid-depot/sounds`, named `done.wav`,
`question.mp3` and so on), the volume, and which output it plays through.

A macro that drives can end with **return to start** (`rt`): the droid drives its wheel moves
backwards for the same time, so it ends about where it began. It works by time, not by
sensors, so expect it to be close rather than exact.

### Ears: talk to Claude

Say "start the ears" to Claude, or run `droidctl ears start` in a terminal.

- **Key**: hold right Option (⌥) while you speak and release to paste — or tap it to start and
  tap again to paste. **Esc twice** cancels (the first press asks, the second confirms).
- **Voice**: say the droid's name ("Claudito" by default) and keep talking. It pastes itself
  after 3.5 s of silence; a countdown in the box warns you, and speaking again resets it.
- A small floating box shows the sound level and the words as they are recognised.
- The text is pasted into the window in front — Claude, a terminal, or anything else (a
  remote desktop showing another computer's Claude, a browser). **Return is never pressed**:
  you read what was understood and send it yourself, so nothing goes out by mistake.
  `droidctl ears other off` stops pasting into windows that are not Claude or a terminal;
  the text then waits on the clipboard.
- Every transcription stays on the clipboard and in a searchable **history** (waveform icon in
  the menu bar → Voice history…, or ⌘F in the app). Right-click an entry to copy it, paste it
  again or delete it.
- **As an app**: `droidctl app install` makes **Droid Ears.app** in `~/Applications` — a Dock
  icon you can click, with restart and quit, and its own microphone and Accessibility
  permission (so it no longer matters which terminal started it). Once installed,
  `droidctl ears start` opens the app. Keep it in the Dock with right-click → Options → Keep in
  Dock. After an update, run `droidctl app install` again. The app is signed with a
  certificate made on your Mac and kept in `~/.droid-depot/signing` (your login keychain is
  not touched), so the two permissions are asked once and stay across updates.
- **Setup window**: the first time the app is opened (or any time from its menu → Setup…) it
  walks through the microphone, Accessibility, the speech model download, the key and name,
  and a try-out. The app needs neither Claude Code nor a droid to dictate: it pastes by itself.
- **Droid from the app**: the droid service runs inside the app, under the app's own
  Bluetooth permission, which macOS asks for once. The menu shows the droid's state —
  including "waiting for Bluetooth permission" — and has **Droid controls…** (⌘D; the app's own
  controller window, no browser needed: a drive pad that is always there — hold a button or
  W A S D / arrows, Q E for the head, C to center, Space to stop — beside it a button for
  every sound (the keys 1 to 9 play the first nine), and the macros with their timeline editor: add blocks on three lanes (wheels,
  head, sound), drag them to when they start, drag the right edge for how long they last,
  play the result on the droid with a line sweeping across, save; ⌘Z takes a change back,
  ⇧⌘Z does it again, ⌥← ⌥→ move the selected block, ⌘D duplicates it),
  **Open web control panel** (the same controls as a page in the browser) and
  **Start / Stop droid service**. Both start the service if it is off. Names you give to
  sounds are kept with the droid's data and show in both. With the app running, `droidctl start` and `stop` act on the app's service.
  Quitting the app stops the service and frees the droid for its remote.
- **Speech models**: Parakeet v3 is the default and the one this is tested with. The menu's
  **Speech model…** entry lists alternatives from the same library (Parakeet Ultra, Redux, v2,
  110M, Phonon 2.5, Bark 3.0 and Bark 3.0 Clean); one that is not on the Mac yet is downloaded
  when you pick it, with a progress bar, and the old one stays in use if that fails.
- The same menu holds the settings: **Push-to-talk key** (pick the key, or none), **Start by
  saying the name** (switch the wake word off to use only the key), and **Start recording** /
  **Stop and paste** as a button. Changes apply at once and are remembered — also those made
  with `droidctl ears …` while the ears are running.
- Music or video that is playing is paused while you speak and resumed after.

What it needs:

- **Microphone** permission for the terminal app that starts the ears, and **Accessibility**
  permission for it (for the key and for typing). macOS asks the first time.
- First start: a few minutes to build the core and to download and build the speech library,
  and about 480 MB for the speech model if no other app has fetched it yet. After that
  nothing leaves your Mac.
- Pausing playback uses a small helper that currently comes with the VoiceInk app; without it
  the ears work, they just leave playback alone.

Change the name, key, pause and more with `droidctl ears …` (see `droidctl help`), or ask Claude.

### Command line

Claude uses one command, `droidctl`, and so can you (inside Claude Code it is on PATH; outside
it is `bin/droidctl` in this folder):

```bash
droidctl help
```

| Command | What it does |
|---|---|
| `droidctl start` | Start the server and wait for the droid |
| `droidctl stop` | Stop motors, close the link, stop the server |
| `droidctl status` | `CONNECTED`, `NO_DROID` or `NOT_RUNNING` |
| `droidctl sound BANK TRACK` | Play a sound |
| `droidctl move DIR MS [SPEED]` | Drive or turn the head |
| `droidctl macro list / run / test / save / delete` | Work with macros |
| `droidctl notify done` | Play a reaction by hand |
| `droidctl config notifications off` | Keep the droid quiet |
| `droidctl config autostart off` | Do not start the server with each Claude session |
| `droidctl config yesno off` | No yes/no reading; every finished turn runs `notify-done` |
| `droidctl mute EVENT` / `unmute EVENT` | Switch one reaction off / back on |
| `droidctl ears start` / `stop` | Voice input for Claude on / off |
| `droidctl doctor` | Show paths, build state and the last log lines |

## Good to know

- **Battery.** While the server holds the link the droid stays awake. Switch the droid off, or
  run `droidctl stop`, when you are done.
- **Your data** — macros, settings, the built server, its log — is in `~/.droid-depot/`. It
  survives plugin updates. Delete that folder to start fresh.
- **Bluetooth permission.** If Claude reports `BLUETOOTH_BLOCKED`, the app Claude runs in has no
  Bluetooth access. Run the command it prints once in Terminal or iTerm and allow Bluetooth;
  the server keeps running after that.
- **Sounds differ per droid.** Which recording "Droid Depot 3" is depends on the personality
  chip. Macros are saved by bank and number, so the same macro sounds different on another
  droid.
- **Wheels move a real robot.** Keep the droid somewhere it cannot fall before asking for
  driving macros.

## Sharing it

The easy way is the disk image: `droidctl app dmg`, then pass the file on (see "Just the app,
no building"). It carries the plugin too.

This folder is also both the plugin and its marketplace, so people who use Claude Code can
install the plugin straight from the repository with the two commands above.

## More

- How it works, HTTP API, Bluetooth protocol, findings: [docs/REFERENCE.md](docs/REFERENCE.md)
- How the code is laid out — a Rust core that decides, a Swift shell that does — and how it
  got there: [docs/rebuild/](docs/rebuild/REBUILD-PLAN.md)
- Checking a change: `bin/check` runs the automated tests (`bin/check --keys` adds the one
  that presses simulated keys)
- What Claude reads to operate the droid: [skills/droid/SKILL.md](skills/droid/SKILL.md)

## Licence

MIT — see [LICENSE](LICENSE). What it builds on keeps its own licence: the speech library
FluidAudio (Apache-2.0), the Parakeet speech models it downloads, and the Rust crates listed
in `core/Cargo.lock` (MIT, Apache-2.0 and MPL-2.0).

This is a fan project, not affiliated with or endorsed by Disney or Lucasfilm, and not by
Anthropic either: "Claude" and "Claude Code" are Anthropic's names, used here only to say
what the plugin works with. The protocol
knowledge comes from the community projects
[pyDroidDepot](https://github.com/thetestgame/pyDroidDepot) and
[Droid Toolbox](https://github.com/ruthsarian/Droid-Toolbox).
