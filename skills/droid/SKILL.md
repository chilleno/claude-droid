---
name: droid
description: Control the user's Disney Droid Depot droid (R2-style robot) over Bluetooth — start or stop its server, drive it, turn or center the head, play its sounds, set volume, create, edit and run macros (emotes), and change how the droid notifies the user when Claude finishes or needs attention. Use when the user mentions their droid, R2, robot, droid macros, emotes or sounds, or droid notifications.
when_to_use: The user asks to move, spin or drive the droid, play a droid sound, make or change a macro or emote, start/stop/check the droid server, open the droid controls, or change what the droid does when Claude finishes a task or needs input.
---

# Droid Depot droid

`droidctl` is the droid's command and nothing else (already on PATH — it ships in this
plugin's `bin/`). It talks to a small local server that holds the Bluetooth link to the
droid. macOS only. Beside it: `earsctl` for dictation (section 5) and `phonectl` for phones
(section 7). Claude's questions and notices are not this plugin's: `claude-relay` carries them.

Run `droidctl help` for the full list. The essentials are below.

## 1. Make sure the droid is reachable

Before any control command, run:

```bash
droidctl start
```

It starts the server if needed, waits up to 25 s for the droid, and prints one first word that
tells you what to do. The exit code says the same.

| First word (exit) | Meaning | What you do |
|---|---|---|
| `CONNECTED` (0) | Droid is linked. | Carry on. |
| `NO_DROID` (2) | Server runs, no droid answered. | Ask the user to switch the droid **on** and its remote **off**, then wait for them. Do not start again — the server keeps looking and connects by itself. Confirm with `droidctl status`. |
| `BLUETOOTH_OFF` (4) | Bluetooth is off on the Mac. | Ask the user to turn Bluetooth on. |
| `BLUETOOTH_BLOCKED` / `BLUETOOTH_DENIED` (3) | macOS refused Bluetooth to the app Claude runs in. | Relay the instructions it printed, word for word: the user runs the printed command once in Terminal or iTerm, or allows their terminal under System Settings > Privacy & Security > Bluetooth. You cannot fix this yourself. |
| `NEED_RUST` / `NEED_SWIFT` / `BUILD_FAILED` (5) | A program could not be built. | Relay the message it printed. |
| `NOT_RUNNING` / `FAILED` (1) | Something else. | Run `droidctl doctor` and show the user what it says. |

A ready-built server ships with the plugin, so the first start needs no build. When the Droid
Ears app is running, `droidctl start` asks the app to hold the droid (the app has its own
Bluetooth permission) instead of starting a server from the terminal. The droid accepts one
Bluetooth link, so while the server holds it the droid's own remote does not work;
`droidctl stop` frees it.

Any control command can also answer `"connected":false` (exit 2) — the droid went off. Same
remedy: ask the user to turn it on; it reconnects by itself.

## 2. Control

```bash
droidctl sound 1 3          # bank 1, track 3 (both zero-based)
droidctl volume 80          # 0-100; the server sets 100 on every connect
droidctl move q 600         # head left for 600 ms
droidctl move d 1500 150    # spin right 1.5 s at speed 150
droidctl center             # head back to the middle
droidctl halt               # stop all motors and any running macro
droidctl status             # includes "chip" (personality id) and the per-motor speeds
```

Directions: `w` forward, `s` backward, `a` spin left, `d` spin right, `q` head left, `e` head
right. A move stops by itself after its time (max 3000 ms per call). Speed is 0–255; 150 is the
default.

**Wheels move a real robot.** Head moves and sounds are always fine. Before the first wheel
move in a conversation (`w s a d`, or a macro with `fw bk sl sr`), make sure the user knows the
droid is about to drive and that it stands somewhere it cannot fall — unless they just asked
for exactly that move. Keep single moves short.

Sound banks (0–11): 0 General use, 1 Droid Depot, 2 Resistance, 3 Unknown, 4 Droid detector,
5 Dok-Ondar's, 6 First Order, 7 Activation, 8 Motor sound, 9 Empty, 10 Blaster, 11 Thruster.
Most banks hold 3–5 tracks; which recording a track is depends on the droid's personality chip,
so you cannot know what a sound is like — play it and ask the user.

## 3. Macros

A macro is one line of text. Actions joined by `,` run one after another; actions joined by `+`
start together, and that group lasts as long as its longest action.

| Action | Meaning |
|---|---|
| `fw:MS[:SPEED]` `bk:…` `sl:…` `sr:…` | wheels forward / backward / spin left / spin right for MS milliseconds (max 10000) |
| `hl:MS[:SPEED]` `hr:MS[:SPEED]` | head left / right |
| `hc[:SPEED]` | center the head (takes 1.5 s) |
| `rt[:PERCENT]` | return to start: drives the wheel moves made so far backwards (opposite direction, same time) |
| `snd:BANK:TRACK` | play a sound; does not wait for it to finish — follow with `wait` if needed |
| `wait:MS` | pause (max 60000) |

One group may hold at most one wheel move (`rt` counts as one), one head action and one sound.

**Head moves need time to show.** At the default speed a head move shorter than about 400 ms
barely leaves the middle and looks like nothing happened. Use `hl:400` or longer, or a higher
speed (`hl:300:255`).

**Timeline form.** When actions must start at arbitrary moments — a head turn that begins half
a second into a spin — give every action its own start time instead: `ACTION@START_MS`, joined
by commas, in any order, without `wait`:

```bash
droidctl macro test 'sr:2000:150@0,snd:1:3@0,hl:500@500,hr:1000@1100,rt@2100,hc@2100'
```

Wheel actions may not overlap each other, head actions may not overlap each other, and sounds
need 300 ms between them; a wheel move, a head move and a sound may overlap freely. `rt@T`
undoes the wheel moves that start before T. The app's macro editor saves this form; both
forms run the same way, so use whichever is simpler for the macro at hand.

`rt` works by time — the droid has no wheel sensors — so the droid ends close to where it
started, not exactly there. If the user says it stops short or goes too far, trim it:
`rt:110` drives 110 % of the way back, `rt:90` 90 % (50–200). Use `rt` at the end of any macro
that drives, so repeated runs do not walk the droid away: `sr:1000:150+snd:0:2,rt`.

```bash
droidctl macro list
droidctl macro test 'hl:400+snd:0:1,hr:800,hc'          # try it without saving
droidctl macro save "curious" 'hl:400+snd:0:1,hr:800,hc' # create or replace
droidctl macro run "curious"
droidctl macro delete "curious"
```

Making a macro with the user: turn their description into steps, `macro test` it, ask how it
looked, adjust, and `macro save` once they are happy. End macros that turn the head with `hc`
so the head does not stay off-center. Quote the steps in single quotes.

## 4. Reactions to what Claude does (on by default)

This plugin's hooks make the droid react by itself. Each moment plays the macro
`notify-<event>`; if none is saved, a built-in one (head and sound only) plays.

| Event | When |
|---|---|
| `connect` | the Bluetooth link to the droid comes up |
| `hello` / `goodbye` | a Claude session starts / ends |
| `prompt` | the user sends a message |
| *working* | while Claude works: a short animation every few seconds |
| `error` | a tool call fails, or the turn dies on an API error |
| `agent-start` / `agent-done` | a sub-agent is launched / reports back |
| `compact` | the session compacts its context |
| `done` | Claude finishes a turn |
| `yes` / `no` | Claude finishes and the reply starts with a clear yes ("Yes", "Yep", "Correct", "Sí"…) / a clear no ("No", "Nope", "Not possible", "Can't"…) |
| `permission` | Claude waits for a permission decision |
| `question` | Claude asks the user a question |
| `idle` | Claude has been waiting for the user for a while |

So when the user asks a yes/no question, begin the reply with the plain word "Yes" or "No" —
the droid then answers with the matching macro. Only the first word counts.

To change a reaction, save a macro under its name and try it:

```bash
droidctl macro save "notify-error" 'snd:6:1+hl:150,hr:300,hl:150,hc'
droidctl notify error
```

Details:

- `permission`, `question` and `idle` use the macro `notify-attention` when it exists and they
  have no macro of their own — one macro for all three "Claude needs you" moments.
- The working animations are four built-in variants, picked at random. Macros whose names
  start with `notify-working` (`notify-working`, `notify-working-2`, …) replace them.
- A reaction is skipped while the droid is driving or running a macro the user started, when
  the same event played in the last 6 seconds, and when the server or droid is off. A working
  animation never blocks a reaction.
- You can add events of your own: save `notify-<name>`, call `droidctl notify <name>`.
- Keep reaction macros to head and sound — no wheels — because they run unattended.

Switches:

```bash
droidctl config                      # show
droidctl config notifications off    # droid stays quiet altogether
droidctl mute prompt                 # switch one reaction off (unmute brings it back)
droidctl mute working                # no animation while Claude works
droidctl config yesno off            # every finished turn plays done, no yes/no reading
droidctl config autostart off        # do not start the server when a Claude session starts
```

With autostart on, a new Claude session starts the server in the background, so the droid
reacts whenever it is switched on.

## 5. Ears: talking to Claude

The ears turn speech into text in the window the user has in front — the user holds a key
(right Option by default) or says the droid's name, speaks, and the text is pasted there.
Return is never pressed for them: they read it and send it themself. So a spoken instruction
arrives as a normal user message; treat it as one. Speech-to-text runs on the Mac (Parakeet v3, Spanish and English).

Only start or stop the ears when the user asks — they use the microphone.

```bash
earsctl start      # LISTENING, or a first word that says what is missing
earsctl stop
earsctl status
earsctl history [WORD]   # what was said recently
```

`earsctl start` answers `LISTENING` when on. Otherwise relay its message: `EARS_BLOCKED` /
`MIC_DENIED` (microphone permission — the user must start the ears once from Terminal or allow
their terminal app), `KEY_BLOCKED` (the key needs Accessibility permission; voice start still
works), `NEED_SWIFT` / `BUILD_FAILED`. The first start builds the ears and downloads the
speech library (a few minutes) and, if missing, the speech model (about 480 MB).

Settings the user may ask you to change (each needs `earsctl stop` + `earsctl start` to apply):

```bash
earsctl key right_option        # or right_command, right_control, fn, f5 …
earsctl press hybrid            # hold | toggle | hybrid (long press = hold, tap = toggle)
earsctl wake on                 # also start by saying the name
earsctl name claudito clato     # the name, then other spellings the model may write
earsctl pause 3.5               # silence that ends a recording started by voice
earsctl other paste             # window not recognised as Claude: paste (default) or off
# the waveform icon in the menu bar has the same settings: key, name on/off, start/stop button
bin/build app install                 # from the source folder: make Droid Ears.app (Dock icon, own permissions); ears start then opens it
earsctl media on                # pause music/video while speaking, resume after
earsctl replace 'WRONG' 'RIGHT' # fix a word the speech model keeps getting wrong
```

Speech recognition makes small mistakes ("giro" for "gira"). Go by the likely meaning; when a
word is wrong again and again, offer to add a `replace` rule.

While the user speaks the droid holds its head turned (`listening`), then chirps (`heard`), or
grumbles when nothing was understood (`unheard`) — three more reaction macros like those above.

## 6. Droid Controls

The Droid Ears app has a Droid Controls window for the user (its menu, or ⌘D in the app) — drive pad,
sound buttons, and a timeline macro editor (drag blocks on wheels / head / sound lanes). Mention it when the user would rather click than describe.

## 7. Phones: a screen, a voice, ears and eyes

The user may have phones on stands around the house (the Droid Eyes app), paired with
Droid Ears. Each has a name and a place ("kitchen", "desk", "droid" for the one the droid
carries). Questions and permissions show on them by themselves; you do the rest:

```bash
phonectl list                         # which phones there are, and which are there now
phonectl say kitchen "The tests pass."          # speak it there
phonectl show kitchen "42 tests pass." --title Done --seconds 30
phonectl look kitchen                 # one photo, front camera: prints PHOTO: /path/to.jpg
phonectl look droid back              # front (default) | back | wide
phonectl follow droid                 # the droid follows the person its phone sees
phonectl follow droid stop
```

`WHICH` is a name, a place, or `-` for the only phone that is there. A phone only takes
part while someone pressed "Listen here" on it: otherwise it is idle and `say` / `show` are
refused in words. Anything but success
starts with `NOT_DONE:` and says why in words (away, camera switched off on the phone, app
not in front): tell the user that, do not retry in a loop.

- **A message that ends with `[Said aloud to the phone "NAME" …]`** was spoken to that
  phone; one that ends with `[Written on the phone "NAME" …]` was typed there, in the
  phone's list of sessions. Either way the user stands at that phone, and
  your answer is read aloud and shown there by itself when your turn ends: begin it with
  what they need to hear, in a sentence or two. No command is needed for that; use
  `phonectl say` / `phonectl show` only to tell them something before the turn ends.
- **A photo**: read the file to see it, then delete it (`rm`) — photos are not kept. Take
  one only when the user asked you to look, or when what they said cannot be done without
  seeing ("is the light on?"). The phone shows a full-screen sign while it is taken.
- **Following** moves the droid by itself. Start it only when the user asked ("follow
  me"), say that it is for one floor (it cannot see stairs), and that "stop" to you, a
  touch on the phone's screen, or losing sight of them ends it.

## 8. More

- `droidctl doctor` — paths, build state, config, last server log lines.
- `droidctl api '/notifies'` — raw messages from the droid; `droidctl api '/raw?hex=…'` sends
  raw bytes. For protocol experiments only, and only when the user asks.
- Protocol, HTTP API and findings: `${CLAUDE_PLUGIN_ROOT}/docs/REFERENCE.md`.
- Saved macros, config and the server log live in `~/.claude-droid/`.
