# Droid Eyes: iPhones as Claude's eyes, ears, screen and voice

Written 2026-12-07 as a plan. The same day most of it was built; what stands where is in
**Where it stands** at the end. No iPhone has run it yet.

## The idea

Any number of iPhones on the home network, each one a place where Claude can be reached:
one mounted on the droid, one in the kitchen, one on a desk. Each phone can

- **show** what Claude wants to show: text, a decision, a question with buttons;
- **speak** Claude's answer;
- **listen**: say the name, then talk, as with Droid Ears today;
- **look**: take a photo when Claude asks for one.

**How it is used.** Several phones stand on chargers around the house. The user works on
anything, anywhere. When Claude finishes, or needs a decision, the phones say so (a sound,
the screen lights up with what it is). The user walks to the nearest one, answers by
voice or by touch, and can hold something up to the camera to show it. One phone rides on
the droid: with it the droid can see where it goes, and "follow me" works.

The Mac stays the brain. Claude Code, Droid Ears and the speech model run there. A phone is
a screen, a speaker, a microphone and a camera, and nothing else.

First device: an iPhone 11 (runs the current iOS, so no old-system limits).

## Parts

```
 iPhone (Droid Eyes app)  ──encrypted, home network──▶  Mac (Droid Ears)  ──▶  Claude Code
   screen, speaker,                                       pairing, devices,        plugin tools:
   microphone, camera                                     speech model             show, say, look
```

1. **Droid Eyes**, a new iPhone app (SwiftUI). New folder `src/eyes`.
2. **Droid Ears** learns about devices: a list (name, place, on or off, what each may do),
   in Settings beside "Other computers".
3. **The plugin** gets tools so Claude can use a device: `devices`, `show`, `say`, `look`.

## Pairing and the connection

Reuse what Droid Link has, unchanged in its guarantees:

- Droid Ears already listens (port 8378, announced by Bonjour as `_claudedroid._tcp`).
- The phone finds the Mac, the Mac shows a six-digit code, the phone types it. Once.
- After that every connection is encrypted and both ends prove who they are (Noise, the
  same two patterns as `core/droid-core/src/remote/channel.rs`). An unpaired phone gets
  nothing.

The Rust core (`droid-core`) holds this code. It should build for iOS (`aarch64-apple-ios`)
and be used from Swift through UniFFI as on the Mac, so the phone and the Mac cannot drift
apart. **To check first:** that the core's `remote` part builds for iOS (it uses `snow`,
files and plain sockets; no reason seen why not, but untried).

Differences from Droid Link:

- **The phone keeps one connection open** while the app is in front, and the Mac sends on
  it. (Droid Link opens a connection per question; a phone must be reachable at once.)
- **Frames are small** (65 535 bytes, the Noise limit). A photo and sound go in pieces:
  `PhotoPart { id, index, last, bytes }`, `Sound { bytes }`.
- A device is a new kind of peer in `peers.json`: `device: true`, a place, and switches for
  what is taken from it and sent to it.

## What travels

Phone to Mac:

| Message | When |
|---|---|
| `Hello { name, device }` | first on the connection |
| `Heard { id }`, `Sound { id, bytes }`, `HeardEnd { id }` | the name was said; what is spoken after it |
| `Reply { id, reply }` | a button pressed on a question (same as today) |
| `PhotoPart { … }` | a photo Claude asked for |
| `State { battery, front, camera_ok, microphone_ok }` | at start and on change |

Mac to phone:

| Message | When |
|---|---|
| `Show { id, title, text, until }` | text or a decision to show |
| `Ask { ask }` / `Cancel { id }` | a question or permission, as at the notch |
| `Speak { id, text, voice }` | spoken on the phone with the system voice |
| `Look { id, camera }` | take one photo now |
| `Words { id, text }` | what the Mac understood, shown while the user speaks |

Speech is understood on the Mac, by the model Droid Ears already has. The phone sends
sound only after the name.

## Listening for the name

Two ways; decide after trying both on the iPhone 11:

- **On the phone** (preferred): Apple's on-device speech recognition listens for the name;
  sound leaves the phone only after it. Less network, less of the home's sound on the wire.
  To check: how well it catches a made-up name ("claudito"), and battery use over a day.
- **On the Mac**: the phone streams sound all the time and Droid Ears spots the name as it
  does for its own microphone. Simpler, but a constant stream from every room.

## What iOS allows (the hard limits)

- The camera works **only while the app is in front**.
- The microphone can go on in the background, but iOS may stop the app. The honest setup
  is a **phone on its charger, the app in front, the screen dimmed**, kept there with
  Guided Access. The app keeps the screen awake and dims it itself.
- A phone that sleeps or leaves the app is **shown as away** on the Mac; Claude is told
  "the kitchen device is not there", never left waiting.
- Installing: signed with the Developer account for your own phones (an install lasts a
  year), or TestFlight. The App Store is not needed, and its review is a separate matter.

## Privacy rules, fixed from the first version

- **A photo is taken only when asked**, one at a time: by Claude ("look"), or by the user
  ("look at this"). No video is sent or kept, ever.
- **Following is the one case where the camera stays on**, and only on the droid's phone,
  only while following. The pictures are worked on inside the phone and never leave it:
  what goes to the Mac is numbers (where the person is, how far). The screen says
  "Following" the whole time.
- **The phone shows it**: the screen says "Claude is looking" and flashes when a photo is
  taken, and a sound plays unless switched off.
- **Each device has switches** on the phone itself: camera, microphone, messages. Off on
  the phone wins over anything the Mac asks. (As Droid Link's "Take messages from that Mac".)
- **Photos are not kept** by the app or by Droid Ears: handed to the session that asked,
  then gone. Sound likewise, as with dictation now.
- **Nothing leaves the home network** by this app. Paired devices only, encrypted.
- Claude asks for a look **by device**, and the user sees on the Mac which session asked.
  To decide: whether each look needs a yes at the notch, at least the first per session.
- The README and the phone's first screen say all of this in plain words.

## Places and the droid

A device has a **place**: a room, or "the droid". Claude's tools take a place or a name:
"show it in the kitchen", "look from the droid". When the place is the droid, a look can be
combined with turning the head or driving, which Claude already can do.

Later, not now: another carrier than the Droid Depot droid. Nothing in this plan depends
on the droid; a device on the droid is only a device whose place moves.

## Notices on every phone

What the notch and the droid tell today goes to the phones too: Claude finished, Claude
asks, Claude needs a permission. Each phone shows which session and what, with a sound.
Answered on one phone (or at the Mac, or in the terminal), it goes from all the others,
as `Cancel` does now. Per device: which notices, how loud, quiet hours.

Which phone is "nearest" need not be known: all show it, the one the user touches or
speaks to answers. (Later, if wanted: the phone that hears the voice loudest takes it.)

## The phone on the droid: seeing and following

**"Follow me."** The phone on the droid finds the person and tells the Mac where they are;
the Mac drives the droid (it holds the droid's Bluetooth link, as now). The loop:

```
 phone: camera → find the person → { bearing, distance, sure } 10–15 times a second
 Mac:   turn towards the bearing, drive while too far, stop when near → droid
```

What the iPhone 11 has for this, and what each is for:

| On the phone | Used for |
|---|---|
| **Ultra-wide camera** (120°) | Seeing the person even when close or off to the side; the droid's phone sits low and looks up. |
| **Vision** (Apple's on-device person and body-pose finding) | Where the person is in the picture → bearing; how tall they appear → rough distance. Runs on the phone, no picture leaves it. |
| **ARKit** (camera plus motion sensors) | Where the droid is and which way it points, as it moves: so it knows how far it turned and drove, can come back to where it started, and can keep heading for the person's last place when they step out of view. Also finds the floor. |
| **U1 chip** (ultra-wideband) | Distance to within centimetres, and direction, to another Apple device with the chip: the phone in the user's pocket (iPhone 11 or later) or an Apple Watch (Series 6 or later). Works in the dark, through a crowd, and tells the user from anyone else. The best "who do I follow" there is — **to check**: it needs the app running on the user's phone too, and direction only works in front of the phone. |
| **Motion sensors** (gyroscope, accelerometer) | Tilt: the droid tipping or fallen → stop at once. Bumps: it hit something → stop. |
| **Compass, barometer** | Heading as a second opinion; a step down shows as a jump. Minor. |
| **Microphones** | "Stop" is heard on the droid itself. |

The iPhone 11 has **no LiDAR** (depth sensor; iPhone 12 Pro and later Pro models). With
one, obstacles and drops would be measured; without, they are guessed from the picture.

**Rules for moving, fixed:**

- **It stops by itself** when: the person is lost for more than a moment, the connection
  to the Mac is gone (the Mac stops the droid when the numbers stop coming), the phone
  tilts, anything is said that sounds like "stop", or the user touches the screen.
- **Slow.** Walking pace at most, slower near the person, never closer than about a metre.
- **Stairs and drops are not seen reliably** without LiDAR. Following is for one floor,
  and the README says so. A drop found by ARKit's floor is a reason to stop, not a promise.
- Claude does not drive by looking at photos one by one: too slow (seconds per look).
  Claude says *what* ("follow", "go to the kitchen", "come back"); the phone and the Mac
  do the steering many times a second. Claude can still ask for a photo to see where it is.

**To check before any of it:** whether the droid can carry a phone (about 200 g, high up)
without tipping, and how exactly it turns and drives on the house's floors. If it cannot,
following waits for the other carrier.

## Which session does a phone talk to?

What is said to a phone must reach some Claude. Options, to decide at step 4:

- the session chosen for that device in the Sessions window (simple, explicit);
- a Claude of its own per device ("own" mode, as `ears_mode=own` today);
- the last session that used the device.

Start with the first: each device has "talks to: SESSION", changed with a click.

## Steps, each one usable alone

1. **Pair and show.** The app pairs, appears in Droid Ears' device list, and shows a
   question from Claude with buttons; the answer goes back. Proves the core on iOS, the
   open connection and the device list. No microphone, no camera.
2. **Show and speak.** `show` and `say` tools; the phone displays text and speaks it.
3. **Look.** `look` tool, the photo in pieces, the on-screen sign, the switches.
4. **Listen.** The name, sound to the Mac, the words into the chosen session.
5. **Places and notices.** Several phones, places, notices on all of them.
6. **The droid's eyes.** The phone on the droid: a photo from where the droid is; ARKit
   tells where it is and which way it points.
7. **Follow me.** Person finding on the phone, the steering loop on the Mac, the stop rules.
   Then the U1 chip, if the check says it helps.

Checks for each step go into `bin/check` where they can (the messages and the pairing over
a real connection, in the core tests, as the forwarder tests do now). What only a real
phone can show — camera, microphone, a day on the charger — the user tries.

## Open questions

- Does `droid-core` build for iOS as it is, or must `remote` be split out?
- The name on the phone: good enough with Apple's recognition?
- A yes at the notch for each look, for the first per session, or never?
- Bundle ID and name of the app ("Droid Eyes" is a working name).
- iPad too? (Same app; nothing extra expected.)

## Where it stands (2026-12-07)

Built, and checked on this Mac by `bin/check` (E1: the pretend phone and a receiver over a
real connection; V2: the phone's screens; I1: the iPhone app builds; core tests):

| Step | Built | Checked how | Not checked |
|---|---|---|---|
| 1 Pair and show | yes | E1: pairing, a permission and a question answered on the pretend phone | a real phone |
| 2 Show and speak | yes | E1: text shown, "speaking" reached | the voice itself (silent in checks) |
| 3 Look | yes | E1: a picture back in pieces; refusals in words | a real camera; the pretend one hands over a drawing |
| 4 Listen | yes | E1: a recording sent by the pretend phone, understood by the speech model, words back on the phone | the microphone, the name being spotted on a phone, handing to a real session |
| 5 Places and notices | yes | core tests; Settings picture | several real phones |
| 6 The droid's eyes | phone side written | compiles for iPhone | ARKit on a phone |
| 7 Follow me | yes | the deciding, by tests of numbers; refusal without app and droid | **a droid moving: nothing** |

How to use it now:

- `droidctl eyes open`: the phone app in a Mac window. Pair it with Droid Ears (Settings ›
  Notifications › Other computers › Show a code) and everything but the droid can be tried.
- `droidctl eyes ios open`: the project in Xcode. Choose the team, plug the iPhone in, Run.
- `droidctl device list | show | say | look | place | follow`: what Claude uses.

Answers to the open questions so far:

- The core builds for iOS as it is. Nothing had to be split.
- A photo is taken when Claude asks, with no extra yes at the notch (the phone shows the
  sign; the switches on the phone and on the Mac refuse it). To decide: whether that is enough.
- Which session a phone talks to: the setting `device_session` (a session id), else the
  session that can take a message and was last alive. No screen for choosing it yet.

Known gaps:

- ARKit uses the ordinary back camera, not the ultra-wide one: while following, the phone
  sees less to the sides than the plan hoped. The ultra-wide camera is used for photos.
- The U1 chip is not used yet.
- Notices reach the phones only for the reactions the Mac itself is set to show
  (Settings › Notifications › Which ones).
- The README and the "Read me first" notes do not mention phones yet.
