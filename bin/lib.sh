# Shared by the programs in this folder (droidctl, earsctl, phonectl, build): where things
# are, the settings file, and the droid's own program. Sourced, never run. Each program has
# one job; what they have in common is only this.
#
# Everything is kept in one folder: $DROID_HOME, default ~/.claude-droid.

# The project was called droid-depot before: its folder is moved to the new name the first
# time, and a link is left at the old place so that older sessions keep working.
if [ -z "${DROID_HOME:-}" ] && [ -d "$HOME/.droid-depot" ] && [ ! -L "$HOME/.droid-depot" ] && [ ! -e "$HOME/.claude-droid" ]; then
  mv "$HOME/.droid-depot" "$HOME/.claude-droid" 2>/dev/null && ln -s "$HOME/.claude-droid" "$HOME/.droid-depot"
fi
HOME_DIR="${DROID_HOME:-$HOME/.claude-droid}"
# The move could not be made: the old folder as it is.
if [ -z "${DROID_HOME:-}" ] && [ ! -e "$HOME_DIR" ] && [ -d "$HOME/.droid-depot" ]; then HOME_DIR="$HOME/.droid-depot"; fi
PORT="${DROID_PORT:-8377}"
BASE="http://127.0.0.1:$PORT"
BIN="$HOME_DIR/bin/droid-server"
LOG="$HOME_DIR/server.log"
PIDFILE="$HOME_DIR/server.pid"
CONFIG="$HOME_DIR/config"
BLOCKED="$HOME_DIR/bluetooth-blocked"
EARS="$HOME_DIR/bin/ears"
EARS_LOG="$HOME_DIR/ears.log"
EARS_PID="$HOME_DIR/ears.pid"
# The ready-built droid program shipped with the plugin; one built from source otherwise.
PREBUILT="$ROOT/bin/prebuilt/droid-server"
# It was called r2 before: the old copy goes.
[ -f "$HOME_DIR/bin/r2" ] && rm -f "$HOME_DIR/bin/r2"
# Droid Ears as an app.
APP="${DROID_APP:-$HOME/Applications/Droid Ears.app}"
APP_ID="local.claude-droid.ears"
EVENTS="done yes no permission question idle hello goodbye connect prompt error agent-start agent-done compact working listening heard unheard"

# What a Claude Code session, or the terminal it runs in, puts in the environment of the
# programs it runs: names that begin with SESSION_PREFIXES, and SESSION_NAMES. An app started
# with them (`open` hands the caller's environment to the app) hands them on to everything it
# starts: an iTerm2 that Droid Ears started then gave them to every tab, and Claude Code
# there took itself for a part of that session. The same list as relay-core's
# starting::SESSION_PREFIXES and SESSION_NAMES (a test there holds them together).
SESSION_PREFIXES="CLAUDE ITERM_ TERM_PROGRAM LC_TERMINAL"
SESSION_NAMES="AI_AGENT ANTHROPIC_BASE_URL API_TIMEOUT_MS BUN_CONFIG_CONNECT_ATTEMPT_DELAY_MS BUN_ENABLE_CRASH_REPORTING COREPACK_ENABLE_AUTO_PIN DISABLE_AUTOUPDATER DISABLE_MICROCOMPACT GIT_EDITOR MCP_CONNECTION_NONBLOCKING MCP_SERVER_CONNECTION_BATCH_SIZE MallocNanoZone NODE_USE_SYSTEM_CA NoDefaultCurrentDirectoryInExePath PYTHONDONTWRITEBYTECODE USE_LOCAL_OAUTH USE_STAGING_OAUTH TERM_SESSION_ID COLORTERM"

# Whether NAME is one of those.
from_a_session() {
  local p
  for p in $SESSION_PREFIXES; do case "$1" in "$p"*) return 0 ;; esac; done
  case " $SESSION_NAMES " in *" $1 "*) return 0 ;; esac
  return 1
}

# Those of them this program has, one a line.
session_variables() {
  local name
  for name in $(compgen -e); do from_a_session "$name" && echo "$name"; done
  return 0
}

# Run a program without them: without_session PROGRAM ARGS...
without_session() {
  local unset=() name
  for name in $(session_variables); do unset+=(-u "$name"); done
  env ${unset[@]+"${unset[@]}"} "$@"
}

# Open an app as the Dock would: with the login session's environment (launchd's) and
# nothing of the caller's, but for this project's own settings (DROID_*). Anything else
# `open` would hand over — a Claude Code session's names, a terminal's — the app would pass
# on to all it starts. open_clean OPEN-ARGUMENTS...
open_clean() {
  local keep=() name
  for name in $(compgen -e); do case "$name" in DROID_*) keep+=("$name=${!name}") ;; esac; done
  env -i ${keep[@]+"${keep[@]}"} /usr/bin/open "$@"
}

cfg() {  # cfg KEY DEFAULT
  local value=""
  [ -f "$CONFIG" ] && value="$(grep -m1 "^$1=" "$CONFIG" | cut -d= -f2)"
  echo "${value:-$2}"
}

set_cfg() {  # set_cfg KEY VALUE
  mkdir -p "$HOME_DIR"
  local other
  other="$(grep -v "^$1=" "$CONFIG" 2>/dev/null)"
  { [ -n "$other" ] && echo "$other"; echo "$1=$2"; } >"$CONFIG"
}

find_cargo() {
  # A toolchain of our own, kept with the build folders and outside the plugin folder (which
  # is copied whole on every plugin install).
  if [ -x "$HOME_DIR/rust/cargo/bin/cargo" ]; then
    export RUSTUP_HOME="$HOME_DIR/rust/rustup" CARGO_HOME="$HOME_DIR/rust/cargo"
    CARGO="$CARGO_HOME/bin/cargo"
  elif command -v cargo >/dev/null 2>&1; then
    CARGO="$(command -v cargo)"
  else
    return 1
  fi
  # Built programs hold the paths of their sources. Without this, the ready-built server
  # would carry the builder's home folder (and so their user name) into the repo.
  case "${RUSTFLAGS:-}" in *remap-path-prefix*) ;; *) export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }--remap-path-prefix=$HOME=~" ;; esac
}

build() {
  mkdir -p "$HOME_DIR/bin"
  if ! find_cargo; then
    if [ -x "$PREBUILT" ]; then
      echo "using the ready-built droid server (no Rust here to build it from source)"
      cp "$PREBUILT" "$BIN.new" && mv "$BIN.new" "$BIN"
      return 0
    fi
    echo "NEED_RUST: no ready-built droid server for this Mac, and building it needs Rust (https://rustup.rs)."
    return 5
  fi
  echo "building the droid server (first run or after an update, about a minute)..."
  if (cd "$ROOT/core" && CARGO_TARGET_DIR="$HOME_DIR/build-core" MACOSX_DEPLOYMENT_TARGET=14.0 \
        nice -n 10 "$CARGO" build --release -p droid-server >"$HOME_DIR/build.log" 2>&1); then
    cp "$HOME_DIR/build-core/release/droid-server" "$BIN.new" && mv "$BIN.new" "$BIN"
  else
    echo "BUILD_FAILED: see $HOME_DIR/build.log"
    tail -5 "$HOME_DIR/build.log"
    return 5
  fi
}

# Up to date when no source file of the core is newer than the built server. Without Rust
# the ready-built server is the source.
ensure_built() {
  if [ -x "$BIN" ]; then
    if find_cargo; then
      [ -z "$(find "$ROOT/core" -type f -newer "$BIN" -not -path '*/target/*' 2>/dev/null | head -1)" ] && return 0
    else
      [ ! "$PREBUILT" -nt "$BIN" ] && return 0
    fi
  fi
  build
}

# The droid program, without building anything: hooks must be fast.
droid_server() {
  local program="$BIN"
  # After an update the ready-built program is newer than the one built or copied earlier.
  if [ -x "$PREBUILT" ] && { [ ! -x "$BIN" ] || [ "$PREBUILT" -nt "$BIN" ]; }; then program="$PREBUILT"; fi
  [ -x "$program" ] || return 0
  DROID_HOME="$HOME_DIR" DROID_PORT="$PORT" "$program" "$@"
}

# Play the reaction for an event, unless reactions are off or this one is muted.
send_event() { droid_server event "$1" >/dev/null 2>&1; }

# Tell the server Claude is busy for the next $1 seconds ($2 = "force": even right after a
# turn ended).
keep_working() { droid_server working "$1" "${2:-}" >/dev/null 2>&1; }

# The Droid Ears app (not the terminal ears) is running.
app_running() { [ -f "$EARS_PID" ] && ps -p "$(cat "$EARS_PID")" -o command= 2>/dev/null | grep -q "Droid Ears.app"; }

ears_running() { [ -f "$EARS_PID" ] && ps -p "$(cat "$EARS_PID")" -o command= 2>/dev/null | grep -q "ears run\|Droid Ears.app"; }

app_installed() { [ -x "$APP/Contents/MacOS/Droid Ears" ]; }

# Wait for the ears to say they are ready (the log is theirs).
wait_ears_ready() {
  local i=0
  while [ "$i" -lt 40 ]; do
    grep -q "EARS READY" "$EARS_LOG" 2>/dev/null && return 0
    grep -q "MIC_DENIED" "$EARS_LOG" 2>/dev/null && return 1
    sleep 0.5; i=$((i + 1))
  done
  return 1
}
