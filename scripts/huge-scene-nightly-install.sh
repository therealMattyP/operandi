#!/bin/sh
# Schedules scripts/huge-scene-nightly.sh with launchd (macOS's built-in
# scheduler) for 05:00 every night, after the nightly test run (02:30).
# The script itself waits for a quiet Mac, so the time only says when it
# may begin. Uses no Claude and no GitHub runner.
#
#   scripts/huge-scene-nightly-install.sh            install (or update)
#   scripts/huge-scene-nightly-install.sh remove     switch it off
#
# The schedule runs the huge-scene-nightly.sh of the main checkout, so it
# always tests with main's own script.
set -eu
LABEL=com.operandi.huge-scene-nightly
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"
REPO=$(cd "$(dirname "$0")/.." && git rev-parse --path-format=absolute --git-common-dir)
REPO=$(dirname "$REPO")
OUT="$HOME/Developer/Operandi-Test-Results/huge-scene"

launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
if [ "${1:-}" = remove ]; then
    rm -f "$PLIST"
    echo "Huge-scene nightly removed."
    exit 0
fi

mkdir -p "$HOME/Library/LaunchAgents" "$OUT"
cat >"$PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key><string>$LABEL</string>
    <key>ProgramArguments</key>
    <array>
        <string>/bin/sh</string>
        <string>$REPO/scripts/huge-scene-nightly.sh</string>
    </array>
    <key>StartCalendarInterval</key>
    <dict><key>Hour</key><integer>5</integer><key>Minute</key><integer>0</integer></dict>
    <!-- Full speed, as the nightly test run: a throttled run's timings
         would mean nothing. -->
    <key>ProcessType</key><string>Standard</string>
    <key>StandardOutPath</key><string>$OUT/launchd.log</string>
    <key>StandardErrorPath</key><string>$OUT/launchd.log</string>
</dict>
</plist>
EOF
launchctl bootstrap "gui/$(id -u)" "$PLIST"
echo "Huge-scene nightly scheduled for 05:00. Results: $OUT/latest.md"
echo "Run it now with: launchctl kickstart gui/$(id -u)/$LABEL"
echo "Switch it off with: scripts/huge-scene-nightly-install.sh remove"
