#!/bin/bash
# Droid Ears is started without a Claude Code session's names, however dirty the shell that
# starts it. `earsctl open` is run as from inside a session (CLAUDECODE, CLAUDE_CODE_*,
# GIT_EDITOR, a terminal's names) on a stand-in app in a folder of its own: an app that writes
# down the environment it was given, and says it is ready as Droid Ears does. Nothing of the
# real app is touched. Prints PASS or FAIL and a line; exit 1 on failure.
#
# A control first: the same app opened with a plain `open` from the same shell. macOS hands
# the caller's environment to the app it opens (which is how the names got into Droid Ears,
# and from it into iTerm2); the line says whether it still does.
set -u
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
LSREGISTER=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
work="$(mktemp -d -t droid-launch-env)"
app="$work/Droid Ears.app"
trap '"$LSREGISTER" -u "$app" >/dev/null 2>&1; rm -rf "$work"' EXIT

mkdir -p "$app/Contents/MacOS" "$work/home"
cat >"$app/Contents/Info.plist" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>Droid Ears</string>
<key>CFBundleIdentifier</key><string>local.claude-droid.launch-env-probe</string>
<key>CFBundleName</key><string>Launch env probe</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSBackgroundOnly</key><true/>
</dict></plist>
EOF
# The stand-in: its environment, then the line earsctl waits for.
cat >"$app/Contents/MacOS/Droid Ears" <<'EOF'
#!/bin/sh
env > "$DROID_HOME/probe.env"
echo "EARS READY — stand-in" >> "$DROID_HOME/ears.log"
EOF
chmod +x "$app/Contents/MacOS/Droid Ears"

dirty=(CLAUDECODE=1 CLAUDE_CODE_CHILD_SESSION=1 CLAUDE_CODE_SESSION_ID=launch-env-test CLAUDE_CONFIG_DIR=/Users/you/.claude-personal
       GIT_EDITOR=true TERM_PROGRAM=iTerm.app ITERM_SESSION_ID=w0t0p0 DROID_HOME="$work/home" DROID_APP="$app")
leaked() { grep -E '^(CLAUDE[A-Z_]*|GIT_EDITOR|TERM_PROGRAM|ITERM_[A-Z_]*)=' "$1" | cut -d= -f1 | tr '\n' ' '; }

# The control: a plain `open`.
control="?"
env "${dirty[@]}" /usr/bin/open "$app" 2>/dev/null
for _ in $(seq 1 20); do [ -s "$work/home/probe.env" ] && break; sleep 0.25; done
if [ -s "$work/home/probe.env" ]; then
  if grep -q '^CLAUDECODE=' "$work/home/probe.env"; then control="a plain open hands them over"; else control="a plain open no longer hands them over"; fi
fi
rm -f "$work/home/probe.env" "$work/home/ears.log"

# earsctl open, from the same dirty shell.
out="$(env "${dirty[@]}" "$ROOT/bin/earsctl" open 2>&1)"
for _ in $(seq 1 20); do [ -s "$work/home/probe.env" ] && break; sleep 0.25; done
if [ ! -s "$work/home/probe.env" ]; then echo "FAIL: the stand-in app did not start through earsctl open: $(echo "$out" | head -2)"; exit 1; fi
bad="$(leaked "$work/home/probe.env")"
if [ -n "$bad" ]; then echo "FAIL: earsctl open gave the app a Claude session's names: $bad($control)"; exit 1; fi
grep -q "^DROID_HOME=$work/home$" "$work/home/probe.env" || { echo "FAIL: earsctl open did not hand the app DROID_HOME"; exit 1; }

# The ears as a program (no app): started through without_session.
env "${dirty[@]}" bash -c '. "$1/bin/lib.sh"; without_session /usr/bin/env' _ "$ROOT" >"$work/home/program.env"
bad="$(leaked "$work/home/program.env")"
if [ -n "$bad" ]; then echo "FAIL: without_session left a Claude session's names: $bad"; exit 1; fi

echo "PASS: earsctl open starts the app without a Claude session's names, and the program too ($control)"
