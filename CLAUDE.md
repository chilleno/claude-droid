# claude-droid — working notes for Claude sessions

Architecture and everyday use: README.md and docs/REFERENCE.md. This file is how to work here.

## Parts
- **Droid Ears** — Mac app (`src/`, Swift) on a Rust core (`core/`, UniFFI). Notch, dictation, sessions window, Home.
- **Droid Link** — app for the user's other computers; forwards questions/sessions to the Mac they answer at.
- **Droid Eyes** — iPhone app (`src/eyes/ios`); `eyes-mac` is a pretend phone for tests.
- **Plugins** — `claude-droid` (repo root, the droid) and `plugins/claude-relay` (questions, permissions, notices to the app).
- Rust crates in `core/`: relay-core (asks, sessions, starting, typing, home, terminal, lenses, reminders, reports, overview, owed, attention), relay-cli / claude-relay, phone-link, phone-kit, phone-push, ears-core, ears-app, relay-kit, relay-net, droid-server, claude-phones.

## Build and test
Rust lives outside the repo; run cargo like this (heavy commands always under `nice -n 10`):
```
cd core && RUSTUP_HOME=~/.claude-droid/rust/rustup CARGO_HOME=~/.claude-droid/rust/cargo \
  CARGO_TARGET_DIR=~/.claude-droid/build-core nice -n 10 ~/.claude-droid/rust/cargo/bin/cargo test -p <crate>
```
- `bin/build app install` — build + install Droid Ears. Needs the Bash sandbox off (it writes ~/Applications).
- `bin/earsctl start|open|stop` — run the installed app (`stop` waits for exit).
- `bin/build link install|dmg`, `bin/build app dmg` (notarized), `bin/build prebuild` (release only), `bin/build eyes build|open|ios`.
- `bin/check` — the full gate (PASS/FAIL/SKIP per check). Run it before reporting done. `--keep-pictures` accepts new UI pictures (V1) after someone looked at them in ~/.claude-droid/pictures.
- Iterate with `cargo test -p <crate>`; finish with `bin/check`. Say which one produced the result.
- Some tests are timing-sensitive and have flaked once: the e2e step about a subagent session shown working; relay-net `forwarder::tests::a_question_left_by_a_hook_is_answered_on_the_other_mac`.

### iPhone dev build (on a real device)
Device id: `xcrun devicectl list devices`. Team id: the user's Apple developer team (ask; never write it into the repo).
Push notifications are not set up yet, so build with the empty entitlements in `src/eyes/ios/no-push.entitlements`:
```
cd src/eyes/ios && nice -n 10 xcodebuild -project DroidEyes.xcodeproj -scheme "Droid Eyes" -configuration Release \
  -destination 'id=<device-id>' -derivedDataPath ~/.claude-droid/build-eyes-ios-device -allowProvisioningUpdates \
  DEVELOPMENT_TEAM=<team-id> CODE_SIGN_ENTITLEMENTS="$PWD/no-push.entitlements" build
xcrun devicectl device install app --device <device-id> <path to Droid Eyes.app>
xcrun devicectl device process launch --terminate-existing --device <device-id> local.claude-droid.eyes
```

## Commits
- `bin/guard` is the pre-commit hook. It rejects e-mail-like strings, real home paths (only `/Users/me|you|USER|user|NAME|name|Shared|runner` pass) and private-key markers. In tests build paths from variables, e.g. `PROFILE="$T/home"/.claude-work`. Private words go in `.guard-private` (ignored).
- Check pictures and binaries before committing. Never commit recordings, logs or `debug-*.json`.
- Commit messages: a plain-English title saying what the user gets, no AI attribution.

## Releases
1. Bump version, commit "Version X.Y.Z"; the user pushes.
2. `bin/build prebuild`, `bin/build app dmg`, `bin/build link dmg` (dmgs land in ~/.claude-droid/dist).
3. Notes file outside the repo, then (with the user's OK) `gh release create vX.Y.Z --repo chilleno/claude-droid --target <sha> --title vX.Y.Z --notes-file <notes> <dmgs>`.

## Lessons (don't relearn them)
- **Claude session variables leak.** `open` and AppleScript pass the caller's environment to the app. A Claude session sets `CLAUDE_CODE_CHILD_SESSION=1` (and others), which turns off transcripts for anything started under it. So: launch apps with `open_clean` (bin/lib.sh, `env -i`), Droid Ears calls `scrub_own_environment()` at start, and `bin/check` / the e2e unset them. The name lists `SESSION_PREFIXES`/`SESSION_NAMES` in bin/lib.sh must match the Rust consts (a test checks).
- **App sessions don't take channel messages** (Claude desktop app runs without `--channels`); Home reaches them with Claude Code's SendMessage. Remote sessions go through Droid Link (`Session.takes`).
- **A session started with no transcript shows an empty chat**; the phone says "keeps no record" for those.
- **Pasted text** typed into a pty arrives wrapped in `<pasted_content>`; chat views must unwrap it.
- **New sessions**: start with `CLAUDE_CONFIG_DIR` of the profile that trusts the folder, or they hang on the trust question.
- **Idle budget**: Droid Ears idles at ~1.6% CPU / ~37 MB. Anything polling per second (ps, transcription, file reads) is a bug; cache and forget ended processes.

## Home
- Home is the main session, run by Droid Ears in its own pty (`terminal.rs`); input on `~/.claude-droid/home-terminal.sock`, starts on `home-start.sock`; resumes with `claude --resume <id>` from `home-conversation.json`.
- Its folder `~/.claude-droid/home` holds tasks.md, notes.md, reminders.json; its guide lives between markers in that folder's CLAUDE.md.
- `claude-relay` commands: sessions, say, request, request-report, report, projects, start, remind, reminders, forget, snooze, status [--all] [--json].
- Open work: `docs/HOME-PLAN.md` (checklist; keep it updated as items land).
