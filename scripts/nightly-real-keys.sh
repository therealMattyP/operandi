#!/bin/sh
# The nightly real-key test (Jason, 2026-12-22): opens the real Operandi
# app and presses real keys in it (scripts/real-keys.py, cases in
# scripts/real-keys-cases.json). It catches what the headless sweeps can't
# see, such as the Mac menu bar taking a shortcut (#1990, Cmd+D).
# scripts/nightly.sh runs it after the wiring sweep; it can also be run by
# hand from any checkout:
#
#   scripts/nightly-real-keys.sh            run it now
#   scripts/nightly-real-keys.sh --grant    once: build the Key Tester
#                                           helper and ask macOS for its
#                                           permission to send keys
#
# Safety: its own copy of Operandi, with a throwaway data folder and its own
# MCP socket; keys go to that copy's process only; it skips the night when
# the Mac was used in the last 10 minutes and stops if anyone touches it.
#
# Results go to ~/Developer/Operandi-Test-Results/:
#
#   latest-real-keys.md      tonight's cases, pass or fail
#   real-keys/<date>/        report, results.json, each case's app log
#
# A case that newly fails: a macOS notification says so. Report only: it
# never fails the nightly.
set -u
PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export PATH
CARGO_BIN="${CARGO_BIN:-cargo}"
cd "$(dirname "$0")/.."

OUT="${OPERANDI_NIGHTLY_OUT:-$HOME/Developer/Operandi-Test-Results}"
BASE="$OUT/real-keys"
STAMP=$(date +%Y-%m-%d)
DIR="$BASE/$STAMP"
LATEST="$OUT/latest-real-keys.md"
# The helper lives outside every worktree at one fixed path: macOS ties
# the permission to this exact build, so it is rebuilt only when its
# source changes.
TESTER="$BASE/Operandi Key Tester.app"
SOURCE=tools/real-keys/KeyTester.swift
mkdir -p "$BASE"

note() { # title, message: a macOS notification (best effort)
    command -v osascript >/dev/null 2>&1 || return 0
    osascript -e "display notification \"$2\" with title \"$1\"" >/dev/null 2>&1 || true
}

# Build the helper app when it is missing or its source changed. Prints
# "rebuilt" when it did (the old permission no longer covers it).
build_tester() {
    sum=$(shasum -a 256 "$SOURCE" | cut -d' ' -f1)
    [ -f "$TESTER/Contents/Resources/source.sha256" ] &&
        [ "$(cat "$TESTER/Contents/Resources/source.sha256")" = "$sum" ] && return 0
    rm -rf "$TESTER"
    mkdir -p "$TESTER/Contents/MacOS" "$TESTER/Contents/Resources"
    swiftc -O -o "$TESTER/Contents/MacOS/KeyTester" "$SOURCE" || return 1
    cat >"$TESTER/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key><string>org.operandi.keytester</string>
    <key>CFBundleName</key><string>Operandi Key Tester</string>
    <key>CFBundleExecutable</key><string>KeyTester</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>LSUIElement</key><true/>
</dict>
</plist>
EOF
    echo "$sum" >"$TESTER/Contents/Resources/source.sha256"
    codesign --force --sign - --identifier org.operandi.keytester "$TESTER" || return 1
    echo rebuilt
}

# Ask the helper (check or request) and print "allowed" when macOS lets it
# send keys. `open -W` can't always wait on it, so this waits for its
# answer file instead.
ask_tester() {
    answer=$(mktemp)
    rm -f "$answer"
    open -n "$TESTER" --args "$1" --out "$answer" || return 0
    tries=0
    while [ ! -s "$answer" ] && [ "$tries" -lt 30 ]; do
        sleep 0.5
        tries=$((tries + 1))
    done
    grep -q '"allowed":true' "$answer" 2>/dev/null && echo allowed
    rm -f "$answer"
}

if [ "${1:-}" = --grant ]; then
    build_tester >/dev/null || { echo "Could not build the Key Tester helper." >&2; exit 1; }
    answer=$(ask_tester request)
    if [ "$answer" = allowed ]; then
        echo "Operandi Key Tester can send keys. The nightly real-key test will run."
    else
        echo "Operandi Key Tester needs permission to send keys. Give it in System Settings > Privacy & Security:"
        echo "  macOS 27.3 or later: System & App Protection Override > + > pick \"Operandi Key Tester\""
        echo "    (under Recently Requested, or Choose App and this path), then Override System Protections."
        echo "  Older macOS: Accessibility > switch on \"Operandi Key Tester\"."
        echo "  The app: $TESTER"
        echo "Then run this again to check."
    fi
    exit 0
fi

rm -rf "$DIR"
mkdir -p "$DIR"
REBUILT=$(build_tester) || {
    echo "# Real-key test $STAMP: could not build the Key Tester helper" >"$LATEST"
    exit 0
}

# No permission yet (or a rebuilt helper lost it): skip quietly, before
# spending time on a build. The note stays in latest-real-keys.md.
if [ "$(ask_tester check)" != allowed ]; then
    printf '# Real-key test %s: skipped\n\nOperandi Key Tester has no permission to send keys yet. Run `sh scripts/nightly-real-keys.sh --grant` once, then allow it in System Settings > Privacy & Security (System & App Protection Override on macOS 27.3 or later, Accessibility before).\n' "$STAMP" >"$LATEST"
    exit 0
fi

# The app itself, as a person would run it (debug build; the nightly's
# tests already built most of it).
if ! "$CARGO_BIN" build --locked -p operandi-app >"$DIR/build.log" 2>&1; then
    echo "# Real-key test $STAMP: the app didn't build (see \`$DIR/build.log\`)" >"$LATEST"
    note "Operandi real-key test" "The app didn't build. See latest-real-keys.md."
    exit 0
fi
BINARY="${CARGO_TARGET_DIR:-target}/debug/operandi-app"

PY=$(command -v python3 || true)
[ -n "$PY" ] || PY=development/python/python/bin/python3
PREVIOUS=$(ls -1d "$BASE"/*/ 2>/dev/null | sort | grep -v "/$STAMP/\$" | tail -1)

"$PY" scripts/real-keys.py --binary "$BINARY" --tester "$TESTER" --out "$DIR" >"$DIR/run.log" 2>&1
CODE=$?
cp "$DIR/REPORT.md" "$LATEST" 2>/dev/null || echo "# Real-key test $STAMP: didn't finish (see \`$DIR/run.log\`)" >"$LATEST"
if [ -n "$REBUILT" ]; then
    printf '\nThe Key Tester helper was rebuilt tonight, so macOS may ask again for its permission (`scripts/nightly-real-keys.sh --grant`).\n' >>"$LATEST"
fi

# Notify only about news: a case failing that passed (or didn't run)
# before. Skips (Mac in use, no permission) stay quiet; they are in
# latest-real-keys.md.
NEWS=$("$PY" - "$DIR/results.json" "${PREVIOUS%/}/results.json" 2>/dev/null <<'EOF'
import json, sys
def load(path):
    try:
        return json.load(open(path))
    except (OSError, ValueError):
        return {"note": None, "cases": []}
now, before = load(sys.argv[1]), load(sys.argv[2])
was_failing = {c["name"] for c in before["cases"] if c["result"] == "fail"}
if any(c["result"] == "fail" and c["name"] not in was_failing for c in now["cases"]):
    print("broke")
EOF
)
case "$NEWS" in
broke) note "Operandi real-key test" "A shortcut broke in the real app. See latest-real-keys.md." ;;
esac
[ "$CODE" -le 4 ] || note "Operandi real-key test" "The test itself failed. See latest-real-keys.md."
exit 0
