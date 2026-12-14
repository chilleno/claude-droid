#!/bin/bash
# Droid Link's whole job, for real, on this computer, with exactly what Droid Link carries:
# its own program and `claude-relay`. Two folders stand for two computers. On the one where
# Claude runs, a hook asks for a permission through `claude-relay`; Droid Link's program
# hands it to the other, where it is answered; the answer comes back to the hook. Then a
# notice goes the same way. And nothing of a droid is started on the way.
#
# usage: tests/link-e2e.sh CLAUDE_PHONES CLAUDE_RELAY LINK [-v]
#        R2 only plays the Mac that answers (a receiver without the app).
set -u
R="$1"; C="$2"; L="$3"; VERBOSE="${4:-}"
T="$(mktemp -d -t link-e2e)"
failed=0; RPID=0; LPID=0; APID=0; CPID=0; VPID=0; FPID=0
# Only what was started is stopped: a 0 here would stop this script's whole group.
stop() { local pid; for pid in "$@"; do [ "$pid" -gt 1 ] && kill "$pid" 2>/dev/null && wait "$pid" 2>/dev/null; done; }
trap 'stop $RPID $LPID $APID $FPID $CPID $VPID; rm -rf "$T"' EXIT
mkdir -p "$T/mac/asks" "$T/other/asks/relay" "$T/user/.claude/sessions" "$T/machome" "$T/bin"
printf 'remote_receive=on\n' > "$T/mac/config"
until_line() { local i; for i in $(seq 1 "${3:-80}"); do grep -q "$1" "$2" 2>/dev/null && return 0; sleep 0.1; done; return 1; }
check() { case "$2" in *"$3"*) [ -n "$VERBOSE" ] && echo "  ok: $1"; return 0 ;; esac; echo "FAIL: $1 — wanted \"$3\", got: $2"; failed=1; }
servers_before="$(pgrep -f '(r2|droid-server) serve' | wc -l | tr -d ' ')"

# The Mac that answers.
DROID_HOME="$T/mac" "$R" remote receive 0 > "$T/receiver.out" 2>&1 &
RPID=$!
until_line "^CODE" "$T/receiver.out" || { echo "FAIL: the receiver did not start"; exit 1; }
PORT="$(awk '/^PORT/{print $2}' "$T/receiver.out")"; CODE="$(awk '/^CODE/{print $2}' "$T/receiver.out")"

# The other computer: paired with claude-relay, Droid Link's program handing on.
check "the other computer pairs with claude-relay" "$(DROID_HOME="$T/other" "$C" remote pair "127.0.0.1:$PORT" "$CODE")" "PAIRED"
# Two Claude Code sessions run there (made up: a program called claude that waits, and the
# record Claude Code keeps of it, in a home of their own so that no real session is ever
# seen or written to). One was started with this plugin's channel, and its channel runs;
# the other has none and runs where nothing can be typed.
printf '#!/bin/bash\nsleep 600 & s=$!\ntrap "kill $s; exit 0" TERM\nwait\n' > "$T/bin/claude"; chmod +x "$T/bin/claude"
"$T/bin/claude" --channels plugin:claude-relay@claude-droid & CPID=$!
"$T/bin/claude" & VPID=$!
record() { printf '{"pid":%s,"sessionId":"%s","cwd":"/tmp/shop","name":"%s","entrypoint":"cli","status":"idle","updatedAt":%s000}' "$1" "$2" "$3" "$(date +%s)" > "$T/user/.claude/sessions/$1.json"; }
record "$CPID" e2e-chan-1 "With a channel"; record "$VPID" e2e-view-2 "Without one"
# Its channel: takes what is left for its session, as `claude-relay channel` does.
( while :; do for f in "$T/other/asks/say/$CPID"-*.say; do [ -f "$f" ] && { cat "$f" >> "$T/channel.got"; echo >> "$T/channel.got"; rm -f "$f"; }; done; sleep 0.1; done ) & FPID=$!
echo "$FPID" > "$T/other/asks/relay/$CPID.pid"
# The Mac's Sessions window is open: the sessions are told every few seconds.
touch "$T/mac/sessions-watched"
DROID_HOME="$T/other" HOME="$T/user" "$L" --headless > "$T/link.out" 2>&1 &
LPID=$!
until_line "^TO " "$T/link.out" 50 || { echo "FAIL: Droid Link's program did not start"; cat "$T/link.out"; exit 1; }

# A permission, asked by a hook.
# Started from a shell that goes away at once, so that it has no Claude above it: a hook
# that finds itself inside the Claude app leaves the question to that app, and this check
# is often run from inside Claude.
echo '{"hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{"command":"ls -la"},"cwd":"/tmp/shop","session_id":"s-1"}' > "$T/hook.in"
( DROID_HOME="$T/other" TERM_PROGRAM= LC_TERMINAL= "$C" ask permission < "$T/hook.in" > "$T/hook.out" 2>"$T/hook.err" & )
ask=""
for i in $(seq 1 60); do ask="$(ls "$T/mac/asks" 2>/dev/null | sed -n 's/\.ask\.json$//p' | head -1)"; [ -n "$ask" ] && break; sleep 0.1; done
check "the question arrives on the Mac that answers" "$(cat "$T/mac/asks/$ask.ask.json" 2>&1)" '"tool":"Bash"'
check "and says it comes from another computer" "$(cat "$T/mac/asks/$ask.ask.json" 2>&1)" '"remote":true'
# The app's part there: it shows it, the user allows it.
: > "$T/mac/asks/$ask.seen"; sleep 0.3
printf '"allow"' > "$T/mac/asks/$ask.reply.json"
for i in $(seq 1 60); do [ -s "$T/hook.out" ] && break; sleep 0.1; done
check "the answer comes back to the hook" "$(cat "$T/hook.out")" 'allow'

# A notice.
echo '{"hook_event_name":"Stop","cwd":"/tmp/shop","session_id":"s-1"}' | DROID_HOME="$T/other" "$C" hook done
for i in $(seq 1 50); do [ -s "$T/mac/mac-sounds.queue" ] && break; sleep 0.1; done
check "a notice reaches the Mac that answers" "$(cat "$T/mac/mac-sounds.queue" 2>&1)" '"event":"done"'

# A message from the Mac for a session there: Droid Link gives it to that session's channel.
mac() { DROID_HOME="$T/mac" HOME="$T/machome" "$C" "$@"; }
for i in $(seq 1 100); do mac sessions | grep -q e2e-chan-1 && break; sleep 0.2; done
listed="$(mac sessions)"
check "the Mac hears of the sessions there" "$listed" "e2e-chan-1"
check "and that one takes a message through its channel" "$(echo "$listed" | grep -A1 e2e-chan-1)" "through its channel on"
check "and that the other is view only, and why" "$(echo "$listed" | grep -A1 e2e-view-2)" "View only"
touch "$T/mac/sessions-watched"
check "a message sent on the Mac goes" "$(mac say e2e-chan-1 'Run the tests, please.')" "SENT: to e2e-chan-1"
check "and that session's channel there took it" "$(cat "$T/channel.got" 2>&1)" "Run the tests, please."
check "one that takes none is refused on the Mac, with why" "$(mac say e2e-view-2 'hello')" "NOT_SENT: On "
check "and nothing was left there for it" "$(ls "$T/other/asks/say" 2>/dev/null | grep -c "^$VPID-" | tr -d ' ')" "0"

# Nothing of a droid: no server is asked for, and none was started.
check "a session start asks for no droid server" "[$(echo '{"hook_event_name":"SessionStart","cwd":"/tmp/shop"}' | DROID_HOME="$T/other" "$C" hook session-start)]" "[]"
printf 'droid=on\nautostart=on\n' >> "$T/other/config"
check "not even with a droid switched on in the settings file" "[$(echo '{"hook_event_name":"SessionStart","cwd":"/tmp/shop"}' | DROID_HOME="$T/other" "$C" hook session-start)]" "[]"
check "no droid server was started" "$(pgrep -f '(r2|droid-server) serve' | wc -l | tr -d ' ')" "$servers_before"
check "nothing of a droid was left in its folder" "$(ls "$T/other" | grep -cE 'server.log|macros.json|bluetooth' | tr -d ' ')" "0"

[ -n "$VERBOSE" ] && { echo "--- Droid Link's program said"; cat "$T/link.out"; echo "--- the hook got"; cat "$T/hook.out"; }
[ "$failed" = 0 ] && echo "PASS: Droid Link hands a question and a notice on with only its own two programs, gives a message from the Mac to a session there, and starts nothing of a droid (16 steps)"
exit "$failed"
