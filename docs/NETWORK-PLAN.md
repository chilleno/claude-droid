# Plan: Claude's questions and notices from other computers on the home network

Status: **built in 0.11.0** (see "As built" at the end). Written 2026-12-02 against
version 0.10.0; the plan was then changed so that the computers running Claude get a small
app of their own, Droid Link, instead of connecting from the hooks.

## Goal

Several computers at home run Claude Code. Their notices (sound, the small droid at the
notch) and their questions and permissions should arrive on one chosen Mac running Droid
Ears, and be answered there. The same path should later serve room devices and reaching
Claude from outside home.

## What today's code means for it

- `r2 ask` (`core/r2/src/switches.rs`) checks that Droid Ears runs (`ears.pid`), writes the
  ask into `~/.claude-droid/asks`, waits 2 s for `.seen`, then waits for the reply without a
  limit. The app decides an ask is over with `kill(pid)` on the hook's process: meaningless
  for a hook on another computer.
- The pull request lookup uses the session's folder, which does not exist on the receiving Mac.
- Reactions are kept only while fresh (5 s, compared with the sender's clock): clocks differ
  between computers.
- No crypto or TLS crate is in `core/Cargo.lock`. The core already runs a tokio runtime inside
  the app. The droid HTTP API listens on loopback only.
- `droid-core` brings in Bluetooth, which needs libdbus on Linux; `bin/prebuilt/r2` is Apple
  silicon only.

## 1. Architecture — recommended: an encrypted TCP listener in the core

| Option | For | Against |
|---|---|---|
| HTTP listener in the app; the hook posts and waits | Simple | Needs encryption added anyway; tempts reuse of the droid API |
| A relay process or server | Works from outside home later | One more thing to run; it sees everything |
| **Encrypted TCP listener in the core, announced with Bonjour; the hook connects from Rust** | An open connection is the "still waiting" signal; the same messages can later run over any transport | Bonjour announcing in Swift |

- The receiver runs in `droid-core` on the app's tokio runtime, on its own port (8378), only
  when switched on. Swift only announces `_droidears._tcp` (`DNSServiceRegister`).
- A remote ask is written into the same asks folder with `remote` and `computer` added, so
  the notch panel is reused as it is.
- The ask lives as long as its connection: when the hook goes, the socket closes, the
  receiver forgets the ask, and the app drops asks whose file is gone (instead of `kill(pid)`).
- Messages: length-prefixed JSON, at most 64 KB — `Hello`, `Ask`, `Seen`, `Reply`, `Cancel`,
  `React`, `Ping`.
- Later the same framing can run over Tailscale/WireGuard or a relay (outside home); room
  devices become one more kind of paired peer.

## 2. Security — why it matters, and how

An *Allow* runs commands on the sending computer, so whoever can forge a reply can run code
there.

- **Crypto:** add `snow` (Noise protocol, pure Rust: X25519, ChaChaPoly, BLAKE2s), no C
  toolchain needed on macOS or Linux.
- **Pairing:** the receiver shows a 6-digit code (2 minutes, one try). The sender runs
  `Noise_XXpsk3` with psk = BLAKE2s("droid-pair" ‖ code). A listener cannot guess offline; an
  active attacker gets one online guess in a million, then the code is burned. Both sides keep
  the other's public key and name in `~/.claude-droid/peers` (0600); the private key in
  `~/.claude-droid/net.key` (0600).
- **Every later connection:** `Noise_IK` with the pinned keys; unknown keys are dropped;
  nonces stop replays; a reply counts only on the connection that carried that ask.
- **Not done:** a shared token over plain HTTP; self-signed TLS without checking; the droid API
  on the network; UPnP; accepting any computer that shows up; typing from afar (only
  Allow / Deny / Answers / Terminal go back; the never-press-Return rule stays).

## 3. What people see

- **Receiving Mac, Settings > "Other computers":** a switch "Receive from other computers"
  (off by default); the paired computers, each with "sounds & notices" and "questions &
  permissions" ticks and Remove; "Add a computer…" shows the code and the command to run on
  the other computer: `droidctl remote pair mac-b.local CODE`.
- **Setup window:** an optional step after the Claude Code step, with the same switch and
  the add flow.
- **Sending computer with only the plugin (Mac or Linux):** `droidctl remote pair HOST CODE`,
  `droidctl remote list | on NAME | off NAME | forget NAME`, `droidctl config remote_send on|off`,
  `droidctl config remote_name NAME`.
- **Sending Mac with Droid Ears too:** the same section lists receivers found on the network
  and has a field for the code.

## 4. Fallback rules (in `r2 ask`)

1. `mac_ask=off` → the terminal asks.
2. Droid Ears runs on this computer → today's path. If it leaves the ask to the terminal
   (you are at this computer), stop there.
3. Else the paired receivers that are switched on: connect within 800 ms; `Seen` within 2 s
   in all, else the terminal asks (the reason goes into `asks.log`).
4. After `Seen` no limit, but a `Ping` every 10 s: a receiver that sleeps or goes away → the
   terminal asks.
5. Several receivers: one chosen by default; as an option "all", first answer wins and the
   others get `Cancel`.
6. Notices are sent and forgotten (1 s at most), stamped with the receiver's clock on arrival.
7. `SessionInfo` gains `computer`, shown first ("mini · shop · main · Opus 5.5"); no pull
   request lookup for remote asks.

## 5. Where the work goes

The core holds everything that can be tested; the app only announces and shows.

- **Core:** a new `remote/` module — `wire.rs` (framing, messages), `noise.rs` (`snow`),
  `pairing.rs` (code, psk, peers file), `receiver.rs` (tokio listener writing into the asks
  folder and the notice queue), `sender.rs` (blocking client for `r2`). `asks.rs`: `remote`,
  `computer`, `exists(id)`. `session.rs`: `computer`. `hooks.rs`: freshness by arrival time
  for remote notices. `settings.rs`: `remote_receive`, `remote_send`. `ffi.rs`: start/stop,
  pairing, peers. `Cargo.toml`: `snow`.
- **r2:** the remote branch in `ask` and `tell_the_mac`; a `remote` command; `r2 receive`, a
  receiver without the app, for tests; Bluetooth behind a cargo feature so that Linux builds
  without dbus (optional).
- **App:** `Remote.swift` (Bonjour, peers); Settings section; setup step; `Asks.swift`
  (liveness by file, no PR lookup for remote asks, the computer's name); `MacReactions.swift`
  (the computer's name); `Info.plist` (`NSLocalNetworkUsageDescription`, `NSBonjourServices`).
- **Other:** `bin/droidctl` (`remote`, help), `docs/REFERENCE.md`, `README.md`.

## 6. Tests

- **Rust:** frames round-trip, oversize and garbage refused; pairing with the right code,
  refused with a wrong one, code burned after one try, expiry; an unknown key refused; a
  replay refused; a reply for another ask ignored; the receiver writes the ask and forgets it
  when the connection closes; the session line with the computer.
- **End to end on one Mac** (`core/r2/tests/remote.rs`, and in `bin/check`): two
  `DROID_HOME`s, `r2 receive` on 127.0.0.1, `r2 remote pair`, two `r2 ask permission`
  processes; the test answers Allow to one and Terminal to the other and checks what they
  print; a killed hook's ask disappears; a stopped receiver → the hook gives up within ~2 s.
- **Only with two real Macs:** Bonjour, the Local Network privacy prompts (macOS 15 and
  later, which name Terminal or Claude for the hook), the firewall prompt, sleep and wake,
  Wi-Fi client isolation, `.local` names, the notch end to end.

## 7. Order, size, risks, open questions

1. wire, Noise and pairing in the core, with tests — L
2. receiver — M
3. sender in `r2`, commands, end-to-end test — M
4. FFI — S
5. Settings, Bonjour, asks changes in the app — M
6. setup step — S
7. Linux build without Bluetooth — M (only if Linux is wanted)
8. docs — S

**Risks:** the Local Network privacy prompt could block the hook without a word (test on two
Macs early); firewall prompts for an app not registered with Apple; a sleeping receiver
sends everything back to the terminal; a new dependency; libdbus on Linux.

**Open questions:**
- Should remote asks show even while a Claude window is in front on the receiving Mac?
- One chosen receiver, or several with the first answer winning?
- Is Linux needed now?
- Keys in a 0600 file (same on Linux) or in the Keychain?
- When the sending Mac runs Droid Ears too, should it also notify there?

## As built (0.11.0)

The plan changed in one place: **the hooks do not connect to the network.** They hand
questions and notices to "the app on this computer" through the local folder exactly as
before; on a computer without Droid Ears that app is **Droid Link**, which forwards them
(`remote/forwarder.rs`). So all networking lives in one app, which macOS asks once for the
Local Network permission under its own name.

- **Droid Link** is the same program as Droid Ears, bundled as `Droid Link.app`
  (`local.claude-droid.link`, menu bar only, no microphone or Bluetooth texts):
  `droidctl link install` / `droidctl link dmg`. Its window: status, pairing with a Mac found
  through Bonjour (`_claudedroid._tcp`) or typed, Claude Code profiles with Connect, open at
  login. It refuses to run beside Droid Ears on the same computer.
- **Droid Ears**: *Notifications › Other computers* — receive on/off (`remote_receive`),
  *Show a code*, the paired computers with notices/questions ticks and Forget. It announces
  itself on the network while receiving. Questions from another computer always show, are
  labelled with its name, and last while their connection does.
- **Core**: `remote/` — `wire`, `keys` (net.key, peers.json, pairing code), `channel` (Noise
  XXpsk3 for pairing, IK for talking), `receiver`, `sender`, `forwarder`. 15 tests, among
  them a full round trip from a hook's folder to the receiving Mac and back.
- **Answers to the open questions** (the user's): remote questions show even with Claude's
  window in front; one chosen Mac; Macs only for now; keys in 0600 files.
- **Checked** on one Mac with both apps (Droid Link with its own data folder): found the Mac
  by Bonjour, paired with a code typed into its window, a permission from the "other
  computer" appeared at the notch labelled with its name, *Allow* reached its hook (which
  printed the decision), a notice played. **Not checked:** two real Macs — the Local Network
  prompt, sleep and wake, Wi-Fi isolation.

