# Rebuild progress

The plan is [REBUILD-PLAN.md](REBUILD-PLAN.md). This file says where the work stands:
**all eleven phases are done as of 2026-11-28, version 0.9.0.** What is left is listed under
"Checks not done yet" — things only a person, a voice or the droid can check.
The user asked on 2026-11-28 for the whole migration to run without a stop at each phase,
and allowed every reinstall of the app it needs. No version control (the user's decision):
each finished phase has a copy of the source in `snapshots/<version>/`, and
`snapshots/0.8.2/installed/` holds the app as it was before the rebuild began.

| # | Phase | State | Version | Proof |
|---|---|---|---|---|
| 0 | Ground | done | 0.8.2 | `bin/check` written; baseline in `tests/baseline/check-0.8.2.txt` |
| 1 | Split the Swift file | done | 0.8.3 | all checks pass; app starts with the same log lines |
| 2 | Rust in the build | done | 0.8.4 | app logs `core: droid-core 0.8.4`; Accessibility still granted after reinstall, key works with no prompt |
| 3 | Plain logic | done | 0.8.5 | 16 core tests, 7 of them against 600+ answers captured from the Swift helpers; Swift versions deleted |
| 4 | Droid server in Rust | done, real droid not yet tried | 0.8.6 | 36 core tests (protocol and macros against 130+ answers from the Swift code and the real droid's byte log; 16 engine scenarios on a made-up clock); 51 HTTP answers identical to the Swift server's; `src/r2.swift` deleted; ready-built `bin/prebuilt/r2` |
| 5 | Droid inside the app | done, real droid not yet tried | 0.8.7 | `droidctl start` asks the running app (signal), the app serves port 8377 with Bluetooth on under its own permission and no separate program; `droidctl stop` ends it through the new `/shutdown` route; Swift launcher replaced by a thin wrapper |
| 6 | Hooks and `droidctl` | done | 0.8.8 | 46 core tests; the yes / no reading matches the Bash one on 58 example replies; `droidctl hook`, `mute`, `config` and the reactions of "own" mode pass straight through to `r2`; tried by hand on the real settings file |
| 7 + 8 | Recording machine, voice start, live preview | done — moved together, they share state | 0.8.9 | 75 core tests, 29 of them event scripts for the machine (R1, R2, R4–R12, voice start, limits, preview); on the installed app: key tap then Esc twice cancels, tap–tap runs a transcription round trip, a setting changed with `droidctl` is applied while running. `Ears.swift` is now a shell: it feeds events and carries out effects |
| 9 | SwiftUI | done — looks not yet judged by a person | 0.8.10 | Box contents, history window and setup window are SwiftUI views fed by observable models, inside their AppKit windows. Checked through macOS accessibility: history lists 49 entries newest first; setup shows all six steps with live state, its try-out button starts and stops a recording, Finish closes it and leaves the settings intact. The menu stays an AppKit menu (SwiftUI's menu-bar type needs a SwiftUI app entry point; this program is also a terminal command) |
| 10 | Clean up | done | 0.9.0 | README, reference and skill describe the new layout; the rebuild documents moved to `docs/rebuild/`; all automated checks pass on the installed 0.9.0 |

## Checks not done yet

By hand, needing the user: M1/M2 (sound device change), R3 (Esc not reaching the front app
while recording — confirmed by the user on 0.8.2, not since), D4 and D6 (the real droid),
M3/M4 (sound muted or media paused while recording). Since 0.8.9 also: a real spoken dictation pasted into Claude and into another app, and starting by the name — the logic is tested, the microphone path was only exercised with silence. R2 (`bin/check --esc-idle`) sends a
real Esc to the app in front and has not been run since the baseline.

## Confirmed by the user

- 2026-11-28, on 0.9.0: a spoken dictation ("Hello, hello, it's working, it's working.") was
  transcribed and pasted into Claude; the log shows `pasted into com.anthropic.claudefordesktop`.
  That covers the microphone path, the speech model, the paste and the box for a recording
  started with the key. Not yet: starting by the name, pasting into another app, the droid,
  a sound-device change, Esc while recording, and how the windows look.

## Behaviour that changed, on purpose

- **The droid service now lives in the app.** Quitting Droid Ears stops it (motors first).
  Before, the separate server kept running after the app quit.
- **`droidctl start` with the app running** asks the app to start the service, instead of
  starting a server from the terminal — the terminal often has no Bluetooth permission.
- **New HTTP route `/shutdown`**: stops the service wherever it runs. `droidctl stop` uses it
  when there is no server program to signal.
- **Countdowns run on a clock**, ten times a second, not on arriving sound: the Esc
  countdown no longer freezes when the microphone stalls, and ends by itself after 3 s.
- **Settings changed from outside apply at once.** `droidctl ears key …`, `pause`, `names`
  and the rest reach the running ears within a second; the "restart the ears" hints are gone
  (word replacements still need a restart).
- **"Waiting for Bluetooth permission"** is shown in the menu while the system has not
  answered, and "Bluetooth not allowed" when it was refused.

## Things learned on the way

- The key test must look for the dictation box on screen, not for a log line: with nothing
  playing, a recording starts without writing anything. The first version of the test left
  a recording running twice.
- The bindings generator calls `cargo metadata`, so it must run inside `core/` with cargo
  on `PATH`.
- Build output of the core lives in `~/.droid-depot/build-core`, next to the ears' own.
- A droid server needs Bluetooth permission, which this session's shell does not have. The
  checks run it as a small test app (`tests/droid/as-app.sh`) that reuses the identifier
  allowed during spike C.
- The engine first asked to be woken "now" for ever while a working animation was already
  playing — found by the test bench, which now fails any test that spins.

## After the rebuild

- **0.9.1 — a Droid window in the app** (step 1 of moving the web controls to SwiftUI): the
  Drive pad (hold a button or key; the window repeats a short move four times a second, so
  the droid stops when the window stops asking), speeds, volume, centre, stop, and a button
  for every sound. Sound names moved from the browser's storage to the droid service, so the
  web panel and the window share them; the web panel hands its old names over the first time
  it is opened. 79 core tests. Checked through accessibility with no droid connected: the
  window opens from the menu and shows the state. **Not checked: anything with the droid
  connected** — driving, sounds, naming — and how the window looks.
  Still to do: the macro list (step 2) and the timeline editor (step 3); until then the web
  panel has them.
- **0.9.2 — the Droid Controls window, second round**, after the user tried 0.9.1: it looked
  like a settings pane, was hard to get back to, and the drive keys did nothing. Now: one
  dark controller window with the drive pad always visible and Sounds / Macros beside it
  (⌘1, ⌘2); a Droid menu (⌘D) and a standard Window menu (⌘` cycles the app's windows, ⌘W
  closes); keys go through the window's own event path instead of an event monitor; the
  repeat timer also fires while a mouse button is held. Macros: the list with a summary of
  each, run, delete, and a text editor that says what is wrong while typing; the timeline
  editor is still the web one. **Checked with the real droid** (Dark Blue chip): Q held and
  let go turned the head and stopped it, C centred it, a sound button played its sound, a
  macro run from the list played its steps — each seen in the droid service's log. Not
  checked: driving the wheels (the droid stood on a desk), the mouse on the hold buttons,
  typing a macro into the editor, and how the window looks.
  The user opened it afterwards and confirmed: it looks and drives right.
- **0.9.3 — the timeline editor in the Droid Controls window** (step 3; the web controls are
  now all native). Its rules moved into the core (`droid/timeline.rs`, 10 tests: both text
  forms, what it saves is a valid macro with the same timing, "return", clashes, where a new
  block goes, snapping and limits); the window draws the three lanes, the blocks (drag to
  move, drag the right edge to stretch), an inspector for the selected block, zoom, and a
  line that sweeps across while the macro plays. 91 core tests in all. **Checked with the
  real droid**, through accessibility: four blocks added with the palette landed at 0 s,
  0.5 s, 1 s and 0 s; "Try it" played them in that order; Save stored
  `hl:500@0,snd:0:0@0,hr:500@500,hc@1000`; Clear then Edit brought the same four blocks
  back. Not checked: dragging and stretching with the mouse (the rules behind them are
  tested, the gesture is not), the inspector's controls, the sweeping line, and the look.
  The user tried it afterwards and confirmed: dragging and stretching blocks work.
- **2026-11-29 — the toolchain and the snapshots left the plugin folder.** A plugin install
  copies the whole folder, and with them inside the installed copy was 1.4 GB. The Rust
  toolchain is now in `~/.droid-depot/rust` (`droidctl` and `bin/check` look there, then for
  a `cargo` on `PATH`); the snapshots are in `~/Documents/GitHub/claude-droid-snapshots`.
  Where the documents in this folder say `tools/rust` or `snapshots/<version>/`, those are
  the new places.
- **2026-11-29 — a ready-built download.** `droidctl app dmg` makes
  `~/.droid-depot/dist/Droid-Ears-0.9.4.dmg` (14 MB): the app, a link to Applications, and a
  read-me for people who are not developers. Inspected by mounting it: the three items are
  there, the app is 0.9.4, Apple silicon, depends on nothing outside macOS, its signature is
  valid and its signing requirement is the same as the installed app's; the image's checksum
  verifies. Gatekeeper rejects it, as expected for an app that is not notarized — the
  read-me says how to allow it. **Not tried: opening it on another Mac**, so the first-open
  steps in the read-me are written from how macOS behaves, not from watching it.
- **2026-11-30 — open at login and an update check (0.9.5).** Two switches in the menu.
  The update rules are in the core (7 tests, 98 in all). **Checked on the installed app**,
  through accessibility: with a test feed naming 9.9.9 the automatic check ran 20 s after
  opening and the menu got the "is available" line; by hand, the four answers (newer, up to
  date, not a feed, nowhere to ask) each showed the right dialog; a real web address that
  has no feed gave "the address answered 404"; switching the automatic check off and on
  wrote `updates=off` / `on`; the login switch registered the app with macOS and took it
  off again (left off). **Not checked:** that macOS really opens the app after a login or
  restart, the "Download" button (it opens the browser), and a real feed on a real server —
  there is no place that offers releases yet, so `update_feed` is empty and the check asks
  nowhere until it is set.
- **2026-11-30 — pictures of every view, and a button for the plugin update.** Check V1
  draws 17 views without showing a window and compares them with `tests/pictures`
  (details in `docs/SWIFTUI-PLAN.md`, step 1); nine checks pass. The menu has *Update the
  Claude Code plugin…*. **Not checked:** pressing that button — it changes the installed
  plugin, which is the user's to do. Only its presence in the menu was confirmed.
- **2026-11-30 — a Settings window (0.9.6).** Step 2 of `docs/SWIFTUI-PLAN.md`, where what
  was checked and what was not is written down. The key, silence and sound submenus and the
  login and update entries left the waveform menu for it. 100 core tests, 21 pictures.
- **2026-11-30 — tidy-up, nothing changed for the user.** Step 3 of `docs/SWIFTUI-PLAN.md`:
  short bindings, one `Theme.swift` for fonts and colours, named states in the setup
  window. All 21 pictures identical before and after; nine checks pass.
- **2026-11-30 — dialogs inside their window (0.9.7).** Step 4 of `docs/SWIFTUI-PLAN.md`:
  seven dialogs are sheets on the window they were asked from, a sound is named in a line
  in the window. 22 pictures. Nine checks pass. **Fails: G1** (added to `bin/check` by
  someone else): the ready-built server that git holds carries a home folder path. The one
  rebuilt here does not; the check turns green once that file is committed.
- **2026-11-30 — history window (0.9.8).** Step 5 of `docs/SWIFTUI-PLAN.md`: search in the
  toolbar, days, empty views, a right-click menu with Copy, Paste again and Delete. The
  core can remove one history entry (102 tests). All ten checks pass (G1 too, since the
  rebuilt server was committed). **Not checked:** the right-click menu, the delete sheet
  and the Delete key were never pressed on the installed app; the plan says why.
- **2026-11-30 — timeline editor (0.9.9).** Step 6 of `docs/SWIFTUI-PLAN.md`: undo and
  redo (kept in the core, 104 tests), keys for the selected block, pinch to zoom, short
  labels on narrow blocks. All ten checks pass. **Not checked:** the keys and the pinch
  themselves; the Undo and Redo buttons were pressed on the installed app.
- **2026-11-30 — Droid Controls window (0.9.10).** Step 7 of `docs/SWIFTUI-PLAN.md`: the
  core tells the window about changes (no two-second timer while the service is the
  app's own), a "no droid" view with the one button that helps, a moving symbol while
  looking, keys 1 to 9 for sounds. 105 core tests, 24 pictures, all ten checks pass.
  **Not checked:** anything that needs a droid connected.
- **2026-11-30 — the recording box (0.9.11).** Step 8 of `docs/SWIFTUI-PLAN.md`: the box
  changes height smoothly, bars and countdown glide, system glass on macOS 26 and later,
  "reduce motion" honoured, and `Droid Ears box` to look at it. **Not seen on screen** —
  screen capture was refused. Nine checks pass. **D3 failed twice and was not run again:**
  the droid had been switched on, the check's test server connected to it mid-run and its
  requests reached the droid (sounds, head moves, volume set to 100). The check now skips
  when a droid connects during the run; that change was compared against the saved
  answers but not run against a server, because the droid was still on.
- **2026-11-30 — review before committing (0.9.12).** A second reader went through the
  changes of steps 3 to 8. Fixed: letting go of a drive key now always stops the droid
  (before, a key let go while ⌘ or ⌥ was down, or after the cursor moved into a text
  field, left it "held"), and a modifier going down ends any driving; command keys are
  taken only while the Droid window is in front; opening a macro with *Edit* starts a
  fresh undo history (Undo could bring the previous blocks back under the new name, and
  Save would have replaced the wrong macro); the window catches up after being minimised
  or hidden; after deleting a history entry nothing stays selected; the plugin update
  cannot be started twice. 105 core tests, 24 pictures identical. **Not checked:** the
  key fixes need real keys and a droid. **Known and left:** a right-click menu opened
  while a drive key is held still swallows the key-up; Space, or pressing the key again,
  stops the droid.
- **2026-12-01 — made ready to be public (0.9.13).** A look through every commit found no
  keys, addresses or recordings. Changed: an MIT licence; the droid service refuses
  requests that a web page from elsewhere makes a browser send (wrong `Host`, a foreign
  `Origin`, or `Sec-Fetch-Site` saying so) — tried on a running server: curl 200, the
  three foreign kinds 403; the fingerprint of the builder's signing certificate is no
  longer in the repo; the README says the project is not Anthropic's either. 106 core
  tests, all ten checks pass. The history was replaced by one commit, because the first
  one held a built server with the builder's home folder path in it.
- **2026-12-01 — install without a terminal (0.9.14).** The app carries the plugin
  (`Contents/Resources/plugin`: manifest, hooks, skill, `droidctl`, the built server, the
  panel), and the setup window has a seventh step, *Claude Code and a droid — optional*,
  whose button adds it to Claude Code. No droid and no Claude Code are needed for
  dictation; that step is skipped then. `claude` is now also looked for in the folders of
  Node version managers: on the Mac this was built on, a fresh login shell did not have it
  on its path, and the step (and the older *Update the plugin…*) said it was missing.
  **Checked:** the two `claude plugin` commands against the folder inside the installed
  app, in a throwaway Claude Code profile — added, installed, "read from" the app; the
  step on the installed app found Claude Code and the plugin; the 0.9.14 disk image
  mounts, holds the app, the note and the plugin, and its signature is valid. All ten
  checks pass, 25 pictures. **Not checked:** the button itself (pressing it would have
  changed the builder's own Claude Code setup), a Mac without Claude Code, and a first
  install on another Mac. The paths in the app's main program are the speech library's
  build machine's (`/Users/runner`), not the builder's.
- **2026-12-01 — the Mac reacts itself (0.9.15).** A reaction that reaches no droid becomes
  a sound from the Mac, and a small droid looks out of the top of the screen for it. The
  core decides (`MacSounds` in `hooks.rs`: which reactions, sound only when no droid took
  it, the droid on screen either way); the hook writes one line per reaction into
  `mac-sounds.queue`, and the app, which looks ten times a second, does it. No droid
  service and no Bluetooth are involved. The sounds are made in `MacReactions.swift` from
  sine tones that glide; the droid on screen is the one of the app's icon. Default: only
  "finished" and "needs you". Settings › Droid has the section *On this Mac*. 109 core
  tests, 29 pictures. **Checked:** through the real hook on the installed app — a reaction
  not chosen wrote nothing; "done" and "question" were taken by the app within a second
  (sound and droid); with the sound switched off only the droid. **Not checked:** how the
  sounds sound and how the droid looks on screen (nobody but the user can), a screen
  without a notch, and the case with a droid connected.
- **2026-12-01 — answering Claude at the top of the screen (0.9.16).** Two hooks that
  wait: `PreToolUse` for `AskUserQuestion` and `PermissionRequest`, both `droidctl ask …`.
  The hook writes the ask into `~/.droid-depot/asks`, the app shows it where the small
  droid looks out, and what is picked goes back as the hook's answer (`updatedInput` with
  `answers`; `decision.behavior` allow or deny) — as Claude Code's hooks documentation
  describes it. Files, not the network. No time limit; a button sends an ask to the
  terminal; several asks queue. Only while another app is in front (`mac_ask`: on, off,
  or `always`). A spoken answer is recorded with the ears, shown, and sent on a second
  press. Rules and formats are in the core (`asks.rs`), 114 tests. **Checked** on the
  installed app with hook input fed by hand: switched off, the hook answers in 0.01 s
  with nothing; a two-part question (one choice, then several) came back as
  `{"Which framework?": "React", "Which checks?": "Lint, Tests"}` with the questions
  kept; three asks queued and were worked off in order; Allow printed the allow
  decision; "Answer in the terminal" printed nothing; a stopped hook took its ask off
  the screen. The clicks on the first three were the user's own, on the real panel.
  **Not checked:** a real question from a real Claude session — that Claude Code takes
  the answer, how a spoken (free-text) answer is received, and what the terminal shows
  while the ask waits; the spoken answer itself; Deny; the case with Claude's window in
  front (the front app during the tests was never one of those).
- **2026-12-01 — out of the real notch, on the right screen (0.9.16).** Asked for after
  the first try: the question panel just appeared, and on a Mac with three screens it
  appeared on the external one in use. Now it grows out of the notch (from the notch's
  own width and height, with a spring) and goes back into it, and it is shown on the
  built-in screen — `mac_screen`: `notch` (default), `active`, `all`; one panel per
  screen. **Checked:** with three screens connected the panel sat centred at the top of
  the built-in one. **Not checked:** how the movement looks, `active` and `all`, and a
  Mac with the lid closed.
- **2026-12-01 — the notch really grows, and a Notifications tab (0.9.17).** The first
  animation did not move at all: growing a SwiftUI view inside a full-size window that
  never has the keyboard does nothing. Now the window itself grows out of the notch and
  goes back into it (`NotchWindow.swift`), and what it shows stays put and is uncovered.
  **Measured**, sampling the window's size every 30 ms: 227×48 → 330×84 over a quarter of
  a second on opening, 318×80 → 181×32 (the notch) on closing. Settings has a fifth tab,
  *Notifications*, also reachable as *Notifications…* in the waveform menu: what the Mac
  does, which reactions, which screen, and the sound — set (`mac_sound_set`: beeps,
  system, files from `~/.droid-depot/sounds`), volume (`mac_volume`) and output
  (`mac_output`). **Checked** on the installed app: the choices are saved; with "every
  screen" three panels appeared on three screens; no sound failed to be made. **Not
  checked:** how any of it sounds or looks, a file of the user's own, and an output other
  than the Mac's speakers.
- **2026-12-01 — Claude Code wherever it is, and every profile (0.9.18).** The app only
  knew the default profile, and nothing in Settings said whether Claude Code had been
  found. Now Settings › General › Claude Code shows the program (with *Choose…* for one
  the app cannot find) and every profile with *Connect* or "plugin connected"; profiles
  beside `~/.claude` are found by themselves, others are added as folders. The setup
  window's step lists the profiles and adds the plugin to all that lack it. The old
  "Update the plugin…" button is gone: the plugin inside the app is updated with the app.
  **Checked** on the installed app: the program and three profiles were found, one with
  the plugin and two without; *Connect* on a throwaway profile folder added the plugin
  there (confirmed by `claude plugin list` for that folder), and the three real profiles
  were left as they were. **Not checked:** *Choose…* and *Add a folder…* (file dialogs),
  the setup window's step with several profiles, and a Mac where the program is not found.
- **2026-12-01 — a real Claude Code session, and a log of every ask.** Reported: a
  question showed only the small droid, without its choices. Found: the sessions that
  asked had been opened before the plugin got the two waiting hooks; hooks are read when
  a session starts (or on `/reload-plugins`), so those sessions still ran the old set.
  Every ask now leaves a line in `~/.droid-depot/asks.log` with how it ended (switched
  off, app not running, left to the terminal, answered…), and the app logs which app was
  in front when it left one to the terminal. **Checked with real Claude Code**
  (`claude -p`, the personal profile, another app in front): a Write that needed a
  permission appeared at the notch, *Allow* was pressed there, Claude Code took it and
  wrote the file; `asks.log` said "allowed in Droid Ears". **Still not checked:** a real
  question — the non-interactive mode has no question tool, and an interactive session
  stops at "do you trust this folder?", which was not accepted for the user.
- **2026-12-01 — translate before pasting (0.9.19).** `ears_translate` (off, es-en, en-es),
  with the Mac's own translator; no model is downloaded by the app. In the core the final
  text waits for the translation (116 tests). **Found the hard way:** the same call
  worked in every small test program and answered "Unable to Translate" in the app. The
  cause is the system kit a program is marked with: the package build writes "14.0" (the
  oldest macOS it runs on), and the translator serves only programs marked 26.4 or newer.
  Shown by changing nothing but that mark on one file: 14, 15 and 26.0 refused; 26.4 and
  27 served. So translating lives in a helper, `ears-translate`, which `droidctl` marks
  with the kit it was built with; the app keeps its mark. **Checked** through the
  installed app (`translate` verb, which goes the same way a dictation does): Spanish to
  English in 0.7 to 1.1 s, English left as it is, "ok" left as it is, English to Spanish;
  the setting is saved and taken up by the running app. **Not checked:** a spoken
  dictation from start to paste (nobody could speak into the microphone), a Mac that has
  not downloaded the languages, macOS older than 26.4, and a Mac built with another kit.
- **2026-12-01 — a real question, and "always" (0.9.20).** A new session, started only to
  ask one question, showed what the earlier reports were about. Its question did go
  through the new hook; `asks.log`: "question: left to the terminal", and the app:
  "left to the terminal — com.anthropic.claudefordesktop is in front". So the hook works
  in a real session of the desktop app, and the rule "only while another app is in
  front" kept the question away: this user keeps Claude's window in front on one of
  three screens. Notifications now has a choice of three: always, only while another app
  is in front, never (`mac_ask`: always, on, off). Also seen: `PermissionRequest` fires
  for `AskUserQuestion` after the question hook hands it back, and is passed on as
  planned ("nothing to show for the tool AskUserQuestion"). **Still to be seen:** a
  question answered at the notch by Claude Code — the next real question with "always".
- **2026-12-01 — confirmed, and two things seen in use (0.9.20).** The user answered a real
  question at the notch: with "always" it works end to end. Two reports from using it:
  while an answer is spoken into the question panel, nothing showed that the microphone
  was listening (the live words went to the box at the bottom of another screen) — the
  panel now shows the level bars and the words as they are understood; and while a
  dictation is being translated the box stood still with the original text — it now says
  "Translating into English…" with a spinner. **Checked:** the pictures of both states.
  **Not checked:** either of them live; both need a voice.
- **2026-12-02 — which session is asking (0.9.21).** Questions and notices at the notch now
  say which Claude Code session they come from: its title, folder, branch, model and
  profile, read by the hook from what Claude Code gives it and from the session's own record
  (`session.rs`), and the pull request of the branch, which the app asks `gh` for (once per
  branch every ten minutes, never for main). The queue between hook and app is now JSON
  lines, read in the core. **Found on the way:** the end of a session's record can be a
  single large picture, so the hook reads further back when the newest 256 KB name no
  model. **Checked:** the real hook program against this session's own record: title, folder,
  branch and model in 0.03 s; the profile for a `CLAUDE_CONFIG_DIR` session; 121 core tests.
  **Not checked:** the pull request lookup (this branch has none), and how the line looks
  with long names on a real screen.
- **2026-12-02 — renamed from droid-depot to claude-droid (0.10.0).** The plugin and its
  marketplace are `claude-droid@claude-droid`, the data folder is `~/.claude-droid`, the
  app's identity `local.claude-droid.ears`. The Disney toy keeps its name, "Droid Depot
  droid". The old data folder is moved the first time anything asks (`settings::data_home`,
  used by the core, `r2`, the app and `droidctl`), with a link left at the old path; the
  app swaps an installed `droid-depot` plugin for the new one (*Update* in Settings, the
  setup window's step), removing the old one first so that hooks do not run twice. The
  notes above this entry keep the old names: they describe what was true at the time.
- **2026-12-02 — other computers: Droid Link (0.11.0).** Questions, permissions and notices
  from computers running Claude, answered on the main Mac. Built after `docs/NETWORK-PLAN.md`,
  changed so that a small app, Droid Link, forwards for the hooks instead of the hooks
  connecting themselves. Details and what was checked: the plan's "As built".

- **2026-12-02 — web control panel removed (0.11.1).** The page at
  `http://127.0.0.1:8377/` (`panel/panel.html`) and the mock server for it are gone, with
  the menu item that opened it; the app's Droid Controls window does everything the page
  did. The HTTP API stays as it was, `/sound/names` included; `/` now answers 404. The
  saved Swift answers (check D3) never covered `/`, so that check is unchanged.
- **2026-12-02 — questions and permissions in the terminal too (0.12.0).** While a hook
  waits, Claude Code shows nothing in the terminal, and no hook setting changes that. So:
  a question at the notch now goes to the terminal by itself after a while (`ask_handover`,
  default 60 s; picking or speaking an answer starts it again). Permissions can be in both
  places at once through a Claude Code channel (research preview): the plugin declares an
  MCP server, `droidctl channel` (`r2 channel`), with permission relay; a session started
  with `--dangerously-load-development-channels plugin:claude-droid@claude-droid` sends each
  permission request to it while its own dialog stays open, and the first answer counts. The
  permission hook then only leaves what it knows (session, detail) for the channel. Nothing
  tells the channel about an answer in the terminal, so the hooks that follow (tool ran,
  failed, new prompt, turn ended) take the relayed ask away (`droid_core::relay`).
  **Checked:** the channel against a scripted MCP client (handshake, a verdict back, a
  withdrawn ask, an ask no app took), the hand-over at 3 s, the core tests. **Not checked:**
  a real Claude Code session started with the channel.
- **2026-12-02 — the first answer wins, in iTerm2 (0.12.0).** A hook that holds a question
  leaves the terminal empty, so for a session in iTerm2 the hook no longer holds it: the ask
  is posted (`typed-CLAUDE-…`, kept alive by the Claude Code process) and the terminal shows
  it at once. An answer at the notch is typed into that session through iTerm2's AppleScript,
  found by the session's terminal device (`typing.rs`: the option's number, the text row for
  own words, Enter on Submit for several questions; 1 or Esc for a permission). An answer in
  the terminal takes it from the notch: the hooks that follow, and — since a cancel runs no
  hook — the session's record, which gets the tool call's result (`asks::sweep`, also
  checked before typing). Several-choice questions and other terminals keep the held way
  with the hand-over; questions of the Claude desktop app are left to the app.
  **Checked:** in iTerm2 by the user — shown in both places, a notch answer typed in;
  a cancel in the terminal left the question at the notch, which `sweep` now handles
  (unit-tested). **Not checked live:** the sweep, Droid Link typing on another Mac.
- **2026-12-02 — a game controller drives the droid.** A Controller tab in Droid Controls
  (⌘3) lists the connected controllers (Apple's GameController framework: one path for
  PlayStation, Xbox, Switch Pro and MFi) and drives with the chosen one, remembered as
  `droid_controller`; an absent one means none, never another. `DroidGamepad.swift` reads
  it ten times a second and uses the drive pad's calls: `drive` repeated while the stick is
  pushed, with the wheel speeds from the stick (both forward or back with a difference
  between the wheels for a curve, a spin past the side), `halt` for STOP, the controller
  gone or deselected, or the stick let go. After STOP nothing moves until both sticks are
  centred. The sliders' speeds are put back when the controller stops. Wheels and head move
  one at a time (the core has one motion), so the right stick waits while the left drives.
  Background controller events are on: it works with another app in front, while the
  window is open. The user then tried the standard buttons with a real controller and
  confirmed: driving, head, STOP, release, disconnect and None all work.
  Then, on the user's request, **every control can be given its job**: a list of all the
  controller's sticks, buttons, triggers and D-pad directions (by the controller's own names),
  each with a picker — sticks drive, turn the head or nothing; buttons STOP, center, volume,
  sounds 1 to 9 or nothing — saved as `droid_controller_map` (`ls=drive,b=stop,…`). Giving
  a stick the other stick's job swaps them; taking away the last STOP is refused (a file
  without one gets STOP on the right face button). A line lights up while its control is
  pressed.
  The user found the list hard to read, so the tab now **draws a controller** (body, grips,
  every control where a real one has it, in the controller's own SF Symbols; pressed
  controls light up, the sticks' jobs written under them; a click opens the control's job
  list) and lists the **jobs**, each with its controls as chips (× takes it away) and
  **Set**: the next button pressed — or stick pushed, for drive and head — gets the job.
  While Set waits (10 s at most) the controller does nothing else and nothing moves; after
  it, nothing moves until the sticks are back in the middle. Pointing at a job lights its
  controls in the drawing. **Checked:** build, all checks, pictures (drawing, a held
  trigger, a pointed job, waiting for a button). **Not checked with a real controller:**
  Set, the drawing's clicks and pop-up lists, the symbols macOS gives each controller,
  triggers and stick clicks as buttons, and the swap.
- **2026-12-03 — a Sessions window.** Menu › Claude sessions… (⌘J): the Claude Code sessions
  running on this Mac, and in a section of their own those of paired computers. The list
  comes from Claude Code's own records (`~/.claude*/sessions/PID.json`: id, folder, name,
  idle or busy) and `ps` (terminal device, which terminal); the last 5 messages of the
  picked one from its record (`core/droid-core/src/sessions.rs`), each cut to 12 lines with
  "Show all"; looked at again every 3 s while the window is open. **A message can be sent
  only to a session in an iTerm2 tab on this Mac that is idle and waits for no answer**:
  typed by AppleScript into its tty, then Return (approved by the user as a second case of
  typing plus Enter; R5 still passes, the Swift side presses nothing). Busy is refused
  because Return in an open permission dialog would be an answer. The Claude app, other
  terminals and other computers are view only, and say so. The mic button dictates into the
  message field with the ears' own recording; Send stays the user's. Other computers: Droid
  Link now tells the paired Mac its sessions every 20 s, and every 4 s with the last
  messages while that Mac's window is open (three new wire messages; an older receiver or
  Link ignores them); kept in `sessions-remote/`, stale after 75 s. `droidctl sessions [ID]`
  prints the same list and messages.
  Then, on the user's word ("the same way as the notch's answers"), **a message goes
  through the plugin's channel where the session has one**: the app leaves it in
  `asks/say/`, that session's `r2 channel` hands it to Claude Code as a channel message.
  Nothing is typed, it works in any terminal and while Claude works, and the record shows
  it as the user's. Claude Code takes channel messages only in a session started with the
  channel flag (tried: a session without it drops the message silently), and the Claude
  app starts its sessions without it, so **Claude-app sessions stay view only**. Without
  the flag an iTerm2 session is typed into as before. A click on a computer's name in the
  list no longer jumps to the first session. **Checked:** core tests (list, record reading, send
  guards, report over a real paired connection in the forwarder test), full `bin/check`,
  four pictures, `droidctl sessions` against the sessions really running; the channel
  with a real Claude Code session in a hidden terminal (taken within a second, answered,
  shown in the record). **Not checked:** typing into a real iTerm2 tab from the window
  (the user tries it), and the reports between two real Macs (the other Mac needs the new
  Droid Link).
- **2026-12-03 — saved prompts.** Messages used again and again, each under a name, kept
  in `~/.claude-droid/prompts.json` (`core/droid-core/src/prompts.rs`: names told apart
  without capitals, written beside the file and moved over it). **In the Sessions window**
  a row over the message field shows them: a click puts the text into the message (after
  what is written there, on its own line) — asked, and the user chose "fill the field, I
  press Send", so nothing reaches a session by a slip. A view-only session takes no prompt
  either: the names are greyed and the line under them says why. The **Prompts** menu at
  the row's end adds one, saves the message as one, and edits or deletes each (also by
  right-click on a name); the editor is a sheet with name, text, Delete; a refused save
  (no name, no text, a name taken) says why and keeps the sheet open. **In the listening
  box** (asked what "a button where the words appear live" should do; the user chose
  "paste the prompt, drop the words"): with saved prompts there is a **Quick prompt** menu;
  picking one ends the recording, throws away what was said and pastes the prompt where
  the words would have gone — or hands it to whoever captures them (the Sessions window's
  dictation). New in the machine: `instead`; not in the voice history, on the clipboard,
  Return never pressed. The box lets clicks through as before when no prompt is saved;
  with prompts it now takes clicks. **Checked:** core tests (store: 5, machine: 2), full
  `bin/check`, seven pictures (four changed, three new sessions ones, one new box).
  **Not checked:** every click in the real windows — the sheet, the menus, delete, and
  above all the Quick prompt menu in the box, which is a panel that never becomes key
  (does its menu open, does the paste land in the app in front). The user tries these.
- **2026-12-03 — a message for a session on another computer.** The Sessions window can
  now send to a session of a paired computer, when that session has the plugin's channel.
  The other computer (Droid Link) is the one that opens connections, so the message waits
  here (`sessions-remote/say/`) until it next tells of its sessions — every 4 s while the
  window is open — and is handed over on that connection: `Watching` now says how many
  follow, `Say` carries one, `Said` answers what became of it. There it goes to that
  session's channel (`sessions::deliver`) and **only** to a channel: nothing is ever typed
  on another computer, so a session without the channel stays view only and says so. The
  window waits 15 s for the answer and then says it was not taken (and takes the message
  back, so it is not delivered late); a message whose answer got lost is not said twice.
  An older Droid Link (0.13) ignores the new messages: sending to it ends in "did not say
  it took it"; an older receiver hands nothing over. Saved prompts work there as here.
  This means the Mac that answers can now put a message into a session of the computer
  that pairs with it — the same trust as answering its permissions, and worth a switch in
  Droid Link if that should ever be too much. **Checked:** core tests (the outbox, the
  give-up, channel only; the whole way over a real paired connection in the forwarder
  test, the message taken by the session's channel on the other side), full `bin/check`,
  pictures (a session of another computer that takes a message; the view-only one's new
  words). **Not checked:** two real Macs — the other one needs a Droid Link built from
  this source — and a real Claude Code session taking it there.
- **2026-12-03 — Droid Link can refuse messages.** Its window has a switch, **Take
  messages from that Mac** (setting `link_messages`, on unless switched off). Off: a
  message from the paired Mac's Sessions window is refused on this computer before any
  session sees it, and that Mac is told why ("switched off in Droid Link on NAME");
  looking at the sessions goes on as before. Read at each message, so it holds at once.
  **Checked:** the forwarder test over a real paired connection (refused with the reason,
  no channel got it), full `bin/check`, the window's picture. **Not checked:** the switch
  clicked in the real Droid Link window (Droid Link on this Mac was not reinstalled).
