#!/bin/bash
# Run a droid server program as a small app, so macOS judges its Bluetooth permission
# against that app and not against the terminal or agent that started it (which may have
# none, and then macOS kills the program).
#
#   tests/droid/as-app.sh start PROGRAM PORT DATA_DIR    -> prints the app's process id
#   tests/droid/as-app.sh stop PORT
#
# The app reuses the identifier that was allowed Bluetooth during spike C
# (local.claude-droid.spike-c), signed with the local Droid Ears certificate, so no new
# permission prompt appears. It lives in the build folder and is rebuilt on every start.
set -u
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
HOME_DIR="${DROID_HOME:-$HOME/.claude-droid}"
SIGN_DIR="$HOME_DIR/signing"
case "${1:-}" in
  start)
    program="$2"; port="$3"; data="$4"
    app="$HOME_DIR/build-core/R2 Test $port.app"
    rm -rf "$app"; mkdir -p "$app/Contents/MacOS" "$data"
    cp "$program" "$app/Contents/MacOS/r2"
    cat >"$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>local.claude-droid.spike-c</string>
<key>CFBundleName</key><string>R2 Test</string>
<key>CFBundleExecutable</key><string>r2</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSUIElement</key><true/>
<key>NSBluetoothAlwaysUsageDescription</key><string>Test run of the droid server.</string>
</dict></plist>
PLIST
    security unlock-keychain -p "$(cat "$SIGN_DIR/keychain-pass")" "$SIGN_DIR/droid-ears.keychain-db" 2>/dev/null \
      && codesign --force --keychain "$SIGN_DIR/droid-ears.keychain-db" --sign "Droid Ears Local Signing" "$app" >/dev/null 2>&1 \
      || { echo "cannot sign the test app" >&2; exit 1; }
    open -g -n "$app" --env "R2_DATA_DIR=$data" --env "R2_PANEL=$ROOT/panel/panel.html" --args serve "$port" || exit 1
    for _ in $(seq 1 50); do
      curl -s -m 1 "http://127.0.0.1:$port/status" >/dev/null 2>&1 && { pgrep -f "R2 Test $port.app/Contents/MacOS/r2" | head -1; exit 0; }
      sleep 0.2
    done
    echo "the server did not answer on port $port" >&2; exit 1 ;;
  stop)
    pid="$(pgrep -f "R2 Test $2.app/Contents/MacOS/r2" | head -1)"
    [ -n "$pid" ] || exit 0
    kill -INT "$pid" 2>/dev/null
    for _ in $(seq 1 40); do kill -0 "$pid" 2>/dev/null || exit 0; sleep 0.2; done
    kill -9 "$pid" 2>/dev/null ;;
  *) echo "usage: as-app.sh start PROGRAM PORT DATA_DIR | stop PORT"; exit 64 ;;
esac
