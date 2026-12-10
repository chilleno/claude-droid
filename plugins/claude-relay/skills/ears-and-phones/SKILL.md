---
name: ears-and-phones
description: Dictation with Droid Ears (earsctl — start, stop, history, key, wake name, word fixes) and the phones paired with it (phonectl — show text, speak, take a photo, follow). Use when the user asks about dictation, the voice history or speech mistakes, or wants something shown, said or seen on one of their phones; also when a message ends with "[Said aloud to the phone …]" or "[Written on the phone …]".
when_to_use: The user asks to start or stop dictation, change its key or name, fix a word the speech model gets wrong, look at what was said; or to show or say something on a phone, take a photo with one, set where a phone stands, or have the droid follow them.
---

# Droid Ears: dictation and phones

Both commands are on PATH (this plugin's `bin/`) on the Mac that runs Droid Ears. macOS only.
`earsctl help` and `phonectl help` list everything.

## 1. Dictation: talking to Claude

The ears turn speech into text in the window the user has in front — the user holds a key
(right Option by default) or says the name they chose, speaks, and the text is pasted there.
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
earsctl media on                # pause music/video while speaking, resume after
earsctl replace 'WRONG' 'RIGHT' # fix a word the speech model keeps getting wrong
```

Speech recognition makes small mistakes ("giro" for "gira"). Go by the likely meaning; when a
word is wrong again and again, offer to add a `replace` rule.

## 2. Phones: a screen, a voice, ears and eyes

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
