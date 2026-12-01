# Spike C — the droid's Bluetooth link from Rust

Step 2 of [REBUILD-META-PLAN.md](REBUILD-META-PLAN.md). Run 2026-11-28 with the real droid
(R-series, personality chip 13).

**Question:** can Rust hold the droid's Bluetooth link under an app's own permission?

**Answer:** yes. All four pass marks were met, the last three confirmed by watching the droid.

## What was built

A throwaway in `spikes/droid-ble/` (about 150 lines of Rust, library `btleplug` 0.13):
find the droid, connect, handshake, set the volume, play a sound, turn the head left, right
and back to the centre — then wait for the droid to be switched off and on, and do it all
again. Head only; the wheels were never driven.

It ran as its own small app, `Spike C.app`, with a Bluetooth usage text in its `Info.plist`
and signed with the local certificate, so that macOS judged the permission against that app
and not against whatever started it. The droid service of Droid Ears was stopped for the
test, since the droid accepts one link.

## Results

| Pass mark | Result |
|---|---|
| Connects | Yes — found the droid 2.5–6.6 s after starting, connected about 2 s later |
| Plays a sound | Yes — heard |
| Moves the head | Yes — left, right, centre, seen |
| Reconnects after off and on | Yes — noticed the droid going off through the normal disconnect event, found it again 15 s after scanning restarted, connected in 1 s, sound and head again |

Also seen:

- The droid answered the handshake with its personality and affiliation, and reported each
  head movement — messages from the droid reach Rust, not only commands going out.
- The same bytes as today's Swift server were sent, built by a Rust copy of the framing
  code. The protocol part ports line for line.
- Bluetooth permission: the app was allowed by the user once; afterwards every rebuilt and
  re-signed copy started scanning without a new prompt.

## Found on the way

1. **Starting it wrong hides the output.** Started through `open` with redirected output,
   macOS refused to launch it (error -10810). The test writes its own log file instead. The
   real app has its log file already, so this costs nothing.
2. **The first scan appeared to hang.** On the very first run the scan produced nothing for
   90 s — the Bluetooth permission prompt was waiting for an answer and the library gives no
   sign of that. The real app must show "waiting for Bluetooth permission" itself rather
   than rely on the library to say so.
3. **The first reconnect attempt timed out** — the 2-minute window passed before the droid
   was switched off. Not a fault in the link; the second attempt, with a longer window,
   passed.
4. **A droid that is not announcing itself cannot be told from a droid that is off.** At the
   start the droid was on but not advertising; Rust saw 37 other devices and no droid.
   Today's Swift server has the same limit.

## Not proven

- **Long runs.** The link was held for under a minute at a time. Hours of connection, sleep
  and wake of the Mac, and Bluetooth switched off and on were not tried.
- **Wheels and macros.** Only sound and head commands were sent.
- **Inside Droid Ears itself.** The test was a separate app; the Bluetooth code has not yet
  shared a process with the microphone and the interface.
- **BB-series droids** — as before, untested.

## What it means for the plan

The Bluetooth part of the droid server (about 265 lines) can move to the Rust core. With it
the whole droid server — protocol, macros, HTTP API, Bluetooth — is Rust, and can be built
both into the app and as the standalone program the plugin's hooks need.

## State left behind

- **The droid service is stopped.** It could not be started again from here: this session's
  shell has no Bluetooth permission. Start it from the Droid Ears menu (Start droid service).
- macOS now lists "Spike C" under Bluetooth permissions; it can be removed in System
  Settings once the spike folder is deleted.
- `spikes/droid-ble/`, about 125 MB, nearly all build output.

> **Later:** the `spikes/` folder was deleted on 2026-11-28. Paths into it in this document no
> longer exist. The Rust toolchain moved to `tools/rust`; the check data is in `tests/data/`.
