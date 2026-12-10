#!/bin/bash
# The whole path between a Mac and a phone, for real, on this computer: a receiver in a
# folder of its own (not the user's), the pretend phone without a window paired with it,
# and then what Claude does with a device — show, say, look — and a permission answered on
# the phone. No microphone, no camera, no sound, no window.
#
# With EARS (the Mac app's program) and a recording, also: what is said to the phone after
# its name is understood on the Mac by the speech model, and the words show on the phone.
#
# usage: tests/eyes-e2e.sh CLAUDE_PHONES EYES_MAC [-v] [EARS RECORDING WORDS]
#        prints PASS or FAIL lines; exit 1 on a failure
set -u
R="$1"; E="$2"; VERBOSE=""; [ "${3:-}" = "-v" ] && { VERBOSE=1; shift; }
EARS="${3:-}"; RECORDING="${4:-}"; WORDS="${5:-}"; steps=28
T="$(mktemp -d -t eyes-e2e)"
failed=0
RPID=0; EPID=0
# Only what was started is stopped: a 0 here would stop this script's whole group.
stop() { local pid; for pid in "$@"; do [ "$pid" -gt 1 ] && kill "$pid" 2>/dev/null && wait "$pid" 2>/dev/null; done; }
trap 'stop $RPID $EPID; exec 3>&- 2>/dev/null; rm -rf "$T"' EXIT
mkdir -p "$T/mac/asks" "$T/phone" "$T/home"
printf 'remote_receive=on\nears_names=claudito,clato\n' > "$T/mac/config"
mac() { DROID_HOME="$T/mac" "$R" "$@"; }
until_line() { local i; for i in $(seq 1 "${3:-80}"); do grep -q "$1" "$2" 2>/dev/null && return 0; sleep 0.1; done; return 1; }
check() { # check NAME TEXT WANTED-PART
  case "$2" in *"$3"*) [ -n "$VERBOSE" ] && echo "  ok: $1"; return 0 ;; esac
  echo "FAIL: $1 — wanted \"$3\", got: $2"; failed=1
}

# The phone's own sums and its ear for words, without a phone.
check "the phone's own sums are right" "$("$E" --selftest 2>&1 | tail -1)" "PASS"

# Started as itself, not through the function above: what is stopped at the end must be
# the receiver, not a shell around it (that left a receiver running after every check).
# A home of its own too: the sessions a phone is told of and may write to are looked for
# under the home folder, and the checks must never reach a real session of the user's.
HOME="$T/home" DROID_HOME="$T/mac" "$R" remote receive 0 > "$T/receiver.out" 2>&1 &
RPID=$!
until_line "^CODE" "$T/receiver.out" || { echo "FAIL: the receiver did not start"; exit 1; }
PORT="$(awk '/^PORT/{print $2}' "$T/receiver.out")"; CODE="$(awk '/^CODE/{print $2}' "$T/receiver.out")"
mkfifo "$T/in"
exec 3<>"$T/in"
EYES_HOME="$T/phone" EYES_NAME="Kitchen phone" EYES_PAIR="127.0.0.1:$PORT $CODE" "$E" --headless <&3 > "$T/phone.out" 2>&1 &
EPID=$!
until_line "^THERE" "$T/phone.out" || { echo "FAIL: the phone did not connect"; cat "$T/phone.out"; exit 1; }

until_line "^NAMES claudito,clato" "$T/phone.out" 30 || { echo "FAIL: the phone was not told the names it answers to"; failed=1; }
check "the phone is listed as there" "$(mac device list)" "Kitchen phone"
check "its switches are told" "$(mac device list)" "there  (camera, messages)"
check "text is shown" "$(mac device show - 'The tests pass.' --title Done --seconds 30)" "SHOWN: on Kitchen phone."
until_line "^SHOWN Done: The tests pass." "$T/phone.out" 20 || { echo "FAIL: the phone did not show the text"; failed=1; }
check "words are said" "$(mac device say 'kitchen phone' 'The tests pass.')" "SAID: Kitchen phone"
until_line "^SPEAKING" "$T/phone.out" 20 || { echo "FAIL: the phone did not speak"; failed=1; }
check "a place is kept" "$(mac device place 'Kitchen phone' kitchen)" "now stands: kitchen"
OUT="$(mac device look kitchen back)"
check "a photo comes back" "$OUT" "PHOTO: "
PHOTO="$(echo "$OUT" | awk '/^PHOTO/{print $2}')"
check "the photo is a picture" "$(file -b "$PHOTO" 2>&1)" "JPEG image data"
until_line "^LOOKING" "$T/phone.out" 20 || { echo "FAIL: the phone did not say it was looking"; failed=1; }
check "a camera it has not is said in its words" "$(mac device look - wide)" "This device has no such camera."

# A permission waiting on the Mac: shown on the phone, allowed there.
NOW="$(python3 -c 'import time; print(time.time() - 1)')"
echo "{\"id\":\"q-1\",\"kind\":\"permission\",\"pid\":$$,\"at\":$NOW,\"place\":\"shop\",\"tool\":\"Bash\",\"detail\":\"ls -la\"}" > "$T/mac/asks/q-1.ask.json"
until_line "^ASK q-1 permission Bash: ls -la" "$T/phone.out" || { echo "FAIL: the permission did not reach the phone"; failed=1; }
echo "answer allow" >&3
for i in $(seq 1 50); do [ -f "$T/mac/asks/q-1.reply.json" ] && break; sleep 0.1; done
check "the phone's answer counts on the Mac" "$(cat "$T/mac/asks/q-1.reply.json" 2>&1)" "allow"
rm -f "$T/mac/asks"/q-1.*
until_line "^NO_ASK" "$T/phone.out" 30 || { echo "FAIL: the answered permission stayed on the phone"; failed=1; }

# A question with choices.
NOW="$(python3 -c 'import time; print(time.time() - 1)')"
echo "{\"id\":\"q-2\",\"kind\":\"question\",\"pid\":$$,\"at\":$NOW,\"place\":\"shop\",\"questions\":[{\"question\":\"Which?\",\"options\":[{\"label\":\"Vue\",\"description\":\"\"},{\"label\":\"React\",\"description\":\"\"}]}]}" > "$T/mac/asks/q-2.ask.json"
until_line "^ASK q-2 question Which? \[Vue | React\]" "$T/phone.out" || { echo "FAIL: the question did not reach the phone"; failed=1; }
echo "answer React" >&3
for i in $(seq 1 50); do [ -f "$T/mac/asks/q-2.reply.json" ] && break; sleep 0.1; done
check "the chosen option comes back" "$(cat "$T/mac/asks/q-2.reply.json" 2>&1)" '"Which?":"React"'
rm -f "$T/mac/asks"/q-2.*

# What is said to the phone: sound to the Mac, understood there, the words on the phone.
if [ -n "$EARS" ] && [ -f "$RECORDING" ]; then
  echo "sound $RECORDING" >&3
  until_line "^SENT_SOUND" "$T/phone.out" 30 || { echo "FAIL: the phone did not send the sound"; failed=1; }
  check "the Mac understands what the phone heard" "$(DROID_HOME="$T/mac" "$EARS" devices-hear 60 --model parakeet-v3 2>/dev/null | grep '^HEARD')" "HEARD Kitchen phone: $WORDS"
  until_line "^WORDS $WORDS" "$T/phone.out" 30 || { echo "FAIL: the words did not show on the phone"; failed=1; }
  # The Talk button: the same sound, but the words come back to the phone to be read
  # before they are sent, and go to no session.
  echo "talk $RECORDING" >&3
  until_line "^TALKED" "$T/phone.out" 30 || { echo "FAIL: the phone did not send what was said with the Talk button"; failed=1; }
  DROID_HOME="$T/mac" "$EARS" devices-hear 60 --model parakeet-v3 >/dev/null 2>&1
  until_line "^WRITING $WORDS" "$T/phone.out" 40 || { echo "FAIL: the words of the Talk button did not come back to the phone"; failed=1; }
  steps=33
fi

# "Follow me" needs Droid Ears holding the droid; here there is neither, and it says so
# instead of pretending.
check "following is refused without the app and a droid" "$(mac device follow -)" "Droid Ears did not take it up"

# Talking to Claude from the phone: it is told the sessions there are (none in this home),
# and what is written for one that is not there is refused in words, not lost.
until_line "^SESSIONS 0" "$T/phone.out" 60 || { echo "FAIL: the phone was not told the sessions"; failed=1; }
echo "tell nosuch run the tests" >&3
until_line "^TOLD failed: That session is no longer running." "$T/phone.out" 60 || { echo "FAIL: writing to a session that is gone was not refused"; failed=1; }

# The conversation of a session: asked for, answered (empty for one that is not there).
echo "open nosuch" >&3
until_line "^LINES 0" "$T/phone.out" 40 || { echo "FAIL: the phone was not sent the session's conversation"; failed=1; }

# "Stop listening" on the phone: it shows no question and takes no message, until
# "Listen here" is pressed again.
echo "attend off" >&3
for i in $(seq 1 40); do mac device list | grep -q "there  (camera)" && break; sleep 0.1; done
check "a phone that stopped listening says so to the Mac" "$(mac device list)" "there  (camera)"
check "and takes no message" "$(mac device say - hi)" "Messages are switched off on the device."
NOW="$(python3 -c 'import time; print(time.time() - 1)')"
echo "{\"id\":\"q-3\",\"kind\":\"permission\",\"pid\":$$,\"at\":$NOW,\"place\":\"shop\",\"tool\":\"Bash\",\"detail\":\"make\"}" > "$T/mac/asks/q-3.ask.json"
sleep 1.5
check "nor a question" "$(grep -c '^ASK q-3' "$T/phone.out")" "0"
echo "attend on" >&3
until_line "^ASK q-3 permission Bash: make" "$T/phone.out" 60 || { echo "FAIL: listening again, the waiting question did not come"; failed=1; }
rm -f "$T/mac/asks"/q-3.*
until_line "^NO_ASK" "$T/phone.out" 30 || true

# The live view: wanted on the Mac (what the Watch button does), the phone says it is
# watched; stopped on the phone, the Mac wants it no more and the sign goes.
DEVICE="$(find "$T/mac" -type d -path '*/devices/*' | head -1)"
check "the phone has its folder on the Mac" "$DEVICE" "/devices/"
: > "$DEVICE/watch.want"
until_line "^WATCHED" "$T/phone.out" 40 || { echo "FAIL: the phone was not told it is watched"; failed=1; }
echo "unwatch" >&3
for i in $(seq 1 50); do [ -e "$DEVICE/watch.want" ] || break; sleep 0.1; done
check "stopped on the phone, the Mac wants its camera no more" "$([ -e "$DEVICE/watch.want" ] && echo still || echo gone)" "gone"
until_line "^NOT_WATCHED" "$T/phone.out" 30 || { echo "FAIL: the sign stayed on the phone"; failed=1; }
check "nobody but the app's button can ask for it" "$(mac device watch - 2>&1)" "usage"

# The switch on the phone wins.
echo "switch camera off" >&3
for i in $(seq 1 40); do mac device list | grep -q "there  (messages)" && break; sleep 0.1; done
check "the camera off on the phone is refused on the Mac" "$(mac device look -)" "The camera is switched off on the device."

# Gone: away within a moment, and the one who asks is told.
echo "quit" >&3
for i in $(seq 1 90); do mac device list | grep -q "away" && break; sleep 0.1; done
check "a phone that left is away" "$(mac device list)" "away"
check "and asking it says so" "$(mac device say - hi)" "is not there right now"

[ -n "$VERBOSE" ] && { echo "--- what the phone saw"; cat "$T/phone.out"; }
[ "$failed" = 0 ] && echo "PASS: a phone pairs, shows, speaks, looks, answers$([ "$steps" = 33 ] && echo ' and is heard') ($steps steps over a real connection)"
exit "$failed"
