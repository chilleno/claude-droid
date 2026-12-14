# claude-droid — Claude, wherever you are

The goal: Claude you can talk to anywhere in your home, that can reach you when it needs
you, and that you can still give instructions to when you are out. Built from open,
low-cost hardware anyone can make from published blueprints. [Where this is
going](#where-this-is-going).

<p align="center"><img src="docs/images/goal.svg" alt="A house with a desk where Droid Ears runs today, and dashed small listening devices in the living room, kitchen and bedroom, all linked to Claude, which can also be reached from a phone away from home and act on the home." width="860"></p>

**What exists today is the first piece: a toolkit for working with Claude Code on the Mac.**
Talk to Claude instead of typing, hear from Claude when it finishes or needs you, and
answer its questions from wherever you are on the Mac. Everything runs on your Mac: speech
recognition and translation happen locally, and nothing you say is sent anywhere.

It comes as one app, **Droid Ears**, plus a small plugin for Claude Code that the app installs
for you. A Disney **Droid Depot droid** is an optional extra: connect one and it becomes a
desk companion that reacts to what Claude does. Everything else works without it.

**[Download Droid Ears](https://github.com/chilleno/claude-droid/releases/latest)** — Mac with
Apple silicon, macOS 14 or later.

## What it does

<p align="center"><img src="docs/images/today.svg" alt="You speak to Droid Ears on the Mac; it pastes into Claude Code; the plugin's hooks bring questions and notices back; a Droid Depot droid can join over Bluetooth." width="860"></p>

- **Dictation.** Hold a key, or say a name ("Claudito" by default), and speak. A small box
  shows the words as they are recognised; when you stop, the text is pasted where your cursor
  is — Claude, a terminal, an editor, a browser. Return is never pressed: you read it and send
  it yourself. Spanish, English and 23 more languages, recognised on the Mac.
- **Answer Claude at the notch.** When Claude asks a question or wants a permission, it grows
  out of the notch at the top of the screen with its choices. Click one, or press *Speak an
  answer* and say your own; a permission shows the command, with *Allow* and *Deny*. The answer
  goes straight back to Claude Code. Questions from several sessions wait in a line.
- **Know when Claude needs you.** When Claude finishes or is waiting for you, a short sound
  plays and a small droid looks out of the notch with a line such as "Claude has a question".
  You choose which moments, which sound, how loud and through which speakers.
- **Translate as you paste.** Say it in Spanish, paste it in English (or the other way
  round), with the Mac's own translator.
- **Voice history.** Every dictation is kept and searchable. Copy it, paste it again, or
  delete it.
- **Other computers too.** Computers running Claude elsewhere in the house get **Droid Link**,
  a small menu bar app that sends their questions and notices to your main Mac and brings the
  answers back. [More below](#other-computers-droid-link).
- **Every Claude Code setup.** The app finds Claude Code wherever it is installed, and every
  profile you keep (`CLAUDE_CONFIG_DIR`), and adds the plugin to each with one click.
- **Optional: a Droid Depot droid.** It beeps and looks around while Claude works, and plays a
  reaction when Claude finishes or needs you. Claude can drive it, play its sounds and build
  little macros of moves. [More below](#with-a-droid-depot-droid).

<table>
  <tr>
    <td width="50%"><img src="docs/images/notch-question.png" alt="A question from Claude at the notch, with its choices as buttons and the session's title, folder, branch and model."><br><sub><b>Answer Claude at the notch.</b> Which session asks is shown on top.</sub></td>
    <td width="50%"><img src="docs/images/dictation-box.png" alt="The dictation box with the words as they are recognised and a countdown before pasting."><br><sub><b>Dictation.</b> The words appear as you speak; it pastes when you stop.</sub><br><br><img src="docs/images/notch-notice.png" alt="A small droid at the notch saying Claude has a question, with the session's details."><br><sub><b>Notices.</b> A small droid looks out of the notch when Claude needs you.</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/settings-notifications.png" alt="The Notices settings: what the Mac does, which moments, which screen, and the sound."><br><sub><b>Notifications.</b> Which moments, which screen, which sound.</sub></td>
    <td width="50%"><img src="docs/images/droid-controls.png" alt="Droid Controls: a drive pad and a button for every sound of the droid."><br><sub><b>With a droid.</b> Drive it, play its sounds, build macros.</sub></td>
  </tr>
</table>

<sub>The pictures show example data.</sub>

## Get it

1. **[Download](https://github.com/chilleno/claude-droid/releases/latest)**
   `Droid-Ears-VERSION.dmg` from the newest release, open it, and drag Droid Ears onto
   Applications.
2. **Open it.** The first time, macOS asks whether to open an app downloaded from the
   internet: press *Open*. The app is signed and checked by Apple (notarized), so the usual
   setting "App Store and known developers" lets it through.
3. **Follow the setup window.** About two minutes: the microphone, Accessibility (for the key
   and the pasting), the speech model download, your key and name, and — if you use Claude
   Code — one button that adds the plugin to it. Then a try-out.

No terminal is needed at any point. Claude Code is only needed for the parts that talk to
Claude; dictation works in any app on its own.

**Requirements:** a Mac with Apple silicon, macOS 14 or later, and about 500 MB for the speech
model. Some parts need a newer macOS: translation 26.4, the glass look 26. A droid needs
Bluetooth.

## Everyday use

Everything lives under the **waveform icon** in the menu bar: start or stop a recording, the
voice history, *My devices…*, *Notices…*, *Settings…* (⌘,) and *Setup…* to run the setup window again.
Every change in Settings is saved at once.

### Dictation

- **With the key:** hold it while you speak and let go to paste — or tap it to start and tap
  again to paste. **Esc twice** cancels (the first press asks, the second confirms).
- **With your voice:** say the name and keep talking. It pastes after a short silence; a
  countdown in the box warns you, and speaking again resets it.
- Every dictation is also on the clipboard, in case it landed in the wrong window.
- Music or video that is playing is paused or muted while you speak.
- **Settings › Talking:** the key and how it is pressed, the name, translation, the speech
  model, and *Fix words…* for words the speech model keeps getting wrong ("clod" →
  "Claude"). Under *More options*: the silence length, music while you speak, pasting into
  every app or only into Claude and terminals.
- **Speech models:** Parakeet v3 is the default and the one this is tested with. Others from
  the same library can be chosen in the setup window; a model is downloaded only when picked.

### Answering Claude at the notch

When Claude asks something, the question grows out of the notch with its choices as buttons.
Several-choice questions get ticks and a *Done* button. *Speak an answer* records with the
ears and shows your words as you speak; nothing is sent until you press *Send this answer*.
For a permission you see what Claude wants to run, with *Allow* and *Deny*.

**In the terminal and at the notch at once — the first answer wins.** For a session in
**iTerm2**, a question or permission shows in the terminal right away and at the notch too.
Answer in the terminal, and the notch closes by itself; answer at the notch, and Droid Ears
types your choice into that very session (found by its terminal, never by which window is in
front). The first time, macOS asks whether Droid Ears may control iTerm2. A question with
several choices, and sessions in other terminals, keep the old way: the notch holds it, the
terminal waits until you answer or press *Answer in the terminal*, and after a minute it goes
to the terminal by itself (*Settings › Claude › More options*). Sessions of the Claude
desktop app show the question in the app at once; the notch only announces it.

**Which session is asking** is shown on every question and notice, so you know without
looking: the session's title (the name in Claude's sidebar), then its folder, branch, model,
profile and — when `gh` is installed and signed in — the pull request of its branch:
"Claude has a question · Checkout page", "shop · feature/checkout · Opus 5.5 · #42".

Under *Settings › Claude* choose when this happens: **always**, **only while another app is in
front** (Claude's own window asks as usual), or **never**. It needs a Claude Code session that
was started after the plugin was added or updated (or `/reload-plugins` in an open one).

### Other computers: Droid Link

Your main Mac runs Droid Ears. Any other computer whose Claude sessions you want to attend
from it gets **Droid Link** instead: a small menu bar app, with no dictation, no droid and
no microphone, only the local network.

1. On your main Mac: *Settings › Devices › Let other computers and phones connect*,
   then *Show a code*.
2. On the other computer: [download Droid Link](https://github.com/chilleno/claude-droid/releases/latest)
   (`Droid-Link-VERSION.dmg`) and drag it onto Applications. Open it (press *Open* when
   macOS asks about an app from the internet); macOS then asks whether it may find devices
   on the local network: allow it.
3. Droid Link has no window at start and no Dock icon: click its **radio-wave icon in the
   menu bar**. Choose your Mac (it is found on the network by itself), type the six digits,
   press *Pair*. In the same window, *Connect* adds the plugin to that computer's Claude
   Code; start a new Claude Code session afterwards.

From then on, while Droid Link runs there, that computer's questions and permissions grow out
of the notch on your main Mac, labelled with the computer's name, and its notices play there.
When your Mac cannot be reached, Claude simply asks on the other computer, as usual.

Pairing happens once, with a code that works one time for two minutes. After that every
connection is encrypted and both sides prove who they are (the Noise protocol); nothing from
a computer that was not paired is taken. On your main Mac each paired computer has its own
ticks for notices and for questions, and can be forgotten at any time.

### Notices

*Notices…* in the waveform menu (the Notices tab of Settings) holds it; where questions
show and on which screen is under *Settings › Claude*:

- what the Mac does: a sound, the small droid at the notch, questions at the notch;
- which moments: by default only when Claude has finished (done, yes, no) or is waiting for
  you (permission, question, idle). The moments while Claude works are off: fun from a droid,
  noise from a laptop. The ▶ beside each lets you hear and see it;
- on which screen: the MacBook's own screen with the real notch, the screen you are working
  on, or every screen;
- the sound: droid-like beeps made by the app, the Mac's own alert sounds, or your own files
  (one per moment in `~/.claude-droid/sounds`, named `done.wav`, `question.mp3` and so on),
  the volume, and the output (speakers, headphones…).

With a droid connected, the droid makes the sound and the Mac stays quiet.

### Translation

*Settings › Talking › Translate before pasting*: Spanish → English or English → Spanish.
What you say in the source language is pasted in the other one; what you already say in the
target language is pasted as it is. While it translates, the box says so. It adds about a
second. The Mac's own translator does it, on the Mac, for free; the Mac may ask to download
the two languages once (System Settings › General › Language & Region › Translation
Languages). Your replacements apply before and after, so a term the translator gets wrong can
be put right there.

### Claude Code

*Settings › Claude* shows every Claude Code profile on the Mac, each with *Connect* or
"connected"; where the `claude` program was found is under *More options*. `~/.claude` and the
folders beside it named `~/.claude-something` are found by themselves; *Add a folder…* takes
any other, and *Choose…* points the app at a `claude` program it did not find. The plugins
inside the app are updated with the app.

There are two plugins, each with one job, and *Connect* adds what you need:

| Plugin | What it does | Added |
|---|---|---|
| `claude-relay` | Hands Claude's questions, permissions and notices to the app | Always |
| `claude-droid` | The droid's reactions, and how Claude drives it | Only while *Settings › Droid › This Mac has a Droid Depot droid* is on |

Switch the droid off and its plugin is taken out of Claude Code again; nothing of the droid
is installed for people who have none. Droid Link only ever adds `claude-relay`.

Without the app, the droid's plugin can be added by hand (`claude-relay` hands things to an
app, so it only comes inside Droid Ears and Droid Link):

```bash
claude plugin marketplace add chilleno/claude-droid
```

```bash
claude plugin install claude-droid@claude-droid
```

### Updates and login

*Settings › App*: open Droid Ears at login, and the update check. New versions are
published as [releases](https://github.com/chilleno/claude-droid/releases); the app never
downloads or installs anything by itself.

## With a Droid Depot droid

The Disney Droid Depot droids (the build-your-own R-series and BB-series from Galaxy's Edge)
can join in. Tested with an R-series droid; BB-series droids use the same protocol but were
not tried.

### First connection

1. Switch the droid **on** and its remote **off**: the droid takes one Bluetooth link, so the
   remote and the app cannot both hold it.
2. In Droid Ears: **Droid controls…** in the waveform menu (⌘D), or say "start my droid" to
   Claude.
3. macOS asks once whether Droid Ears may use Bluetooth. Allow it.

The droid connects within a few seconds and from then on reacts when Claude finishes or
needs you. Quitting the app frees the droid for its remote.

### What it does

- **Reactions.** It looks around and beeps while Claude works, and plays a sound and moves its
  head when Claude finishes — its own reaction for a yes and for a no — and a different one when
  Claude needs you.
- **Claude can operate it.** "Spin R2 and play a happy sound", "make a macro where he shakes
  his head", "set the volume to 60".
- **Droid controls.** A drive pad (hold a button, or W A S D / arrows, Q E for the head, C to
  center, Space to stop), a button for every sound (keys 1 to 9 play the first nine), and the
  macros with a timeline editor: blocks on three lanes (wheels, head, sound), dragged to when
  they start and stretched to how long they last, played on the droid with a line sweeping
  across. ⌘Z undoes.
- **A game controller.** Any controller macOS knows — PlayStation (DualSense, DualShock 4),
  Xbox, Switch Pro, MFi — paired in System Settings › Bluetooth or plugged in. Choose it in
  the **Controller** tab of Droid controls (⌘3); only the chosen one drives, and the choice is
  remembered (`droid_controller` in the settings file). The tab draws a controller with
  every stick, button, trigger and D-pad direction, in the controller's own symbols; pressed
  controls light up. Next to each job (drive, head, STOP, center, volume, sounds 1 to 9) is
  **Set**: press it, then the button (or push the stick) on the controller that should do
  it. Or click a control in the drawing and pick its job. A stick drives (further = faster,
  let go = stop) or turns the head. One button always stays STOP. The standard set: left stick drives, right stick turns the head, right face
  button (B, ○) is STOP, top button (Y, △) or a right-stick click centers the head, bottom
  and left face buttons and the D-pad play sounds 1 to 6, shoulders change the volume; your
  own is kept as `droid_controller_map`. It drives while the window is open, also with
  another app in front; turning the controller off or choosing None stops the droid at once.

### Reactions

Each moment plays the macro `notify-<moment>`; until you save one, a built-in reaction (head
and sound only, never the wheels) plays.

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

They are ordinary macros: edit them in Droid controls or ask Claude to change them. A reaction
is skipped while you are driving the droid or running a macro yourself. Switch single ones
off in *Settings › Droid*.

A macro that drives can end with **return to start** (`rt`): the droid drives its wheel moves
backwards for the same time. It works by time, not by sensors, so expect close rather than
exact.

### Good to know

- **Battery.** While the app holds the link the droid stays awake. Switch the droid off, or
  stop the droid service from the menu, when you are done.
- **Sounds differ per droid.** Which recording a sound number plays depends on the
  personality chip, so the same macro sounds different on another droid.
- **Wheels move a real robot.** Keep the droid somewhere it cannot fall before asking for
  driving macros.

## Command line

One program per subject. `droidctl` is the droid and nothing else; Claude uses it when the
droid's plugin is there, and so can you (inside Claude Code it is on the path; outside it is
`bin/droidctl` in this folder):

```bash
droidctl help
```

| Command | What it does |
|---|---|
| `droidctl status` | `CONNECTED`, `NO_DROID` or `NOT_RUNNING` |
| `droidctl start` / `stop` | Start the droid service and wait for the droid / stop it |
| `droidctl sound BANK TRACK` | Play a sound |
| `droidctl move DIR MS [SPEED]` | Drive or turn the head |
| `droidctl macro list / run / test / save / delete` | Work with macros |
| `droidctl config` | Show every switch; `droidctl config NAME on\|off` changes one |
| `droidctl mute EVENT` / `unmute EVENT` | Switch one reaction off / back on |
| `droidctl doctor` | Paths, build state and the last log lines |

The others, each with its own `help`:

| Program | Subject |
|---|---|
| `bin/earsctl` | Dictation: `start`, `stop`, `status`, `history`, key, name, replacements |
| `bin/phonectl` | Phones running Droid Eyes: `list`, `say`, `show`, `look`, `follow` |
| `claude-relay` | What the relay's hooks run; `remote` pairs computers, `sessions` lists them |
| `bin/build` | Building: `app install`, `link install`, `eyes ios`, `prebuild` |

## Good to know

- **Coming from 0.12 or older?** From 0.13.0 the apps are signed with an Apple Developer ID.
  To macOS that is a new signer, so it asks once more for the microphone, Accessibility and
  Bluetooth (Droid Link: the local network), and *Open at login* has to be switched on
  again. If Accessibility is listed as on but the key does nothing, remove Droid Ears from
  that list in System Settings › Privacy & Security › Accessibility and add it again.
- **Coming from 0.14 or older?** There was one plugin for everything, under the droid's
  name. Droid Ears swaps it for the two above by itself when it starts — nothing to press —
  and says so in `~/.claude-droid/ears.log`. Sessions that were already open need
  `/reload-plugins`. On a computer with Droid Link, install the new Droid Link and press
  *Connect* once.
- **Coming from the old name, droid-depot?** Nothing is lost. Your data folder moves from
  `~/.droid-depot` to `~/.claude-droid` by itself (a link stays at the old place), and
  *Settings › Claude* shows each profile with the old plugin as "old version"
  with an *Update* button, which swaps it for the new one. The app has a new identity, so
  macOS asks once more for the microphone, Accessibility and Bluetooth, and *Open at login*
  has to be switched on again.
- **Your data** — settings, macros, the voice history, logs — is in `~/.claude-droid/`. It
  survives updates. Delete that folder to start fresh.
- **Privacy.** Speech is recognised on the Mac and translated on the Mac. The app only goes
  online to download a speech model you picked, and for the update check when it has an
  address. Nothing is sent to the maker of the app or to anyone else.
  - *The keyboard.* The app watches for your push-to-talk key and Esc, and nothing else; no
    key is stored or sent.
  - *Claude Code.* To show questions and the Sessions window, the app reads the records
    Claude Code keeps of its own sessions on this Mac. They stay on this Mac.
  - *Other computers.* Only after you pair them with a code, and only on your local network,
    encrypted. A computer running Droid Link sends the Mac you answer at its questions,
    permission requests and notices, the list of its Claude Code sessions, and — while the
    Sessions window is open there — the last messages of those sessions.
- **If the app stops opening.** Apple checks each release for harmful software before it is
  published. Should Apple ever withdraw that approval, macOS stops opening that release;
  the newest release from this page is the fix.
- **When a question does not show at the notch,** `~/.claude-droid/asks.log` has one line per
  question with what happened to it.
- **Pausing what is playing** (instead of muting it) uses a small helper that comes with the
  VoiceInk app; without it, playback is left alone.

## Building from source

Needs Apple's command line tools (`xcode-select --install`) and Rust (<https://rustup.rs>).

```bash
bin/build app install
```

builds the Rust core and the Swift app and installs **Droid Ears.app** in `~/Applications`.
The first build downloads and compiles the speech library and takes a few minutes. The app is
signed with a certificate made on your Mac and kept in `~/.claude-droid/signing`, so the
microphone and Accessibility permissions stay across rebuilds.

```bash
bin/check
```

runs the automated checks: the core's tests, the droid server's answers, the app bundle, the
test recordings and pictures of every view.

## More

- How it works — the droid service, its HTTP API, the Bluetooth protocol, the app's
  internals: [docs/REFERENCE.md](docs/REFERENCE.md)
- How the code is laid out (a Rust core that decides, a Swift shell that does) and how it got
  there: [docs/rebuild/](docs/rebuild/REBUILD-PLAN.md)
- What Claude reads to operate the droid: [skills/droid/SKILL.md](skills/droid/SKILL.md)

## Where this is going

The Mac app and the droid are the first steps towards a bigger goal:

- **Claude in every room.** Small listening and speaking devices around the house, so you
  can talk to Claude from wherever you are, not only from the desk.
- **Open, low-cost hardware.** Devices people can build themselves from published
  blueprints and common parts, instead of buying a closed product.
- **A home assistant with Claude.** Claude that can act on the home, not only answer.
- **Reachable from outside.** Giving Claude instructions, and hearing back, when you are
  away from home.

None of this exists yet beyond what is described above. The pieces that do exist are built
to grow into it: the speech recognition already runs locally, the notifications and
questions already travel between Claude and a separate device (the droid), and the core that
makes the decisions is separate from the app that shows them.

## Licence

MIT — see [LICENSE](LICENSE). What it builds on keeps its own licence: the speech library
FluidAudio (Apache-2.0), the Parakeet speech models it downloads, the terminal view SwiftTerm
(MIT; its notice is in `src/eyes/Sources/EyesKit/Licences/SwiftTerm.txt` and ships inside both
apps), and the Rust crates listed in `core/Cargo.lock` (MIT, Apache-2.0 and MPL-2.0).

This is a fan project, not affiliated with or endorsed by Anthropic, Disney or Lucasfilm:
"Claude" and "Claude Code" are Anthropic's names, used here only to say what the toolkit
works with. The droid protocol knowledge comes from the community projects
[pyDroidDepot](https://github.com/thetestgame/pyDroidDepot) and
[Droid Toolbox](https://github.com/ruthsarian/Droid-Toolbox).
