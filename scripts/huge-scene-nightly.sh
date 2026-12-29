#!/bin/sh
# The Mac's nightly huge-scene test (docs/HUGE_SCENE_TEST.md). Plain shell
# and cargo: no Claude and no GitHub runner, so nobody's pull request can
# run code on this Mac (docs/CI.md, "The Mac runner"). launchd starts it
# (scripts/huge-scene-nightly-install.sh); it can also be run by hand.
#
#   scripts/huge-scene-nightly.sh
#
# It tests GitHub's newest `main` in its own detached worktree,
# ~/Developer/Operandi-huge-scene-nightly, three runs a scene, against this Mac's
# limits. Timings only mean something on a quiet machine, so it first
# waits until the nightly test run, merge checks and other builds have
# finished, and gives up for the night if they are still going at
# OPERANDI_HUGE_NIGHTLY_LATEST (default 07:00), so it never starts a
# one-hour run into the working day. Results go to
# ~/Developer/Operandi-Test-Results/huge-scene/:
#
#   latest.md               the last night: passed, over limits (with the
#                           list), skipped (the Mac was busy) or FAILED TO
#                           RUN (with why), then the report
#   runs/<date>.md          the same, kept per night
#   runs/<date>/            the run's logs and its results.txt
set -u
# Keep the Mac awake (not the display) until the run ends.
if [ -z "${OPERANDI_HUGE_NIGHTLY_AWAKE:-}" ] && [ -x /usr/bin/caffeinate ]; then
    OPERANDI_HUGE_NIGHTLY_AWAKE=1 exec /usr/bin/caffeinate -i /bin/sh "$0" "$@"
fi
PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export PATH

# The repo this script belongs to (any checkout of it) finds GitHub.
REPO=$(cd "$(dirname "$0")/.." && git rev-parse --path-format=absolute --git-common-dir)
REPO=$(dirname "$REPO")
TREE="${OPERANDI_HUGE_NIGHTLY_TREE:-$HOME/Developer/Operandi-huge-scene-nightly}"
RESULTS="${OPERANDI_NIGHTLY_OUT:-$HOME/Developer/Operandi-Test-Results}"
OUT="$RESULTS/huge-scene"
STAMP=$(date +%Y-%m-%d)
LOGS="$OUT/runs/$STAMP"
REPORT="$OUT/runs/$STAMP.md"
# Last time of day (HHMM, local) a run may still start.
LATEST="${OPERANDI_HUGE_NIGHTLY_LATEST:-0700}"
# Seconds between looks at what else is running, and how many looks in a
# row must find the Mac quiet before the run starts.
LOOK_EVERY="${OPERANDI_HUGE_NIGHTLY_LOOK_EVERY:-60}"
QUIET_LOOKS=3
# A lock older than this many minutes is a run that died (a whole run
# takes about an hour, and none starts after LATEST).
STALE_LOCK=720
mkdir -p "$LOGS"

# Writes tonight's report (title line, then the rest from stdin).
report() {
    {
        echo "# Huge-scene nightly $STAMP (Mac): $1"
        echo
        cat
    } >"$REPORT"
    cp "$REPORT" "$OUT/latest.md"
}
# A night that could not run is a failure, not a skip: say why (stdin)
# in the report and the scheduler's log, so it can't go unnoticed for days.
# (The caller exits: a function fed by a pipe runs in a shell of its own.)
could_not_run() {
    report "FAILED TO RUN"
    cat "$REPORT" >&2
}

# Only one run at a time. A run that died leaves its lock behind: take
# over an old one, or every night after it would stop here.
LOCK="$OUT/.running"
if ! mkdir "$LOCK" 2>/dev/null; then
    if [ -n "$(find "$LOCK" -maxdepth 0 -mmin +"$STALE_LOCK" 2>/dev/null)" ]; then
        echo "huge-scene nightly: taking over $LOCK, left by a run that died." >&2
        touch "$LOCK"
    else
        # Not through `report`: tonight's report belongs to the run that
        # holds the lock.
        echo "huge-scene nightly: another run holds $LOCK; remove it if that run died." >&2
        exit 1
    fi
fi
trap 'rmdir "$LOCK"' EXIT

# What else is working on this Mac, or nothing: the nightly test run (its
# lock) and any cargo or rustc (merge checks, test builds, agents' builds).
# An Operandi left open doesn't count: idle, it costs nothing, and counting
# it would skip every night it is left running.
busy_with() {
    if [ -d "$RESULTS/.running" ]; then
        echo "the nightly test run"
    elif pgrep -x cargo >/dev/null || pgrep -x rustc >/dev/null; then
        echo "a cargo build"
    fi
}

quiet=0
last=""
while [ "$quiet" -lt "$QUIET_LOOKS" ]; do
    busy=$(busy_with)
    if [ -z "$busy" ]; then
        quiet=$((quiet + 1))
    else
        quiet=0
        last=$busy
        if [ "$(date +%H%M)" -ge "$LATEST" ]; then
            echo "The Mac was still busy with $busy at $(date +%H:%M), so no run tonight." |
                report "skipped"
            exit 0
        fi
    fi
    [ "$quiet" -lt "$QUIET_LOOKS" ] && sleep "$LOOK_EVERY"
done

# What git says while setting up, for the report when it fails.
SETUP="$LOGS/setup.log"
: >"$SETUP"
said() {
    echo
    sed 's/^/    /' "$SETUP"
}
if ! git -C "$REPO" fetch --quiet origin main 2>>"$SETUP"; then
    { echo "Could not fetch main from GitHub."; said; } | could_not_run
    exit 1
fi
# The commit just fetched, by its id. Each worktree has a FETCH_HEAD of
# its own, so "FETCH_HEAD" in $TREE is not what was fetched in $REPO: it
# is missing there, or left from some older fetch made in $TREE.
if ! REV=$(git -C "$REPO" rev-parse --verify --quiet 'FETCH_HEAD^{commit}' 2>>"$SETUP"); then
    { echo "Could not read the commit fetched from GitHub."; said; } | could_not_run
    exit 1
fi
if [ ! -d "$TREE" ]; then
    git -C "$REPO" worktree add --detach "$TREE" "$REV" >>"$SETUP" 2>&1
fi
if ! git -C "$TREE" checkout --quiet --detach "$REV" >>"$SETUP" 2>&1 ||
    [ ! -f "$TREE/Cargo.toml" ]; then
    { echo "Could not set up $TREE at main ($REV)."; said; } | could_not_run
    exit 1
fi
cd "$TREE" || exit 1

OPERANDI_HUGE_OUT="$LOGS"
OPERANDI_HUGE_DIR="$TREE/development/huge-scene/scenes"
export OPERANDI_HUGE_OUT OPERANDI_HUGE_DIR
status=0
scripts/huge-scene-test.sh --machine mac --repeat 3 >"$LOGS/console.log" 2>&1 || status=$?

# Something else may have started while it ran: say so, since a busy Mac
# explains numbers over their limits.
after=$(busy_with)
{
    echo "Tested main at $REV."
    [ -n "$last" ] && echo "Waited for $last before starting."
    [ -n "$after" ] && echo "**$after started during the run: treat the timings as unreliable.**"
    echo
    if [ -f "$LOGS/report.md" ]; then
        cat "$LOGS/report.md"
    else
        echo "No report was written. Last lines of the run:"
        echo
        tail -20 "$LOGS/console.log" | sed 's/^/    /'
    fi
} | if [ "$status" = 0 ]; then report "passed"; else report "OVER LIMITS or failed"; fi
exit "$status"
