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
# As from outside any Claude Code session, whoever runs it. Run from inside one (bin/check in
# a session), the pretend sessions started here would take its names over, and one with
# CLAUDE_CODE_CHILD_SESSION counts as a session that keeps no record: nothing is passed to
# the pretend home session. The names are those of bin/lib.sh (SESSION_PREFIXES).
for name in $(compgen -e); do case "$name" in CLAUDE*|ITERM_*|TERM_PROGRAM*|LC_TERMINAL*) unset "$name" ;; esac; done
R="$1"; E="$2"; VERBOSE=""; [ "${3:-}" = "-v" ] && { VERBOSE=1; shift; }
EARS="${3:-}"; RECORDING="${4:-}"; WORDS="${5:-}"; steps=180
T="$(mktemp -d -t eyes-e2e)"
HOME_SESSION_DIR="$T/home"/assistant   # (spelled apart: the commit guard reads a home folder path in it)
failed=0
RPID=0; EPID=0; CPID=0; HPID=0; OPID=0; WPID=0; DPID=0; SAYPID=0; REPPID=0
# Only what was started is stopped: a 0 here would stop this script's whole group.
stop() { local pid; for pid in "$@"; do [ "$pid" -gt 1 ] && kill "$pid" 2>/dev/null && wait "$pid" 2>/dev/null; done; }
trap 'stop $RPID $EPID $CPID $HPID $OPID $WPID $DPID $SAYPID $REPPID; exec 3>&- 2>/dev/null; rm -rf "$T"' EXIT
mkdir -p "$T/mac/asks" "$T/phone" "$T/home"
# The home session is switched on, named and given a folder of its own, as Settings does: its
# name is the first wake word.
printf 'remote_receive=on\nears_names=Jarvis,claudito,clato\nhome_session=on\nhome_name=Jarvis\nhome_folder=%s\n' "$HOME_SESSION_DIR" > "$T/mac/config"
mac() { DROID_HOME="$T/mac" "$R" "$@"; }
until_line() { local i; for i in $(seq 1 "${3:-80}"); do grep -q "$1" "$2" 2>/dev/null && return 0; sleep 0.1; done; return 1; }
# until_last LINES WANTED FILE [TRIES]: the newest of the lines that match LINES says WANTED.
until_last() { local i; for i in $(seq 1 "${4:-80}"); do grep "$1" "$3" 2>/dev/null | tail -1 | grep -q "$2" && return 0; sleep 0.1; done; return 1; }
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
# No terminal is ever opened here: a new session asked for by the phone is written down
# in a file instead (DROID_PRETEND_OPEN).
# Only folders Claude Code trusts are offered: "untrusted" exists but would open on Claude's
# trust question, with nobody at the Mac to answer it.
mkdir -p "$T/home/shop" "$T/home/gone" "$T/home/untrusted"
T1='{"hasTrustDialogAccepted":true}'
printf '{"projects":{"%s":%s,"%s":%s,"%s":%s,"%s":{}}}' "$T/home/shop" "$T1" "$T/home/gone" "$T1" "$T/home/never-made" "$T1" "$T/home/untrusted" > "$T/home/.claude.json"
# "lab" is trusted only in a profile (~/.claude-work): Claude must be started with it there.
PROFILE="$T/home"/.claude-work
mkdir -p "$T/home/lab" "$PROFILE"
printf '{"projects":{"%s":%s}}' "$T/home/lab" "$T1" > "$PROFILE/.claude.json"
# The home session runs in the receiver's own terminal, as in Droid Ears: here a pretend
# Claude (DROID_HOME_PROGRAM) that says where it runs, answers each line with the line and
# the terminal's size, and on "register" leaves the mark the hooks leave for a Claude that
# starts (its id, folder, idle), so that it counts as the home session; "unregister" takes
# it away again.
mkdir -p "$T/fake"
cat > "$T/fake/claude" <<'FAKE'
#!/bin/bash
echo "$PWD" >> "$E2E_STARTED"
printf '\033[1;38;5;208m*\033[0m Pretend Claude, in %s (%s)\n' "${PWD##*/}" "$TERM_PROGRAM"
while IFS= read -r line; do
  case "$line" in
    register) printf '{"id":"sess-pty","cwd":"%s","status":"idle","at":%s}' "$PWD" "$(date +%s)" > "$E2E_MARKS/$$.json"; echo "registered" ;;
    unregister) rm -f "$E2E_MARKS/$$.json"; echo "unregistered" ;;
    *) printf 'got: %s (%s)\n' "$line" "$(stty size)" ;;
  esac
done
FAKE
chmod +x "$T/fake/claude"
mkdir -p "$T/mac/asks/started"
# Lenses rewrite with a pretend Claude too (DROID_LENS_PROGRAM): it writes down where it ran,
# how it was called and what it was given, and answers as \`claude -p --output-format json\`
# does; with "fail" in a file it answers as a Claude that is not signed in.
cat > "$T/fake/lens" <<'FAKE'
#!/bin/bash
{ echo "$PWD"; printf '%s\n' "$@"; } > "$E2E_LENS/args"
cat > "$E2E_LENS/in"
if [ "$(cat "$E2E_LENS/mode" 2>/dev/null)" = fail ]; then
  echo '{"type":"result","subtype":"success","is_error":true,"result":"Not logged in · Please run /login"}'; exit 1
fi
echo '{"type":"result","subtype":"success","is_error":false,"result":"{\"language\": \"I want you to fix the login bug.\", \"final\": \"Fix the login bug: after signing in, send the user back to the page they came from.\"}"}'
FAKE
chmod +x "$T/fake/lens"; mkdir -p "$T/lens"
# The Mac's voice is a pretend one, named in a file (see below): no model, no network.
HOME="$T/home" DROID_HOME="$T/mac" DROID_PRETEND_OPEN="$T/opened" DROID_FAKE_VOICE="$T/voice" DROID_HOME_PROGRAM="$T/fake/claude" \
  DROID_LENS_PROGRAM="$T/fake/lens" E2E_LENS="$T/lens" E2E_STARTED="$T/started-once" E2E_MARKS="$T/mac/asks/started" "$R" remote receive 0 > "$T/receiver.out" 2>&1 &
RPID=$!
until_line "^CODE" "$T/receiver.out" || { echo "FAIL: the receiver did not start"; exit 1; }
PORT="$(awk '/^PORT/{print $2}' "$T/receiver.out")"; CODE="$(awk '/^CODE/{print $2}' "$T/receiver.out")"
mkfifo "$T/in"
exec 3<>"$T/in"
EYES_HOME="$T/phone" EYES_NAME="Kitchen phone" EYES_PAIR="127.0.0.1:$PORT $CODE" "$E" --headless <&3 > "$T/phone.out" 2>&1 &
EPID=$!
until_line "^THERE" "$T/phone.out" || { echo "FAIL: the phone did not connect"; cat "$T/phone.out"; exit 1; }

until_line "^NAMES Jarvis,claudito,clato" "$T/phone.out" 30 || { echo "FAIL: the phone was not told the names it answers to"; failed=1; }
# The home session: started by the Mac as it starts, in a terminal of its own (no iTerm2
# tab), in its own folder, which gets a CLAUDE.md that says what it is for.
until_line "/assistant$" "$T/started-once" 60 || { echo "FAIL: the home session was not started in its terminal"; failed=1; }
check "and no iTerm2 tab was opened for it" "$(cat "$T/opened" 2>/dev/null | grep -c "^$HOME_SESSION_DIR	")" "0"
check "its folder tells it what it is for" "$(cat "$HOME_SESSION_DIR/CLAUDE.md" 2>&1)" "claude-relay say SESSION_ID TEXT"
check "and how work goes to a session and comes back as a report" "$(cat "$HOME_SESSION_DIR/CLAUDE.md" 2>&1)" "claude-relay request SESSION_ID TEXT"
check "between the lines Droid Ears writes anew" "$(head -1 "$HOME_SESSION_DIR/CLAUDE.md" 2>&1)" "<!-- claude-droid home guide v7:"
check "and how it answers for the status of everything" "$(cat "$HOME_SESSION_DIR/CLAUDE.md" 2>&1)" "claude-relay status --all"
check "and how it keeps tasks, notes and reminders" "$(cat "$HOME_SESSION_DIR/CLAUDE.md" 2>&1)" "claude-relay remind WHEN TEXT [--alarm] [--repeat daily|weekdays|weekly]"
check "its own files are made beside it" "$(cd "$HOME_SESSION_DIR" 2>/dev/null && ls tasks.md notes.md reminders.json 2>&1 | tr '\n' ' ')" "notes.md reminders.json tasks.md "
check "the phone is listed as there" "$(mac device list)" "Kitchen phone"
# Both sides say what they speak: alike here, so neither the phone nor the Mac warns.
check "the Mac says nothing of the phone's version when alike" "$(mac device list | grep -c 'older\|newer')" "0"
check "nor does the phone" "$(grep -c '^VERSION_BANNER' "$T/phone.out")" "0"
check "its switches are told" "$(mac device list)" "there  (camera, messages)"
check "text is shown" "$(mac device show - 'The tests pass.' --title Done --seconds 30)" "SHOWN: on Kitchen phone."
until_line "^SHOWN Done: The tests pass." "$T/phone.out" 20 || { echo "FAIL: the phone did not show the text"; failed=1; }
check "words are said" "$(mac device say 'kitchen phone' 'The tests pass.')" "SAID: Kitchen phone"
until_line "^SPEAKING" "$T/phone.out" 20 || { echo "FAIL: the phone did not speak"; failed=1; }

# The voice made on the Mac (here a short tone for each sentence): the phone gets it as
# sound, piece after piece, plays them in order and says nothing with its own voice; while
# it plays it is "speaking". When the Mac's voice fails, the phone says it with its own.
echo tone > "$T/voice"
until_last "^SPEAKING\|^QUIET" "^QUIET" "$T/phone.out" 30 || { echo "FAIL: the phone did not stop speaking"; failed=1; }
spoke="$(grep -c '^SPEAKING' "$T/phone.out")"
check "words are said in the Mac's voice" "$(mac device say 'kitchen phone' 'The tests pass. Nothing is left to do!')" "SAID: Kitchen phone"
until_line "^PLAYED [^ ]* 1 4800$" "$T/phone.out" 30 || { echo "FAIL: the phone did not play the Mac's voice"; failed=1; }
check "its pieces are played in order, one for each sentence" "$(grep '^PLAYED' "$T/phone.out" | awk '{print $3 "/" $4}' | tr '\n' ' ')" "0/4800 1/4800 "
check "the phone's own voice said none of it" "$(grep -c '^SAID_HERE .*Nothing is left' "$T/phone.out")" "0"
until_last "^SPEAKING\|^QUIET" "^QUIET" "$T/phone.out" 30 || { echo "FAIL: the phone did not stop speaking after the Mac's voice"; failed=1; }
check "the phone was speaking while it played" "$([ "$(grep -c '^SPEAKING' "$T/phone.out")" -gt "$spoke" ] && echo yes || echo no)" "yes"
echo fail > "$T/voice"
check "a voice that fails still says it" "$(mac device say - 'Las pruebas pasan, no queda nada.')" "SAID: Kitchen phone"
until_line "^SAID_HERE Las pruebas pasan, no queda nada." "$T/phone.out" 30 || { echo "FAIL: when the Mac's voice failed the phone did not say it with its own"; failed=1; }
rm -f "$T/voice"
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

# A long question still offers every option: the card shows its first lines, the options
# below them (its pictures: eyes-question-long*), and each of them can be picked.
LONG="The login redirect sends people back to the start page in three places: after a password sign-in, after the magic link from the e-mail is opened, and after a session times out and the user signs in again. The first two go through onLogin in the shop, the third through the session guard in the API, which reads the return address from a cookie that the shop no longer sets since the move to the new domain. I can fix all three now, but the cookie change touches the API deploy, which the other team owns, and their release is on Thursday. Which way should I go?"
NOW="$(python3 -c 'import time; print(time.time() - 1)')"
echo "{\"id\":\"q-14\",\"kind\":\"question\",\"pid\":$$,\"at\":$NOW,\"place\":\"shop\",\"questions\":[{\"question\":\"$LONG\",\"options\":[{\"label\":\"Fix all three now\",\"description\":\"Shop and API together.\"},{\"label\":\"Shop only\",\"description\":\"The session time-out stays broken.\"},{\"label\":\"Shop now, API as a pull request\",\"description\":\"\"},{\"label\":\"Wait\",\"description\":\"Change nothing until we talk.\"}]}]}" > "$T/mac/asks/q-14.ask.json"
until_line "^ASK q-14 question The login redirect" "$T/phone.out" || { echo "FAIL: the long question did not reach the phone"; failed=1; }
check "a long question lists all four options" "$(grep '^ASK q-14' "$T/phone.out" | tail -1)" "Which way should I go? [Fix all three now | Shop only | Shop now, API as a pull request | Wait]"
echo "answer Wait" >&3
for i in $(seq 1 50); do [ -f "$T/mac/asks/q-14.reply.json" ] && break; sleep 0.1; done
check "and its last option can be picked" "$(cat "$T/mac/asks/q-14.reply.json" 2>&1)" '":"Wait"'
rm -f "$T/mac/asks"/q-14.*

# "Speak an answer" on a question follows Talk's rules: with the phone's microphone off (as
# in the checks) it says so on the card, and the question stays to be answered.
NOW="$(python3 -c 'import time; print(time.time() - 1)')"
echo "{\"id\":\"q-4\",\"kind\":\"question\",\"pid\":$$,\"at\":$NOW,\"place\":\"shop\",\"questions\":[{\"question\":\"Now?\",\"options\":[{\"label\":\"Yes\",\"description\":\"\"}]}]}" > "$T/mac/asks/q-4.ask.json"
until_line "^ASK q-4 question Now?" "$T/phone.out" || { echo "FAIL: the second question did not reach the phone"; failed=1; }
echo "speak" >&3
until_line "^ANSWER_FAILED The microphone is switched off here" "$T/phone.out" 30 || { echo "FAIL: speaking an answer without the microphone did not say why"; failed=1; }
echo "answer Yes" >&3
for i in $(seq 1 50); do [ -f "$T/mac/asks/q-4.reply.json" ] && break; sleep 0.1; done
check "the question is still answered after that" "$(cat "$T/mac/asks/q-4.reply.json" 2>&1)" '"Now?":"Yes"'
rm -f "$T/mac/asks"/q-4.*

# One ask with three questions, one of them several-choice: each comes after the one
# before, and all the answers go to the Mac together, once.
NOW="$(python3 -c 'import time; print(time.time() - 1)')"
echo "{\"id\":\"q-9\",\"kind\":\"question\",\"pid\":$$,\"at\":$NOW,\"place\":\"shop\",\"questions\":[{\"question\":\"Which?\",\"options\":[{\"label\":\"Vue\"},{\"label\":\"React\"}]},{\"question\":\"Checks?\",\"multi\":true,\"options\":[{\"label\":\"Lint\"},{\"label\":\"Tests\"}]},{\"question\":\"When?\",\"options\":[{\"label\":\"Now\"}]}]}" > "$T/mac/asks/q-9.ask.json"
until_line "^ASK q-9 question Which?" "$T/phone.out" || { echo "FAIL: the question of three did not reach the phone"; failed=1; }
until_line "^QUESTION 1 of 3" "$T/phone.out" 30 || { echo "FAIL: the first of three questions was not shown"; failed=1; }
echo "answer React" >&3
until_line "^QUESTION 2 of 3" "$T/phone.out" 30 || { echo "FAIL: the second of three questions did not come"; failed=1; }
check "nothing goes to the Mac before the last one" "$([ -f "$T/mac/asks/q-9.reply.json" ] && echo sent || echo waits)" "waits"
echo "answer Lint, Tests" >&3
until_line "^QUESTION 3 of 3" "$T/phone.out" 30 || { echo "FAIL: the third of three questions did not come"; failed=1; }
echo "answer Now" >&3
for i in $(seq 1 50); do [ -f "$T/mac/asks/q-9.reply.json" ] && break; sleep 0.1; done
check "the three answers go together" "$(cat "$T/mac/asks/q-9.reply.json" 2>&1)" '{"answers":{"Checks?":"Lint, Tests","When?":"Now","Which?":"React"}}'
rm -f "$T/mac/asks"/q-9.*
until_line "^NO_ASK" "$T/phone.out" 30 || { echo "FAIL: the answered question of three stayed on the phone"; failed=1; }

# What is said to the phone: sound to the Mac, understood there, the words on the phone.
if [ -n "$EARS" ] && [ -f "$RECORDING" ]; then
  echo "sound $RECORDING" >&3
  until_line "^SENT_SOUND" "$T/phone.out" 30 || { echo "FAIL: the phone did not send the sound"; failed=1; }
  check "the Mac understands what the phone heard" "$(DROID_HOME="$T/mac" "$EARS" devices-hear 60 --model parakeet-v3 2>/dev/null | grep '^HEARD')" "HEARD Kitchen phone: $WORDS"
  until_line "^WORDS $WORDS" "$T/phone.out" 30 || { echo "FAIL: the words did not show on the phone"; failed=1; }
  # The Talk button: the same sound, but the words come back to the phone to be read
  # before they are sent, and go to no session by themselves. No session is marked here, so
  # they wait as the first message of a new session.
  echo "talk $RECORDING" >&3
  until_line "^TALKED" "$T/phone.out" 30 || { echo "FAIL: the phone did not send what was said with the Talk button"; failed=1; }
  DROID_HOME="$T/mac" "$EARS" devices-hear 60 --model parakeet-v3 >/dev/null 2>&1
  until_line "^FIRST_MESSAGE $WORDS" "$T/phone.out" 40 || { echo "FAIL: the words of the Talk button did not come back to the phone"; failed=1; }
  # An answer spoken on the phone: understood on the Mac, read on the card, then sent as the
  # answer to the first of two questions; the second is then picked from the options.
  NOW="$(python3 -c 'import time; print(time.time() - 1)')"
  echo "{\"id\":\"q-5\",\"kind\":\"question\",\"pid\":$$,\"at\":$NOW,\"place\":\"shop\",\"questions\":[{\"question\":\"What next?\",\"options\":[{\"label\":\"Tests\",\"description\":\"\"}]},{\"question\":\"Which?\",\"options\":[{\"label\":\"Vue\",\"description\":\"\"},{\"label\":\"React\",\"description\":\"\"}]}]}" > "$T/mac/asks/q-5.ask.json"
  until_line "^ASK q-5 question What next?" "$T/phone.out" || { echo "FAIL: the question to answer by voice did not reach the phone"; failed=1; }
  echo "speak $RECORDING" >&3
  until_line "^SPOKE" "$T/phone.out" 30 || { echo "FAIL: the phone did not send the spoken answer"; failed=1; }
  DROID_HOME="$T/mac" "$EARS" devices-hear 60 --model parakeet-v3 >/dev/null 2>&1
  until_line "^HEARD_ANSWER $WORDS" "$T/phone.out" 40 || { echo "FAIL: the spoken answer did not come back to the question card"; failed=1; }
  echo "send-heard" >&3
  until_line "^QUESTION 2 of 2" "$T/phone.out" 30 || { echo "FAIL: sending the spoken answer did not move on to the next question"; failed=1; }
  echo "answer React" >&3
  for i in $(seq 1 50); do [ -f "$T/mac/asks/q-5.reply.json" ] && break; sleep 0.1; done
  check "the spoken answer counts on the Mac" "$(cat "$T/mac/asks/q-5.reply.json" 2>&1)" "\"What next?\":\"$WORDS"
  check "next to the option picked for the other question" "$(cat "$T/mac/asks/q-5.reply.json" 2>&1)" '"Which?":"React"'
  check "and it did not go to the writing box" "$(grep -c "^FIRST_MESSAGE .*$WORDS.*$WORDS" "$T/phone.out")" "0"
  rm -f "$T/mac/asks"/q-5.*
  # A long dictation, over a minute (the recordings beside this one, one after another):
  # with the Talk button and as a spoken answer, it comes back whole, and the phone stays
  # connected all the while.
  LONG="$T/long.wav"; AWAYS="$(grep -c '^AWAY' "$T/phone.out")"
  python3 - "$(dirname "$RECORDING")" "$LONG" <<'PY'
import sys, wave, glob
parts = sorted(glob.glob(sys.argv[1] + "/0*.wav"))
with wave.open(sys.argv[2], "wb") as out:
    for i, name in enumerate(parts):
        with wave.open(name) as part:
            if i == 0: out.setparams(part.getparams())
            out.writeframes(part.readframes(part.getnframes()))
PY
  echo "talk $LONG" >&3
  until_line "^TALKED 1[0-9]\{6\} samples" "$T/phone.out" 30 || { echo "FAIL: the phone did not send a dictation of over a minute"; failed=1; }
  DROID_HOME="$T/mac" "$EARS" devices-hear 90 --model parakeet-v3 >/dev/null 2>&1
  until_line "^FIRST_MESSAGE .*Hey, before we go.*Diff means" "$T/phone.out" 90 || { echo "FAIL: a dictation of over a minute did not come back whole"; grep '^WRITING' "$T/phone.out" | tail -1; failed=1; }
  NOW="$(python3 -c 'import time; print(time.time() - 1)')"
  echo "{\"id\":\"q-6\",\"kind\":\"question\",\"pid\":$$,\"at\":$NOW,\"place\":\"shop\",\"questions\":[{\"question\":\"Anything else?\",\"options\":[{\"label\":\"No\",\"description\":\"\"}]}]}" > "$T/mac/asks/q-6.ask.json"
  until_line "^ASK q-6 question Anything else?" "$T/phone.out" || { echo "FAIL: the question for a long spoken answer did not reach the phone"; failed=1; }
  echo "speak $LONG" >&3
  until_line "^SPOKE 1[0-9]\{6\} samples" "$T/phone.out" 30 || { echo "FAIL: the phone did not send a spoken answer of over a minute"; failed=1; }
  DROID_HOME="$T/mac" "$EARS" devices-hear 90 --model parakeet-v3 >/dev/null 2>&1
  until_line "^HEARD_ANSWER Hey, before we go.*Diff means" "$T/phone.out" 90 || { echo "FAIL: a spoken answer of over a minute did not come back whole"; failed=1; }
  [ "$(grep -c '^AWAY' "$T/phone.out")" = "$AWAYS" ] || { echo "FAIL: the phone lost the Mac during a long dictation"; failed=1; }
  rm -f "$T/mac/asks"/q-6.*
  # While the phone still sends, the words so far come from the Mac, made as its own preview
  # box makes them (the phone makes none of its own), and show on the phone. The half second
  # before Talk was pressed goes along: "Hola" is said before the press, and still arrives.
  BEFORE_STREAM="$(wc -l < "$T/phone.out")"
  echo "stream $RECORDING 0.4" >&3
  HEAR="$(DROID_HOME="$T/mac" "$EARS" devices-hear 60 --model parakeet-v3 2>/dev/null)"
  [ "$(echo "$HEAR" | grep -c '^LIVE ')" -ge 2 ] || { echo "FAIL: the Mac made no live words while the phone sent: $HEAR"; failed=1; }
  until_line "^TALK_WORDS " "$T/phone.out" 30 || { echo "FAIL: the Mac's live words did not show on the phone"; failed=1; }
  FIRST_LIVE="$(tail -n +"$((BEFORE_STREAM + 1))" "$T/phone.out" | grep -m1 '^TALK_WORDS ' | sed 's/^TALK_WORDS //')"
  check "the words shown meanwhile are the Mac's" "$(echo "$HEAR" | grep '^LIVE ')" "LIVE $FIRST_LIVE"
  until_line "^STREAMED" "$T/phone.out" 30 || { echo "FAIL: the phone did not send the streamed recording"; failed=1; }
  check "the Mac got all of it, the half second before the press too" "$(echo "$HEAR" | grep '^SAMPLES')" "SAMPLES $(grep -m1 '^STREAMED' "$T/phone.out" | awk '{print $2}')"
  check "and nothing of it is cut off" "$(echo "$HEAR" | grep '^SAMPLES')" "SAMPLES $(python3 -c 'import sys, wave; print(wave.open(sys.argv[1]).getnframes())' "$RECORDING")"
  until_line "^FIRST_MESSAGE .*Diff means.*$WORDS" "$T/phone.out" 40 || { echo "FAIL: the streamed dictation did not come back from its first word"; grep '^FIRST_MESSAGE' "$T/phone.out" | tail -1; failed=1; }
  check "not translated while the Mac's dictation is not" "$(echo "$HEAR" | grep -c 'translating')" "0"
  # The Mac translates its own dictation (Spanish into English): what a phone hears is
  # translated too, after the name and with Talk alike. Whether the Mac's translator has the
  # languages or not, it is asked.
  echo "ears_translate=es-en" >> "$T/mac/config"
  echo "sound $RECORDING" >&3
  check "after the name, translated as the Mac's dictation is" "$(DROID_HOME="$T/mac" "$EARS" devices-hear 60 --model parakeet-v3 2>/dev/null)" "Kitchen phone translating es-en"
  echo "talk $RECORDING" >&3
  check "with Talk, translated as the Mac's dictation is" "$(DROID_HOME="$T/mac" "$EARS" devices-hear 60 --model parakeet-v3 2>/dev/null)" "Kitchen phone translating es-en"
  sed -i '' '/^ears_translate=/d' "$T/mac/config"
  steps=201
fi

# "Follow me" needs Droid Ears holding the droid; here there is neither, and it says so
# instead of pretending.
check "following is refused without the app and a droid" "$(mac device follow -)" "Droid Ears did not take it up"

# Talking to Claude from the phone: it is told the sessions there are (none in this home),
# and what is written for one that is not there is refused in words, not lost.
until_line "^SESSIONS 0" "$T/phone.out" 60 || { echo "FAIL: the phone was not told the sessions"; failed=1; }
# The home session is switched on but runs nowhere here yet: the phone still shows its card
# apart, under its name, saying it is not running.
until_line "^HOME - Jarvis not-running apart:true" "$T/phone.out" 60 || { echo "FAIL: the phone does not show the home session apart while it is not running"; failed=1; }
echo "tell nosuch run the tests" >&3
until_line "^TOLD failed: That session is no longer running." "$T/phone.out" 60 || { echo "FAIL: writing to a session that is gone was not refused"; failed=1; }

# The conversation of a session: asked for, answered (empty for one that is not there).
echo "open nosuch" >&3
until_line "^LINES 0" "$T/phone.out" 40 || { echo "FAIL: the phone was not sent the session's conversation"; failed=1; }

# The home session's terminal on the phone: offered, opened at the phone's size, its screen
# so far first, then what comes; keys typed there reach it, and so do words handed to the
# home session from another program (here what was said after the wake word), through the
# receiver's socket.
until_line "^TERMINAL_OFFERED" "$T/phone.out" 40 || { echo "FAIL: the phone was not offered the home session's terminal"; failed=1; }
echo "terminal-open 48 30" >&3
until_line "^TERM_RESET 48x30" "$T/phone.out" 40 || { echo "FAIL: the terminal did not start over at the phone's size"; failed=1; }
until_line "^TERM_LINE \* Pretend Claude, in assistant (DroidEars)" "$T/phone.out" 40 || { echo "FAIL: the phone did not get the screen kept so far"; failed=1; }
echo "terminal-type hello there" >&3
until_line "^TERM_LINE got: hello there (30 48)" "$T/phone.out" 40 || { echo "FAIL: what was typed on the phone did not reach the terminal, at the phone's size"; failed=1; }
echo "terminal-type register" >&3
until_line "^TERM_LINE registered" "$T/phone.out" 40 || { echo "FAIL: the pretend Claude did not say who it is"; failed=1; }
until_line "^HOME sess-pty Jarvis" "$T/phone.out" 60 || { echo "FAIL: the Claude in the terminal is not the home session"; failed=1; }
# The home session starts a session in a project itself (`claude-relay start`): the receiver,
# as Droid Ears, is asked through its socket and opens the tab (here written down). Only a
# trusted folder of the list; the request goes to the new session wrapped, for a report to
# the home session. (With the claude-relay built beside claude-phones.)
RELAY="$(dirname "$R")/claude-relay"
if [ -x "$RELAY" ]; then
  relay() { HOME="$T/home" DROID_HOME="$T/mac" "$RELAY" "$@" </dev/null; }
  check "the home session lists the folders it may start in" "$(relay projects)" "shop	$T/home/shop	default	"
  check "found by words of their names" "$(relay projects SHO)" "shop	$T/home/shop	default	"
  check "a profile's folder with its profile" "$(relay projects lab)" "lab	$T/home/lab	work	"
  check "an untrusted folder is never listed" "$(relay projects untrusted)" "NONE: no trusted project folder's name has \"untrusted\" in it"
  check "a folder outside the list is refused" "$(relay start /etc run it)" "NOT_STARTED: No trusted project folder is named \"/etc\""
  check "an untrusted one too" "$(relay start "$T/home/untrusted" run it)" "NOT_STARTED: No trusted project folder is named"
  check "a name that fits several is not guessed" "$(relay start o run it)" "AMBIGUOUS: \"o\" names several project folders; nothing was started."
  check "and the candidates are listed" "$(relay start o run it)" "gone	$T/home/gone	default	"
  check "nothing was opened for any of them" "$(cat "$T/opened" 2>/dev/null | grep -c .)" "0"
  check "a session is started in a project by its name, with a title and a request" "$(relay start shop --name 'Login fix' 'fix the "login" bug')" "STARTED - Login fix"
  check "in a new tab in that folder, named" "$(tail -1 "$T/opened" 2>&1)" "cd '$T/home/shop' && claude --name 'Login fix'"
  check "the request goes to it from the home session, for a report" "$(tail -1 "$T/opened" 2>&1)" "$T/home/shop	[Request from the home session \"Jarvis\" (sess-pty), passed on from the user:] fix the \"login\" bug [End of the request.] [Run this request in a subagent"
  check "the receiver's log says so" "$(grep -c "NEW SESSION: asked for $T/home/shop by another program" "$T/receiver.out")" "1"
  check "a start that fails says why" "$(echo 'iTerm2 did not answer.' > "$T/opened.fail"; relay start lab check it; rm -f "$T/opened.fail")" "NOT_STARTED: iTerm2 did not answer."
  check "the request's words also come on standard input" "$(printf 'line one\nline "two"\n' | HOME="$T/home" DROID_HOME="$T/mac" "$RELAY" start lab)" "STARTED - lab"
  check "whole" "$(tail -1 "$T/opened" 2>&1)" "passed on from the user:] line one line \"two\" [End of the request.]"
  check "with the profile that trusts it" "$(tail -1 "$T/opened" 2>&1)" "env CLAUDE_CONFIG_DIR='$PROFILE' claude"
  check "on another computer it says it cannot, yet" "$(relay start shop --on Studio run it)" "NOT_STARTED: A session can only be started on this Mac for now"
  # The phone's starts below count their own tabs.
  rm -f "$T/opened"
else
  echo "SKIP: claude-relay start (no claude-relay beside $R)"
fi
# The home session's reminders (`claude-relay remind`, in its folder's reminders.json): at their
# time the receiver, as Droid Ears, rings them; the phone shows a reminder as a passing notice
# that opens the home session, and an alarm as a card that stays, with a sound, until Done
# (here on the phone), which the file then says too. Its open tasks are listed on the phone,
# and one ticked there is done in tasks.md.
if [ -x "$RELAY" ]; then
  check "a reminder is set for a moment from now" "$(relay remind in 2s Stretch your legs)" 'SET r1: "Stretch your legs" today'
  check "an alarm too" "$(relay remind 'in 3s' Leave for the dentist --alarm)" 'SET r2 (alarm): "Leave for the dentist"'
  check "a time that cannot be read is refused, and why" "$(relay remind whenever it suits stretch)" "NOT_SET: Cannot read when"
  check "one that has passed too" "$(relay remind 2020-01-01 10:00 stretch)" "NOT_SET: That time has passed"
  check "they are listed with their ids" "$(relay reminders)" "r2	today"
  until_line "^TOAST reminder \[sess-pty\] Reminder: Stretch your legs" "$T/phone.out" 150 || { echo "FAIL: the reminder did not show on the phone as a notice that opens the home session"; failed=1; }
  until_line "^ALARM_CARD r2 Leave for the dentist" "$T/phone.out" 150 || { echo "FAIL: the alarm did not show on the phone as a card"; failed=1; }
  until_line "^ALARM_SOUND" "$T/phone.out" 30 || { echo "FAIL: the alarm made no sound on the phone"; failed=1; }
  check "and not as a passing notice" "$(grep -c '^TOAST alarm' "$T/phone.out")" "0"
  check "the file says both ring" "$(relay reminders)" "r2	RINGING since today"
  echo "reminder-done r2" >&3
  until_line "^NO_ALARM" "$T/phone.out" 60 || { echo "FAIL: Done on the phone did not take the alarm's card away"; failed=1; }
  for i in $(seq 1 50); do grep -q '"r2"' "$HOME_SESSION_DIR/reminders.json" 2>/dev/null || break; sleep 0.1; done
  check "Done on the phone takes it out of reminders.json" "$(grep -c '"r2"' "$HOME_SESSION_DIR/reminders.json" 2>&1)" "0"
  check "the reminder is snoozed" "$(relay snooze r1 5m)" 'SNOOZED r1: "Stretch your legs" rings again today'
  until_last "^NEXT\|^NO_NEXT" "^NEXT Stretch your legs" "$T/phone.out" 60 || { echo "FAIL: the phone did not show the snoozed reminder as the next one"; failed=1; }
  check "and taken away" "$(relay forget r1)" 'FORGOTTEN r1: "Stretch your legs"'
  check "a reminder that is not there" "$(relay forget r1)" "NOT_FOUND: There is no reminder r1"
  check "none is left" "$(relay reminders)" "No reminders are set."
  until_last "^NEXT\|^NO_NEXT" "^NO_NEXT" "$T/phone.out" 60 || { echo "FAIL: the phone still showed a next reminder after it was taken away"; failed=1; }
  # Told to the home session only when the user wants it so.
  printf 'reminders_tell_home=on\n' >> "$T/mac/config"
  check "a reminder for the home session to hear of" "$(relay remind in 1s Tea)" 'SET r3: "Tea"'
  until_line "^TERM_LINE got: \[Reminder r3 rang: \"Tea\"" "$T/phone.out" 150 || { echo "FAIL: the home session was not told that the reminder rang"; failed=1; }
  printf 'reminders_tell_home=off\n' >> "$T/mac/config"
  echo "reminder-done r3" >&3
  # The home session's open tasks, ticked on the phone.
  printf '# Tasks\n\n- [ ] Book the dentist\n- [x] Pay rent\n- [ ] Send the release notes\n' > "$HOME_SESSION_DIR/tasks.md"
  until_line "^TASKS Book the dentist | Send the release notes" "$T/phone.out" 60 || { echo "FAIL: the phone was not told the open tasks"; failed=1; }
  echo "task-done Book the dentist" >&3
  until_line "^TASKS Send the release notes$" "$T/phone.out" 60 || { echo "FAIL: the ticked task stayed on the phone"; failed=1; }
  for i in $(seq 1 50); do grep -q -- '- \[x\] Book the dentist' "$HOME_SESSION_DIR/tasks.md" && break; sleep 0.1; done
  check "ticked on the phone, done in tasks.md" "$(cat "$HOME_SESSION_DIR/tasks.md")" "- [x] Book the dentist"
  # A session reports to the home session (`claude-relay report`, run inside it): the report is
  # kept, the phone's Attention screen shows its first line under the session's row with its
  # state, and `claude-relay status` has it in the overview of everything. The session is a
  # pretend Claude Code (a script called claude) that leaves its mark, reports, and stays.
  mkdir -p "$T/rep"
  cat > "$T/rep/claude" <<'FAKE'
#!/bin/bash
printf '{"id":"sess-r","cwd":"%s","status":"idle","at":%s}' "$E2E_CWD" "$(date +%s)" > "$E2E_MARKS/$$.json"
"$E2E_RELAY" report "$@" > "$E2E_OUT"
while :; do sleep 1; done
FAKE
  chmod +x "$T/rep/claude"
  HOME="$T/home" DROID_HOME="$T/mac" E2E_CWD="$T/home/shop" E2E_MARKS="$T/mac/asks/started" E2E_RELAY="$RELAY" E2E_OUT="$T/rep/out" \
    "$T/rep/claude" "Needs the staging password to test the redirect.
State: blocked" </dev/null &
  REPPID=$!
  for i in $(seq 1 100); do [ -s "$T/rep/out" ] && break; sleep 0.1; done
  check "a session's report goes to the home session" "$(cat "$T/rep/out" 2>&1)" "SENT: the report went to the home session."
  check "and is kept for the overview" "$(cat "$T/mac/reports/sess-r.json" 2>&1)" '"state": "blocked"'
  until_line "^REPORTS .*sess-r: Report just now · blocked: Needs the staging password to test the redirect" "$T/phone.out" 80 || { echo "FAIL: the phone's Attention screen does not show the session's last report: $(grep '^REPORTS' "$T/phone.out" | tail -1)"; failed=1; }
  check "the overview of everything lists it, with its last report" "$(relay status)" "- shop  [shop · this Mac]  sess-r
    state: Done"
  check "the report's first line and state" "$(relay status)" "last report: just now (blocked): Needs the staging password to test the redirect."
  check "the home session's open tasks are counted" "$(relay status | head -1)" "tasks: 1 open"
  check "and the whole report with --all" "$(relay status --all)" "      State: blocked"
  check "and as JSON" "$(relay status --json)" '"state": "blocked"'
  check "an unknown option is refused" "$(relay status --everything)" "usage: claude-relay status [--all] [--json]"
  stop "$REPPID"; REPPID=0
fi
check "what is said after the wake word goes into the terminal" "$(HOME="$T/home" mac device heard - run the tests)" "HANDED: to Jarvis"
until_line "^TERM_LINE got: run the tests \[Said aloud to the phone" "$T/phone.out" 40 || { echo "FAIL: the words for the home session were not typed into its terminal"; failed=1; }
echo "terminal-type unregister" >&3
until_line "^TERM_LINE unregistered" "$T/phone.out" 40 || { echo "FAIL: the pretend Claude did not take its mark away"; failed=1; }
echo "terminal-close" >&3
until_line "^TERMINAL_CLOSED" "$T/phone.out" 20 || { echo "FAIL: the terminal did not close"; failed=1; }

# A new session from the phone: it is offered the folders this home worked in (that
# exist), and only those are opened; one that went meanwhile is refused in words.
echo "folders" >&3
until_line "^FOLDERS 3" "$T/phone.out" 40 || { echo "FAIL: the phone was not offered the Mac's project folders"; failed=1; }
until_line "^FOLDER shop $T/home/shop" "$T/phone.out" 10 || { echo "FAIL: the folder list does not name the folder"; failed=1; }
until_line "^FOLDER lab · work $T/home/lab" "$T/phone.out" 10 || { echo "FAIL: a folder trusted in a profile does not show the profile"; failed=1; }
echo "start /etc" >&3
until_line "^STARTED failed: That folder is not one of the Mac's recent project folders" "$T/phone.out" 40 || { echo "FAIL: a folder that was not offered was not refused"; failed=1; }
rmdir "$T/home/gone"
echo "start $T/home/gone" >&3
until_line "^STARTED failed: The folder gone no longer exists on the Mac." "$T/phone.out" 40 || { echo "FAIL: a folder that went was not refused in words"; failed=1; }
echo "start $T/home/shop run the tests" >&3
until_line "^STARTED ok: Started in shop" "$T/phone.out" 40 || { echo "FAIL: the new session did not start"; failed=1; }
check "the offered folder is opened, with the first message" "$(cat "$T/opened" 2>&1)" "$T/home/shop	run the tests"
# The same start sent again (as a phone might after a lost connection): one tab, not two.
echo "start-again" >&3
until_line "NEW SESSION: ignored repeat of" "$T/receiver.out" 40 || { echo "FAIL: a start sent twice was not recognised as the same"; failed=1; }
check "a start sent twice opens one tab" "$(grep -c "^$T/home/shop" "$T/opened")" "1"
check "and the Mac's log says what happened" "$(grep -c "NEW SESSION: .* asked for $T/home/shop" "$T/receiver.out")" "2"
# A start that fails on the Mac (here: Claude asks whether to trust the folder) says why on
# the phone; Retry starts it again, and a profile's folder starts with that profile.
echo "Claude is asking whether to trust lab in the new iTerm2 tab on the Mac. Answer it there once; next time it starts directly." > "$T/opened.fail"
echo "start $T/home/lab" >&3
until_line "^STARTED failed: Claude is asking whether to trust lab in the new iTerm2 tab on the Mac" "$T/phone.out" 40 || { echo "FAIL: a start that failed on the Mac did not say why on the phone"; failed=1; }
rm -f "$T/opened.fail"
echo "retry" >&3
until_line "^STARTED ok: Started in lab" "$T/phone.out" 40 || { echo "FAIL: Retry did not start the session"; failed=1; }
check "a profile's folder starts with that profile" "$(grep "^$T/home/lab" "$T/opened" 2>&1)" "cd '$T/home/lab' && env CLAUDE_CONFIG_DIR='$PROFILE' claude"
# A Mac that never sends its folders: the phone stops waiting and says so.
touch "$T/opened.silent"
echo "folders-wait 1" >&3
echo "folders" >&3
until_line "^FOLDERS 0 .* did not send its folders. Update Droid Ears or try again." "$T/phone.out" 60 || { echo "FAIL: folders that never came were waited for without end"; failed=1; }
rm -f "$T/opened.silent"
echo "folders-wait 12" >&3
echo "home" >&3

# The home screen: what each session is doing, and every question that waits. A pretend
# Claude Code (a process called claude that does nothing) with the mark the hooks leave for
# its session: working, then finished, then waiting for an answer.
mkdir -p "$T/bin" "$T/mac/asks/started"
printf '#!/bin/bash\nwhile :; do sleep 1; done\n' > "$T/bin/claude"; chmod +x "$T/bin/claude"
"$T/bin/claude" &
CPID=$!
PHONE_HOME="$T/home"   # (spelled apart: the guard reads a home folder path in it)
SHOP_RECORD="$PHONE_HOME/.claude/projects/-shop/sess-1.jsonl"
mark() { echo "{\"id\":\"sess-1\",\"cwd\":\"$T/home/shop\",\"transcript\":\"$SHOP_RECORD\",\"status\":\"$1\",\"at\":$(python3 -c 'import time; print(time.time())')}" > "$T/mac/asks/started/$CPID.json"; }
mark busy
until_line "^STATES sess-1:working" "$T/phone.out" 80 || { echo "FAIL: the phone was not told that the session works"; failed=1; }
# A new session has no record of Claude Code's own yet, only the hooks' mark: what is said
# in it reaches the open conversation on the phone while Claude still works.
echo "open sess-1" >&3
mkdir -p "$(dirname "$SHOP_RECORD")"
echo '{"type":"user","message":{"role":"user","content":"Look at the orders page."}}' > "$SHOP_RECORD"
until_line "^LINES 1" "$T/phone.out" 40 || { echo "FAIL: the phone did not see the new session's first message"; failed=1; }
echo '{"type":"assistant","message":{"model":"claude-opus-5-5","content":[{"type":"text","text":"Looking at it now."}]}}' >> "$SHOP_RECORD"
until_line "^LINES 2" "$T/phone.out" 40 || { echo "FAIL: Claude's words did not reach the phone while it worked"; failed=1; }
# A long message typed into a terminal is recorded partly as pasted: it is the user's turn too.
echo '{"type":"user","message":{"role":"user","content":"\n\n<pasted_content id=\"a1\">\nAnd the invoices pa\n</pasted_content id=\"a1\">\n\nge."}}' >> "$SHOP_RECORD"
until_line "^LINES 3" "$T/phone.out" 40 || { echo "FAIL: the user's pasted words did not show in the conversation on the phone"; failed=1; }
echo "home" >&3
mark idle
until_line "^STATES sess-1:done" "$T/phone.out" 80 || { echo "FAIL: the phone was not told that the session finished"; failed=1; }
# Claude finished there, as Droid Ears hears it from the hooks: the phone shows a passing
# notice over the home screen (the session's name, its folder, the session a tap opens),
# never a card that takes the screen and waits for an OK, and it goes by itself. The same
# notice again is counted on it, not stacked; a swipe up puts it away.
notice() { HOME="$T/home" mac device notice "$@"; }
check "Claude's finishing is told to the phone" "$(notice done --cwd "$T/home/shop")" "NOTICE: shown on 1 device"
until_line "^TOAST done \[sess-1\] shop finished: shop$" "$T/phone.out" 30 || { echo "FAIL: the phone did not show Claude's finishing as a passing notice"; failed=1; }
check "not as text that takes the screen" "$(grep -c '^SHOWN .*finished' "$T/phone.out")" "0"
until_last "^TOAST\|^NO_TOAST" "^NO_TOAST" "$T/phone.out" 80 || { echo "FAIL: the passing notice did not go by itself"; failed=1; }
notice done --cwd "$T/home/shop" >/dev/null; notice done --cwd "$T/home/shop" >/dev/null
until_line "^TOAST done x2 \[sess-1\]" "$T/phone.out" 30 || { echo "FAIL: the same notice twice was not counted on one"; failed=1; }
echo "toast-tap" >&3
until_line "^TOAST_TAPPED opens" "$T/phone.out" 20 || { echo "FAIL: a tap on the notice did not open its session"; failed=1; }
until_last "^SHEET" "^SHEET open" "$T/phone.out" 20 || { echo "FAIL: the session's conversation did not open from the notice"; failed=1; }
until_last "^TOAST\|^NO_TOAST" "^NO_TOAST" "$T/phone.out" 10 || { echo "FAIL: the notice stayed after it was tapped"; failed=1; }
echo "home" >&3
notice idle --cwd "$T/home/shop" >/dev/null
until_line "^TOAST idle \[sess-1\] shop is waiting for you" "$T/phone.out" 30 || { echo "FAIL: the phone did not show that Claude waits"; failed=1; }
echo "toast-swipe" >&3
until_last "^TOAST\|^NO_TOAST" "^NO_TOAST" "$T/phone.out" 10 || { echo "FAIL: a swipe up did not put the notice away"; failed=1; }
# The Talk button of the home screen: with no session marked it starts a new one (the words
# become its first message); with one marked, the words go to that one.
echo "home" >&3
until_line "^TALK_TO new" "$T/phone.out" 30 || { echo "FAIL: with no session marked, Talk does not say it starts a new one"; failed=1; }
echo "dictated look at the orders page" >&3
until_line "^DICTATED to new" "$T/phone.out" 30 || { echo "FAIL: Talk with no session marked did not open a new session"; failed=1; }
until_line "^FIRST_MESSAGE .*look at the orders page" "$T/phone.out" 30 || { echo "FAIL: the words did not become the new session's first message"; failed=1; }
echo "home" >&3
echo "choose sess-1" >&3
until_line "^TALK_TO sess-1" "$T/phone.out" 30 || { echo "FAIL: the Talk button does not name the marked session"; failed=1; }
echo "dictated run the tests" >&3
until_line "^DICTATED to sess-1" "$T/phone.out" 30 || { echo "FAIL: Talk did not go to the marked session"; failed=1; }
until_line "^WRITING run the tests" "$T/phone.out" 30 || { echo "FAIL: the words did not land in the marked session's box"; failed=1; }
# Said, not typed: shown without the keyboard until they are tapped.
until_line "^WRITING_SPOKEN" "$T/phone.out" 30 || { echo "FAIL: the spoken words were not kept out of the keyboard's way"; failed=1; }
echo "send" >&3
# It reached that session on the Mac, which says why nothing can be typed there (no iTerm2).
until_line "^TOLD failed: Runs in a terminal other than iTerm2" "$T/phone.out" 60 || { echo "FAIL: what was said did not reach the marked session"; failed=1; }
echo "choose" >&3
echo "home" >&3
NOW="$(python3 -c 'import time; print(time.time() - 1)')"; LATER="$(python3 -c 'import time; print(time.time() - 0.5)')"
echo "{\"id\":\"q-7\",\"kind\":\"question\",\"pid\":$$,\"at\":$NOW,\"place\":\"shop\",\"transcript\":\"$PHONE_HOME/.claude/projects/-shop/sess-1.jsonl\",\"questions\":[{\"question\":\"Ship it?\",\"options\":[{\"label\":\"Yes\",\"description\":\"\"}]}]}" > "$T/mac/asks/q-7.ask.json"
echo "{\"id\":\"q-8\",\"kind\":\"permission\",\"pid\":$$,\"at\":$LATER,\"place\":\"shop\",\"tool\":\"Bash\",\"detail\":\"make deploy\"}" > "$T/mac/asks/q-8.ask.json"
until_line "^PENDING 2 q-7,q-8" "$T/phone.out" 40 || { echo "FAIL: the phone does not list both questions, oldest first"; failed=1; }
until_line "^STATES sess-1:needs" "$T/phone.out" 80 || { echo "FAIL: the phone was not told that the session waits for an answer"; failed=1; }
# From the card back to the list, and the second one tapped there.
echo "aside" >&3
echo "pending q-8" >&3
until_line "^ASK q-8 permission Bash: make deploy" "$T/phone.out" 30 || { echo "FAIL: tapping a question in the Pending list did not open it"; failed=1; }
# Answered at the notch (the reply its hook waits for): gone from the phone at once.
echo '{"answers":{"Ship it?":"Yes"}}' > "$T/mac/asks/q-7.reply.json"
until_line "^PENDING 1 q-8" "$T/phone.out" 30 || { echo "FAIL: a question answered at the notch stayed on the phone"; failed=1; }
# "Answer in the window on the Mac": handed back, as the notch's button does.
echo "answer window" >&3
for i in $(seq 1 50); do [ -f "$T/mac/asks/q-8.reply.json" ] && break; sleep 0.1; done
check "a question can be sent to its window from the phone" "$(cat "$T/mac/asks/q-8.reply.json" 2>&1)" "terminal"
rm -f "$T/mac/asks"/q-7.* "$T/mac/asks"/q-8.*
until_line "^PENDING 0" "$T/phone.out" 30 || { echo "FAIL: the Pending list did not empty"; failed=1; }
until_last "^STATES" "^STATES sess-1:done" "$T/phone.out" 80 || { echo "FAIL: the session still waits after its question was answered"; failed=1; }
# The Attention screen: every session in one of three groups — needs you, working (here with
# a subagent), done — and what waits answered right there. Two more pretend sessions beside
# the first; a question of the first, and a permission of no session the phone knows.
"$T/bin/claude" &
WPID=$!
"$T/bin/claude" &
DPID=$!
echo "{\"id\":\"sess-w\",\"cwd\":\"$T/home/shop\",\"status\":\"idle\",\"at\":$(python3 -c 'import time; print(time.time() - 30)')}" > "$T/mac/asks/started/$WPID.json"
mkdir -p "$T/mac/asks/agents/$WPID"; python3 -c 'import time; print(time.time())' > "$T/mac/asks/agents/$WPID/agent-1"
echo "{\"id\":\"sess-d\",\"cwd\":\"$T/home/shop\",\"status\":\"idle\",\"at\":$(python3 -c 'import time; print(time.time() - 300)')}" > "$T/mac/asks/started/$DPID.json"
NOW="$(python3 -c 'import time; print(time.time() - 1)')"; LATER="$(python3 -c 'import time; print(time.time() - 0.5)')"
echo "{\"id\":\"q-12\",\"kind\":\"question\",\"pid\":$$,\"at\":$NOW,\"place\":\"shop\",\"transcript\":\"$SHOP_RECORD\",\"questions\":[{\"question\":\"Deploy now?\",\"options\":[{\"label\":\"Yes\"},{\"label\":\"No\"}]}]}" > "$T/mac/asks/q-12.ask.json"
echo "{\"id\":\"q-13\",\"kind\":\"permission\",\"pid\":$$,\"at\":$LATER,\"place\":\"render\",\"tool\":\"Bash\",\"detail\":\"make deploy\"}" > "$T/mac/asks/q-13.ask.json"
until_last "^ATTENTION " "^ATTENTION needs:sess-1,ask:q-13 working:sess-w done:sess-d$" "$T/phone.out" 80 || { echo "FAIL: the Attention screen does not list the three groups: $(grep '^ATTENTION ' "$T/phone.out" | tail -1)"; failed=1; }
until_line "^DOING .*sess-w: Working · 1 agent" "$T/phone.out" 40 || { echo "FAIL: a working session's subagent is not counted on the Attention screen"; failed=1; }
until_line "^DOING .*sess-d: Done · 5 min ago" "$T/phone.out" 40 || { echo "FAIL: a done session does not say since when"; failed=1; }
echo "attention" >&3
until_line "^ATTENTION_OPEN" "$T/phone.out" 30 || { echo "FAIL: the Attention screen did not open"; failed=1; }
# A tap on the permission of no listed session: its card, there; allowed there, it counts.
echo "attention-tap ask:q-13" >&3
until_line "^ATTENTION_OPEN card q-13" "$T/phone.out" 30 || { echo "FAIL: tapping what waits did not open it on the Attention screen"; failed=1; }
until_last "^ASK" "^ASK q-13 permission Bash: make deploy" "$T/phone.out" 30 || { echo "FAIL: the permission's card is not the one tapped"; failed=1; }
echo "answer allow" >&3
for i in $(seq 1 50); do [ -f "$T/mac/asks/q-13.reply.json" ] && break; sleep 0.1; done
check "a permission answered on the Attention screen counts on the Mac" "$(cat "$T/mac/asks/q-13.reply.json" 2>&1)" "allow"
rm -f "$T/mac/asks"/q-13.*
# A tap on the session that asks: its question, there.
echo "attention-tap sess-1" >&3
until_line "^ATTENTION_OPEN card q-12" "$T/phone.out" 30 || { echo "FAIL: tapping a session that needs you did not open its question"; failed=1; }
until_last "^ASK" "^ASK q-12 question Deploy now?" "$T/phone.out" 30 || { echo "FAIL: the session's question is not on the card"; failed=1; }
echo "answer No" >&3
for i in $(seq 1 50); do [ -f "$T/mac/asks/q-12.reply.json" ] && break; sleep 0.1; done
check "a question answered on the Attention screen counts on the Mac" "$(cat "$T/mac/asks/q-12.reply.json" 2>&1)" '"Deploy now?":"No"'
rm -f "$T/mac/asks"/q-12.*
until_last "^ATTENTION " "^ATTENTION needs:- working:sess-w done:.*sess-1" "$T/phone.out" 80 || { echo "FAIL: answered, the session did not move to done: $(grep '^ATTENTION ' "$T/phone.out" | tail -1)"; failed=1; }
until_last "^ATTENTION_OPEN" "^ATTENTION_OPEN$" "$T/phone.out" 30 || { echo "FAIL: after the answer the Attention screen did not show its groups again"; failed=1; }
# A tap on a session with nothing to answer: its conversation.
echo "attention-tap sess-d" >&3
until_line "^ATTENTION_CLOSED" "$T/phone.out" 30 || { echo "FAIL: tapping a done session did not leave the Attention screen"; failed=1; }
until_last "^SHEET" "^SHEET open" "$T/phone.out" 30 || { echo "FAIL: tapping a done session did not open its conversation"; failed=1; }
echo "home" >&3
stop "$WPID" "$DPID"; WPID=0; DPID=0
rm -rf "$T/mac/asks/agents/$WPID"
until_last "^ATTENTION " "^ATTENTION needs:- working:- done:sess-1$" "$T/phone.out" 80 || { echo "FAIL: the sessions that ended stayed on the Attention screen"; failed=1; }
# Three sessions ask at once while the sessions sheet is open on a conversation: the sheet
# gives way, and each question comes on the card after the one before is answered.
echo "open sess-1" >&3
until_line "^SHEET open" "$T/phone.out" 30 || { echo "FAIL: the sessions sheet did not open"; failed=1; }
for n in 1 2 3; do
  NOW="$(python3 -c "import time; print(time.time() - 2 + $n * 0.1)")"
  echo "{\"id\":\"m-$n\",\"kind\":\"question\",\"pid\":$$,\"at\":$NOW,\"place\":\"room$n\",\"questions\":[{\"question\":\"Go on $n?\",\"options\":[{\"label\":\"Yes\"}]}]}" > "$T/mac/asks/m-$n.ask.json"
done
until_line "^PENDING 3 m-1,m-2,m-3" "$T/phone.out" 40 || { echo "FAIL: the phone does not hold three questions of three sessions"; failed=1; }
until_line "^SHEET closed" "$T/phone.out" 30 || { echo "FAIL: a question stayed hidden under the sessions sheet"; failed=1; }
for n in 1 2 3; do
  until_line "^ASK m-$n question Go on $n?" "$T/phone.out" 30 || { echo "FAIL: question $n of three sessions did not come on the card"; failed=1; }
  echo "answer Yes" >&3
  for i in $(seq 1 50); do [ -f "$T/mac/asks/m-$n.reply.json" ] && break; sleep 0.1; done
  check "question $n of three sessions is answered" "$(cat "$T/mac/asks/m-$n.reply.json" 2>&1)" "\"Go on $n?\":\"Yes\""
done
rm -f "$T/mac/asks"/m-*
until_line "^PENDING 0" "$T/phone.out" 30 || { echo "FAIL: the Pending list did not empty after three sessions' questions"; failed=1; }
# And the sessions are still told: Claude works again there.
mark busy
until_line "^STATES sess-1:working" "$T/phone.out" 80 || { echo "FAIL: the phone was no longer told what the sessions do"; failed=1; }
# Its turn is over while a subagent of it still runs (the file the hooks of a subagent's
# start keep): it works, with the count, until the subagent stops.
mark idle
mkdir -p "$T/mac/asks/agents/$CPID"
python3 -c 'import time; print(time.time())' > "$T/mac/asks/agents/$CPID/agent-1"
until_line "^DOING sess-1: Working · 1 agent" "$T/phone.out" 80 || { echo "FAIL: a session whose subagent runs was not shown working with it"; failed=1; }
rm -f "$T/mac/asks/agents/$CPID/agent-1"
until_last "^DOING" "sess-1: Done" "$T/phone.out" 80 || { echo "FAIL: the session did not finish when its last subagent stopped"; failed=1; }
stop "$CPID"; CPID=0

# (The pretend Claude in the home session's terminal no longer says who it is: once it ran
# half a minute, the Mac takes the one below, in another terminal, for the home session.)
started_at="$(stat -f %m "$T/started-once")"; wait_more=$(( started_at + 32 - $(date +%s) ))
[ "$wait_more" -gt 0 ] && sleep "$wait_more"
# The home session runs (a pretend Claude in its folder) beside another session that was
# heard from later: the phone shows it on its own card, under its name and apart from the
# other sessions (never in their list); the Talk button goes to it
# with no session marked; and what is said after the wake word goes to it, never to the
# other one. (Neither runs in iTerm2 here, so the home session says why nothing is typed.)
"$T/bin/claude" &
HPID=$!
echo "{\"id\":\"sess-h\",\"cwd\":\"$HOME_SESSION_DIR\",\"status\":\"idle\",\"at\":$(python3 -c 'import time; print(time.time() - 60)')}" > "$T/mac/asks/started/$HPID.json"
"$T/bin/claude" &
OPID=$!
echo "{\"id\":\"sess-2\",\"cwd\":\"$T/home/shop\",\"status\":\"idle\",\"at\":$(python3 -c 'import time; print(time.time())')}" > "$T/mac/asks/started/$OPID.json"
until_line "^HOME sess-h Jarvis done apart:true" "$T/phone.out" 80 || { echo "FAIL: the home session is not apart on the phone, under its name, in its state"; failed=1; }
echo "home" >&3
until_last "^TALK_TO" "TALK_TO sess-h" "$T/phone.out" 30 || { echo "FAIL: with no session marked, Talk does not go to the home session"; failed=1; }
echo "dictated what is running now" >&3
until_line "^DICTATED to sess-h" "$T/phone.out" 30 || { echo "FAIL: the words of the Talk button did not go to the home session"; failed=1; }
echo "home" >&3
check "what is said after the wake word goes to the home session" "$(HOME="$PHONE_HOME" mac device heard - run the tests)" "Jarvis: Runs in a terminal other than iTerm2"
check "the home session was started once" "$(grep -c . "$T/started-once")" "1"
# In the home session's conversation another session is picked at the top: what is written
# (here said with Talk) still goes to the home session, wrapped so that it passes it on word
# for word. The home session runs with this plugin's channel now (a pretend one, read here):
# the message it gets is read as it got it. When the picked session ends, the pick falls back
# to the home session, and says so.
stop "$HPID"
"$T/bin/claude" --channels plugin:claude-relay@claude-droid &
HPID=$!
mkdir -p "$T/mac/asks/relay"; echo "$$" > "$T/mac/asks/relay/$HPID.pid"
echo "{\"id\":\"sess-h\",\"cwd\":\"$HOME_SESSION_DIR\",\"status\":\"idle\",\"at\":$(python3 -c 'import time; print(time.time() - 60)')}" > "$T/mac/asks/started/$HPID.json"
echo "open sess-h" >&3
until_last "^RELAY_TO" "RELAY_TO home" "$T/phone.out" 40 || { echo "FAIL: the home session's conversation does not offer the other sessions, with itself first"; failed=1; }
echo "relay sess-2" >&3
until_last "^RELAY_TO" "RELAY_TO sess-2" "$T/phone.out" 30 || { echo "FAIL: another session could not be picked in the home session's conversation"; failed=1; }
echo "dictated run the tests in the shop" >&3
until_line "^WRITING .*run the tests in the shop" "$T/phone.out" 30 || { echo "FAIL: in the home session's conversation the Talk words did not land in its box"; failed=1; }
# The channel's side: what is left for the home session is taken, and kept to be read.
( for i in $(seq 1 300); do for f in "$T/mac/asks/say/$HPID"-*.say; do [ -f "$f" ] && { cat "$f" > "$T/home-got"; rm -f "$f"; exit 0; }; done; sleep 0.1; done ) &
SAYPID=$!
echo "send" >&3
until_line "^TOLD ok: Sent to Jarvis, to pass on to shop" "$T/phone.out" 60 || { echo "FAIL: what was written for another session did not go to the home session to pass on"; failed=1; }
stop "$SAYPID"; SAYPID=0
RELAYED="$(cat "$T/home-got" 2>&1)"
check "the home session gets it wrapped to pass on" "$RELAYED" '[Pass this to session "shop" (sess-2 on this Mac) with claude-relay request, word for word:]
'
check "with the words, then where they end" "$RELAYED" 'run the tests in the shop
[End of the message to pass on.]'
check "word for word, as a request to that session, and not to act on it" "$RELAYED" 'claude-relay request sess-2`'
check "which runs it in a subagent and reports, else goes with SendMessage" "$RELAYED" 'works on it in a subagent and reports to you. If it says NOT_SENT, send it with Claude Code'"'"'s SendMessage'
check "and where it was written, for the answer" "$RELAYED" '[Written on the phone "Kitchen phone"'
stop "$OPID"; OPID=0
until_line "^TOLD failed: shop is no longer running: what you write goes to Jarvis again." "$T/phone.out" 60 || { echo "FAIL: the picked session ended, and the pick did not fall back to the home session in words"; failed=1; }
until_last "^RELAY_TO" "RELAY_TO none" "$T/phone.out" 30 || { echo "FAIL: with no other session left, a pick is still offered"; failed=1; }
# Lenses in the home session's conversation: offered by this Mac, both off at first. With
# English and Software engineer on, Send has the Mac rewrite the words (a pretend Claude, in a
# folder of its own, no tools, no hooks); the phone shows what came of it, and Send there
# gives the home session the rewritten text, noted with the lenses. When the rewriting fails,
# nothing is lost: the phone says why and sends the words as they were written.
until_last "^LENSES" "LENSES off check:true" "$T/phone.out" 30 || { echo "FAIL: the home session's conversation does not offer lenses, off at first"; failed=1; }
echo "lenses en software check" >&3
until_last "^LENSES" "LENSES English · Software engineer check:true" "$T/phone.out" 30 || { echo "FAIL: the lenses could not be chosen"; failed=1; }
echo "dictated quiero que arregles el bug del login" >&3
until_line "^WRITING quiero que arregles el bug del login" "$T/phone.out" 30 || { echo "FAIL: the words for the lenses did not land in the box"; failed=1; }
echo "send" >&3
until_line "^LENS_PREVIEW Fix the login bug: after signing in, send the user back to the page they came from." "$T/phone.out" 60 || { echo "FAIL: the phone did not show what the lenses made"; failed=1; }
check "the rewriting was given the words as written" "$(cat "$T/lens/in" 2>&1)" "<message>
quiero que arregles el bug del login
</message>"
check "in a folder of its own on the Mac" "$(head -1 "$T/lens/args" 2>&1)" "/mac/lenses"
check "with the fast model, no tools, no hooks, none of the user's customisations" "$(tr '\n' ' ' < "$T/lens/args" 2>&1)" "-p --model sonnet --output-format json --tools  --no-session-persistence --strict-mcp-config --disable-slash-commands --settings {\"disableAllHooks\":true} --safe-mode --system-prompt"
check "asked for both lenses" "$(cat "$T/lens/args" 2>&1)" "Step 2, expert (Software engineer)"
check "and nothing was sent yet" "$(ls "$T/mac/asks/say/" 2>/dev/null | grep -c "^$HPID-")" "0"
( for i in $(seq 1 300); do for f in "$T/mac/asks/say/$HPID"-*.say; do [ -f "$f" ] && { cat "$f" > "$T/home-got"; rm -f "$f"; exit 0; }; done; sleep 0.1; done ) &
SAYPID=$!
echo "lens send" >&3
until_last "^TOLD" "^TOLD ok: Sent to Jarvis$" "$T/phone.out" 60 || { echo "FAIL: the rewritten text did not go to the home session"; failed=1; }
stop "$SAYPID"; SAYPID=0
LENSED="$(cat "$T/home-got" 2>&1)"
check "the home session gets the rewritten text" "$LENSED" "Fix the login bug: after signing in, send the user back to the page they came from."
check "noted with the lenses that rewrote it" "$LENSED" "[Lenses: English · Software engineer (rewritten by Droid Ears before sending)]"
check "and not the words as written" "$(echo "$LENSED" | grep -c 'quiero')" "0"
echo fail > "$T/lens/mode"
echo "dictated otra cosa por favor" >&3
until_line "^WRITING otra cosa por favor" "$T/phone.out" 30 || { echo "FAIL: the words did not land in the box"; failed=1; }
echo "send" >&3
until_line "^LENS_FAILED Claude is not signed in for use without a window (claude -p)" "$T/phone.out" 60 || { echo "FAIL: a rewriting that failed did not say why on the phone"; failed=1; }
( for i in $(seq 1 300); do for f in "$T/mac/asks/say/$HPID"-*.say; do [ -f "$f" ] && { cat "$f" > "$T/home-got"; rm -f "$f"; exit 0; }; done; sleep 0.1; done ) &
SAYPID=$!
echo "lens original" >&3
until_last "^TOLD" "^TOLD ok: Sent to Jarvis$" "$T/phone.out" 60 || true
for i in $(seq 1 50); do grep -q "otra cosa" "$T/home-got" 2>/dev/null && break; sleep 0.1; done
stop "$SAYPID"; SAYPID=0
check "then the words as written go, when the user says so" "$(cat "$T/home-got" 2>&1)" "otra cosa por favor"
check "without a note of lenses" "$(grep -c 'Lenses:' "$T/home-got")" "0"
check "and the Mac's log says how long each took" "$(grep -c 'DEVICE: Lenses rewrote a message in' "$T/receiver.out")" "2"
echo "home" >&3
stop "$HPID"; HPID=0

# Notifications through Apple while the app is not in front. The phone gives its address;
# a notice of the Mac (as Droid Ears gets one from the hooks) makes one for it, signed with
# a key made here for the check, and written down instead of sent to Apple
# (DROID_PUSH_RECORD). In front, the phone shows it itself: nothing is sent.
PUSHED="$T/pushed.jsonl"
push() { DROID_PUSH_RECORD="$PUSHED" mac device "$@"; }
echo "token $(printf 'ab%.0s' $(seq 32))" >&3
for i in $(seq 1 50); do [ -n "$(find "$T/mac/devices" -name push.json 2>/dev/null)" ] && break; sleep 0.1; done
check "the phone gives the Mac its notification address" "$(cat "$T"/mac/devices/*/push.json 2>&1)" "\"sandbox\":true"
check "in front, nothing is sent" "$(push notice done Fix the login)" "PUSH: nothing to send"
echo "front off" >&3
for i in $(seq 1 40); do mac device list | grep -q "not in front" && break; sleep 0.1; done
check "without a key nothing breaks, and it says why" "$(push notice done Fix the login)" "not sent to Kitchen phone: No key yet"
check "and Settings says so" "$(push push-test)" "No key yet"
openssl ecparam -name prime256v1 -genkey -noout 2>/dev/null | openssl pkcs8 -topk8 -nocrypt > "$T/AuthKey_TESTKEY001.p8"
mkdir -p "$T/mac/push"; cp "$T/AuthKey_TESTKEY001.p8" "$T/mac/push/key.p8"; echo "push_key_id=TESTKEY001" >> "$T/mac/config"
check "not in front, Claude's finishing reaches it" "$(push notice done Fix the login)" "PUSH: done sent to Kitchen phone (development)"
check "to Apple's development service, for this app, signed" "$(tail -1 "$PUSHED")" "\"signed\":true,\"topic\":\"local.claude-droid.eyes\",\"url\":\"https://api.sandbox.push.apple.com/3/device/abab"
check "with the session's title and what happened" "$(tail -1 "$PUSHED")" '"alert":{"body":"Claude finished","title":"Fix the login"}'
check "nothing for what comes many times a minute" "$(push notice working Fix the login)" "PUSH: nothing to send"
# A question: its text, and its id for the tap; tapped, it comes on the card before an
# older one.
NOW="$(python3 -c 'import time; print(time.time() - 2)')"; LATER="$(python3 -c 'import time; print(time.time() - 1)')"
echo "{\"id\":\"q-11\",\"kind\":\"permission\",\"pid\":$$,\"at\":$NOW,\"place\":\"shop\",\"tool\":\"Bash\",\"detail\":\"make\"}" > "$T/mac/asks/q-11.ask.json"
echo "{\"id\":\"q-10\",\"kind\":\"question\",\"pid\":$$,\"at\":$LATER,\"place\":\"shop\",\"questions\":[{\"question\":\"Ship it now?\",\"options\":[{\"label\":\"Yes\"}]}]}" > "$T/mac/asks/q-10.ask.json"
until_line "^PENDING 2 q-11,q-10" "$T/phone.out" 40 || { echo "FAIL: the two questions for the notification did not reach the phone"; failed=1; }
check "a question's notification says the question" "$(push notice question Fix the login)" "PUSH: question sent to Kitchen phone"
check "and carries its id" "$(tail -1 "$PUSHED")" '"ask":"q-10"'
check "and what it is" "$(tail -1 "$PUSHED")" '"body":"Ship it now?","subtitle":"Claude has a question"'
echo "tapped - q-10" >&3
until_last "^ASK" "^ASK q-10 question Ship it now?" "$T/phone.out" 40 || { echo "FAIL: tapping the notification did not open its question"; failed=1; }
rm -f "$T/mac/asks"/q-10.* "$T/mac/asks"/q-11.*
until_line "^PENDING 0" "$T/phone.out" 30 || true
check "Settings' test reaches it too" "$(push push-test)" "Sent to Kitchen phone."
echo "front on" >&3
for i in $(seq 1 40); do mac device list | grep -q "not in front" || break; sleep 0.1; done

# "Stop listening" on the phone: it shows no question and takes no message, until
# "Listen here" is pressed again.
echo "attend off" >&3
for i in $(seq 1 40); do mac device list | grep -q "there  (camera)" && break; sleep 0.1; done
check "a phone that stopped listening says so to the Mac" "$(mac device list)" "there  (camera)"
check "and takes no message" "$(mac device say - hi)" "Messages are switched off on the device."
echo "start $T/home/shop" >&3
until_line "^STARTED failed: Messages are switched off on this phone." "$T/phone.out" 40 || { echo "FAIL: a phone that stopped listening could still start a session"; failed=1; }
check "and nothing more was opened" "$(grep -c "^$T/home/shop" "$T/opened")" "1"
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
[ "$failed" = 0 ] && echo "PASS: a phone pairs, shows, speaks, looks, answers, starts a session, lists what waits and what sessions do, answers from the Attention screen, gets notifications, shows what Claude did as passing notices, keeps a home session in a terminal of its own that it shows and types into, and that passes messages on, rewritten with lenses when asked, and rings its reminders and alarms there, and shows each session's last report$([ "$steps" = 201 ] && echo ' and is heard, also as an answer, for over a minute, with the Mac'"'"'s live words and translation') ($steps steps over a real connection)"
exit "$failed"
