# One job per part: taking the project apart along SOLID

Written 2026-12-07, after Droid Link on a second Mac started a droid server by itself and
took the droid. A plan; nothing in it is done. The numbers were read from the code that day.

## What happened

Droid Link was installed on a second Mac to forward Claude's questions. Its **Connect**
button added the plugin to Claude Code there. The plugin is the whole toolkit: it started a
droid server at the first Claude session (`autostart`, on by default), which took the droid's
single Bluetooth link. The user was never asked and never told.

That is the symptom. The cause is that nothing in the project has one job.

## Findings, by principle

### S — single responsibility: broken everywhere

| Part | Jobs it has today | Evidence |
|---|---|---|
| `bin/droidctl` | 6: droid control, forwarding Claude's questions, dictation, pairing, phones, building and signing the apps | 1,225 lines, 30 commands (`start … api`, `hook`, `ask`, `ears`, `device`, `app`, `link`, `eyes`, `prebuild`) |
| `r2` (program) | 5: droid server, hook decisions, questions, pairing, phones | 23 verbs in `core/r2/src/switches.rs` beside `serve`, `scan`, `drive` |
| `droid-core` (crate) | everything | one crate, 12,049 lines; `ffi.rs` alone 1,932 lines in 14 unrelated sections |
| `hooks.rs` | droid reactions, the Mac's own sounds, what a hook decides | `EVENTS`, `MAC_EVENTS`, `decide` in one file |
| `settings.rs` `SWITCHES` | droid, Mac, network, voice, updates in one list | 11 switches of 5 subjects |
| the app's program | Droid Ears **and** Droid Link | one binary; Link is chosen by bundle id (`main.swift:67`) |
| the plugin | forwarding, droid, dictation | one plugin, 15 hooks, one skill |

### O — open for extension, closed for change: no

A notice ("Claude finished") can go to four places: the droid, the Mac's notch and sound, a
paired Mac, the phones. Each was added by editing the sender (`switches.rs` `send`,
`tell_the_mac`, `MacReactions.poll`, `devices::notify`). There is no "place a notice goes"
to add a new one to: every new place means changing code that already worked.

### L — substitution: pretended

- Droid Link is built as Droid Ears with keys deleted from a plist (`bundle_link`). It is
  not a smaller thing; it is the whole thing wearing less. Everything Droid Ears can do is
  still inside it.
- A phone is a "computer" with `device: true` on the same `Peer` record. Code asks the
  flag instead of having two kinds.

### I — interface segregation: no

- One set of bindings (`droid_core.swift`) for every client. The phone app is linked
  against the droid, Bluetooth and dictation code it never calls (it even links
  CoreBluetooth). Droid Link likewise.
- Claude Code's hooks get one fat command for everything.

### D — dependency inversion: no

- The hook decision reaches straight for a droid server on a port
  (`ask_running_server(port, "/notify")`), so "notify" *means* "droid" at the lowest level.
- `remote::devices` calls `droid::follow` (devices.rs:439) and `droid::follow` calls
  `remote::devices`: phones and droid know each other directly, both ways.
- 14 places in `ffi.rs` and both of `r2`'s files reach into the droid module.

## The rule

**Droid code exists and runs in one place: Droid Ears on the main Mac, and only once the
user has switched "I have a droid" on.** Droid Link never contains it. The phone app never
contains it. A user without a droid never meets it.

## Target

### Parts, each with one job

| Part (new name) | Its one job | Depends on |
|---|---|---|
| crate `relay-core` | Claude's questions, permissions and notices: taking them from hooks, holding them, answering | nothing of ours |
| crate `pair-net` | Pairing two machines with a code; the encrypted connection | nothing of ours |
| crate `phone-link` | What a phone and a Mac say to each other | `pair-net`, `relay-core` |
| crate `ears-core` | Dictation: the recording machine, words, history | nothing of ours |
| crate `droid-core` | The droid: protocol, engine, macros, following | nothing of ours |
| program `claude-relay` | The command Claude Code's hooks run | `relay-core`, `pair-net` |
| program `droid-server` | Holds the Bluetooth link to the droid | `droid-core` |
| program `droidctl` | Drive the droid, sounds, macros (the name is true again) | talks to `droid-server` |
| program `earsctl` | Dictation settings and commands | `ears-core` |
| program `phonectl` | Show, say, look, follow on a phone | `phone-link` |
| script `bin/build` | Build, sign, notarize. Never shipped | — |
| plugin `claude-relay` | Hooks for questions, permissions, notices | program `claude-relay` |
| plugin `claude-droid` | Droid hooks and the droid skill | `droidctl` |

No crate above depends on another's insides. Where two must work together, the one that
needs something states it as an interface and the other supplies it:

- **`NoticePlace`** (in `relay-core`): "something a notice can be sent to". The droid, the
  notch, a paired Mac and the phones each supply one. Adding a fifth changes nothing that
  exists (O, D).
- **`PersonSource`** (in `droid-core`): "something that says where the person is". The
  phones supply it. `droid-core` no longer knows what a phone is (D).
- **`Computer`** and **`Phone`** as two kinds, not one record with a flag (L).

### Bindings, one set per job (I)

`RelayKit`, `PairKit`, `PhoneKit`, `EarsKit`, `DroidKit` for Swift. Each app links only
those it uses.

### What ships where

| | `claude-relay` | pairing | dictation | phones | droid |
|---|---|---|---|---|---|
| **Droid Link** (other computers) | yes | yes | — | — | **never** |
| **Droid Eyes** (phone) | — | yes | — | yes | **never** |
| **Droid Ears**, droid off (default) | yes | yes | yes | yes | not loaded, nothing started |
| **Droid Ears**, droid on | yes | yes | yes | yes | yes |

Droid Link becomes a program of its own, with its own source, not Droid Ears renamed.

## Steps

Each step leaves everything working and `bin/check` passing. Each ends in one commit, shown
before it is made. Nothing is released until all of it is done.

**0. Before anything.** Commit or set aside today's uncommitted phone work (live view, lean
fix, camera permission), so the split starts from a clean tree. On the second Mac, switch
`autostart` off and stop its droid server by hand (one line), so the droid is free meanwhile.

**1. The checks first.** New checks that describe the target and fail today:
- L1: Droid Link's bundle holds no droid program, no droid skill, no Bluetooth key, and its
  program has no droid or Bluetooth symbols.
- X1: the phone app links no Bluetooth and no droid code.
- A1: with a fresh data folder and no droid switched on, a Claude session start starts no
  server and opens no Bluetooth.
They stay red until their step; a red check that is expected is listed as such, never hidden.

**2. Cut the knots (D).** `NoticePlace` and `PersonSource`. `devices` and `follow` stop
calling each other. The hook decision returns "tell these places", not "call the droid
server". Behaviour unchanged; all tests as before.

**3. Five crates (S).** Move the code, without changing it, into `relay-core`, `pair-net`,
`phone-link`, `ears-core`, `droid-core`. Cargo then enforces that none reaches into
another: a wrong dependency no longer compiles.

**4. Five sets of bindings (I).** `ffi.rs` is divided along the crates. Droid Ears links all
five; nothing else changes yet.

**5. The programs (S).** `claude-relay`, `droid-server`, `droidctl`, `earsctl`, `phonectl`,
`bin/build`. The hooks call `claude-relay`. For one version `droidctl hook` and
`droidctl ask` still answer (they hand over to `claude-relay`), so Claude sessions that
were open during the update do not break.

**6. Two plugins.** `claude-relay` (forwarding) and `claude-droid` (droid). The Connect
buttons add `claude-relay` only.

**7. The droid is asked for (A1 turns green).** A switch "I have a droid" in Setup and in
Settings › Droid, off by default. Off: no droid server, no Bluetooth, no droid plugin, no
droid menu. On: the droid plugin is added and the server may start. `autostart` only
exists under that switch.

**8. Droid Link of its own (L1 turns green).** Its own source and program, linking
`RelayKit` and `PairKit` only; its bundle holds `claude-relay` and nothing else.

**9. The phone app (X1 turns green).** Links `PhoneKit` and `PairKit` only.

**10. Computers already set up.** The new Droid Link and Droid Ears, at first start: stop a
droid server the old plugin left running, replace the old plugin by `claude-relay` in the
profiles it was added to, and say so on screen in one sentence. On the main Mac the droid
switch starts **on** only if a droid was linked before; otherwise off.

**11. Words.** README, both "Read me first" notes, the skill: what each app installs, said
truthfully. Then a release.

## The phone work, reviewed the same way (2026-12-07)

Written the same day as this plan, before it. Partly sound, partly the same mistake.

| | Verdict | Evidence |
|---|---|---|
| S | broken | `Eyes` (335 lines): connection, switches, pairing, finding Macs, photos, listening, following. `hold()` in `devices.rs`: one function of 140 lines for questions, outbox, names, live view, pings, photos, sound, positions. `PersonFinder`: finds people, tracks position and makes pictures for the Mac |
| O | broken | each new thing a phone can do edits the same `match` in four files; `Message` has 31 kinds in one list |
| L | mixed | good: `Camera` is replaced by a pretend one in the checks, and it works. Bad: a phone is a `Peer` with a flag |
| I | broken | one message list for computers and phones; the phone app links the whole core, droid and Bluetooth included |
| D | mixed | good: `Platform` is handed in; the follow decision and the person sums are pure and tested alone. Bad: phones and droid code call each other |

Added to the steps:

- **Step 2** also: `hold()` becomes a loop over small handlers, one per subject (questions,
  outbox, live view, sound, photos, position), each with its own state.
- **Step 3** also: `Message` is divided: what two computers say (`pair-net`), what a Mac and
  a phone say (`phone-link`). Neither crate knows the other's kinds.
- **Step 9** also: `Eyes` is divided into pairing, connection, looking, listening,
  following, each its own type; `PersonFinder` no longer makes pictures (a `ViewSender`
  takes frames from it).

## Progress (2026-12-07, night)

`bin/check`: 19 pass, nothing due, nothing failed. 186 tests.

| Step | State | Commit | What was found on the way |
|---|---|---|---|
| 0 phone work committed | done | `af61aa1` | |
| 1 checks L1, X1, A1 | done | `b8e0078` | all three reported DUE at first, with what they found |
| 2 knots cut | done | `8a723d9` | `PersonSource`, `NoticePlace`; the phone connection is seven parts |
| 3 crates | done | `4dfa7f8`, `dd75fc6` | **seven** domain crates, not five: the network needed three (`pair-net`, `relay-net`, `phone-link`), because computers and phones shared one message list and one receiver; the update check is its own (`update-check`). The receiver hands each caller to a `Guest` |
| 4 bindings | done | `1402ba1`, `099c51a` | one crate of bindings per subject (`relay-kit`, `pair-kit`, `forward-kit`, `phone-kit`, `ears-kit`, `droid-kit`), one library per app (`ears-app`, `eyes-app`, `link-app`). Dictation called the droid: cut. **X1 passes** |
| 7 the droid is asked for | done | `8fec98e` | switch `droid`, off by default. **A1 passes** |
| 8 Droid Link of its own | done | `39afb01` | own program, own library, `claude-relay`, own plugin; 9 files, 4.8 MB. **L1 passes**, and L2 (its whole job with only what it carries) and V3 (its window) were added and pass |
| 9 phone app | X1 done | `099c51a` | `Eyes` is still one class of many jobs: not divided yet |
| 5 the programs | done | `87ea13a` | `droidctl` is the droid again; `earsctl` (dictation), `phonectl` (phones), `bin/build` (building), `bin/lib.sh` shared. Not done: `r2` is not renamed `droid-server`; the phones' commands still live inside `r2` |
| 6 two plugins | done | `646ca07` | root plugin is the droid only (no ask hooks, no channel); Droid Ears carries both and adds the relay always, the droid's only while `droid` is on. The droid's hook tells the droid alone (`Droid.alone`). Check **P4** added |
| 10 computers already set up | done | `646ca07` | Droid Ears puts every profile that has something of it right by itself, at start and when the droid switch changes; seen on both profiles here. Droid Link still needs one press of "Update" |
| 11 words, release | words done, not committed | | README, `INSTALL-APP.txt`, `REFERENCE.md`, the skill. The relay's plugin is not offered by hand (its program only comes inside the apps). No release yet |

Crates as they stand (`cargo tree`): `relay-core`, `ears-core`, `update-check`, `pair-net`,
`droid-core` depend on none of ours. `relay-net` and `phone-link` on `pair-net` and
`relay-core`. `eyes-app`, `link-app` and `claude-relay` name no droid, no Bluetooth, no
dictation. Only `ears-app` and `r2` have the droid.

Known and not yet fixed:

- `settings.rs` in `relay-core` still lists every app's switches in one list, the droid's included.
- `relay-kit` is in every app, with the Sessions window's and saved prompts' functions the phone never calls.
- A phone is still a `Peer` with a flag, not a kind of its own.
- `hooks.rs` still names the droid's reactions beside the Mac's.

## What this does not fix by itself

- The other open points from today (phones on a real stand, following with a real droid)
  are separate and wait.
- Step 3 moves about 12,000 lines between crates. It is mechanical, but it touches
  everything: the full check after it is the proof, not a reading of the diff.

## How it is known to be done

- L1, X1 and A1 pass.
- `cargo tree` for Droid Link's program names neither `droid-core` nor `btleplug`.
- On a Mac with only Droid Link: `pgrep droid-server` finds nothing, ever; no file named
  `droidctl` or `droid-server` exists in the app.
- On a fresh Mac with Droid Ears and no droid: macOS never asks for Bluetooth.

Left open after step 11, known and not hidden:
- the phone app's `Eyes` class is still one class of many jobs (step 9, second half);
- `phonectl` and `earsctl` ship in the droid's plugin folder, so Claude has them on its path
  only where the droid's plugin is; phones without a droid have no skill and no command yet;
- `r2` keeps its name and still holds the phones' commands.
