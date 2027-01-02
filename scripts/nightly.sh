#!/bin/sh
# The nightly test run (testing plan item 1, Jason 2026-11-18). Plain
# shell and cargo: it uses no Claude and no network beyond what cargo
# needs. launchd starts it (scripts/nightly-install.sh); it can also be run
# by hand.
#
#   scripts/nightly.sh
#
# It fetches GitHub's main and tests it in its own detached worktree,
# ~/Developer/Operandi-nightly, so it never touches a checkout someone is
# working in. Results go to ~/Developer/Operandi-Test-Results/:
#
#   latest.md               the last run: one line per step, failing tests,
#                           and failures that are new since the run before
#   runs/<date>.md          the same, kept per night
#   runs/<date>/<step>.log  full output of each step
#
# Claude reads latest.md only when someone asks.
set -u
# Keep the Mac awake (not the display) until the run ends; caffeinate
# lets it sleep again as soon as this script exits.
if [ -z "${OPERANDI_NIGHTLY_AWAKE:-}" ] && [ -x /usr/bin/caffeinate ]; then
    OPERANDI_NIGHTLY_AWAKE=1 exec /usr/bin/caffeinate -i /bin/sh "$0" "$@"
fi
PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export PATH
CARGO_BIN="${CARGO_BIN:-cargo}"

# The repo this script belongs to (any checkout of it) finds main.
REPO=$(cd "$(dirname "$0")/.." && git rev-parse --path-format=absolute --git-common-dir)
REPO=$(dirname "$REPO")
TREE="${OPERANDI_NIGHTLY_TREE:-$HOME/Developer/Operandi-nightly}"
OUT="${OPERANDI_NIGHTLY_OUT:-$HOME/Developer/Operandi-Test-Results}"
STAMP=$(date +%Y-%m-%d)
LOGS="$OUT/runs/$STAMP"
REPORT="$OUT/runs/$STAMP.md"
mkdir -p "$LOGS"

# Only one run at a time (a late run can overlap the next night's).
LOCK="$OUT/.running"
if ! mkdir "$LOCK" 2>/dev/null; then
    echo "nightly: another run holds $LOCK; remove it if that run died." >&2
    exit 1
fi
trap 'rmdir "$LOCK"' EXIT

# Test GitHub's main, not the main checkout's local branch, which only
# moves when someone updates it (12-24: the night tested a day-old main).
# A fetch changes refs only; the main checkout's files stay as they are.
FETCH_NOTE=""
if ! git -C "$REPO" fetch --quiet origin main >"$LOGS/fetch.log" 2>&1; then
    FETCH_NOTE="Couldn't fetch main from GitHub (\`$LOGS/fetch.log\`), so this tested the copy fetched last."
fi
if [ ! -d "$TREE" ]; then
    # The first night builds from cold (a few minutes); later nights reuse
    # this worktree's build folder.
    git -C "$REPO" worktree add --detach "$TREE" origin/main
fi
if ! git -C "$TREE" checkout --quiet --detach origin/main || [ ! -f "$TREE/Cargo.toml" ]; then
    echo "# Nightly $STAMP: could not set up $TREE" >"$OUT/latest.md"
    exit 1
fi
# The Cycles and USD libraries and the pinned CPython are built or fetched
# once in the main checkout.
for lib in cycles usd python; do
    if [ -d "$REPO/development/$lib/install" ] && [ ! -e "$TREE/development/$lib" ]; then
        mkdir -p "$TREE/development"
        ln -s "$REPO/development/$lib" "$TREE/development/$lib"
    fi
done
cd "$TREE"
COMMIT=$(git log -1 --format='%h %s')
# Python scripting is a default feature (always on, Jason 2026-11-30):
# link the pinned CPython the app bundles, as CI does
# (scripts/fetch-python.sh, fetched here the first time).
[ -f development/python/pyo3-config.txt ] && [ -x development/python/python/bin/python3 ] ||
    scripts/fetch-python.sh
PYO3_CONFIG_FILE="$(cd development/python && pwd -P)/pyo3-config.txt"
OPERANDI_PYTHON_BUILD_HOME="$(cd development/python/python && pwd -P)"
export PYO3_CONFIG_FILE OPERANDI_PYTHON_BUILD_HOME

PASSED=0
FAILED=0
LINES=""
# Run one step; record pass/fail and the time it took.
run() {
    name=$1
    shift
    start=$(date +%s)
    if "$@" >"$LOGS/$name.log" 2>&1; then
        result="pass"
        PASSED=$((PASSED + 1))
    else
        result="**FAIL**"
        FAILED=$((FAILED + 1))
    fi
    took=$(($(date +%s) - start))
    LINES="$LINES| $name | $result | ${took}s |
"
}
skip() {
    LINES="$LINES| $1 | skipped: $2 | |
"
}

run fmt "$CARGO_BIN" fmt --check
run clippy "$CARGO_BIN" clippy --locked --workspace --all-targets -- -D warnings
run tests "$CARGO_BIN" test --locked --workspace --no-fail-fast
TESTS_RESULT=$result
# Monkey-user sessions (monkey_tests.rs): 2,000 random sessions, ~10 min.
run monkey env OPERANDI_MONKEY_SEEDS=2000 "$CARGO_BIN" test --locked -p operandi-app monkey_sessions_long -- --ignored
# Lessons a change broke (assets/lessons/README.md). A pull request only warns.
run lessons env OPERANDI_LESSONS_STRICT=1 "$CARGO_BIN" test --locked -p operandi-app every_lesson_plays
# The Cycles library is built once in the main checkout. After main bumps
# OC_ABI_VERSION it is stale until scripts/build-cycles.sh runs there, and
# every Cycles test would fail on the mismatch: say so in one line instead.
WANT_ABI=$(sed -n 's/^#define OC_ABI_VERSION \([0-9]*\).*/\1/p' crates/operandi-cycles/cycles/operandi_cycles.h)
cycles_abi() {
    lib=$(ls development/cycles/install/lib/liboperandi_cycles.* 2>/dev/null | head -1)
    [ -n "$lib" ] || { echo 0; return; }
    DYLD_LIBRARY_PATH="$(dirname "$lib")" LD_LIBRARY_PATH="$(dirname "$lib")" python3 -c \
        'import ctypes,sys; print(ctypes.CDLL(sys.argv[1]).oc_abi_version())' "$lib" 2>/dev/null || echo 0
}
if [ -d development/cycles/install/lib ] && [ "$(cycles_abi)" != "$WANT_ABI" ]; then
    skip cycles "the Cycles library is interface v$(cycles_abi) but main needs v$WANT_ABI: run scripts/build-cycles.sh in the main checkout"
    FAILED=$((FAILED + 1))
elif [ -d development/cycles/install/lib ]; then
    run cycles "$CARGO_BIN" test --locked --workspace --no-fail-fast --features operandi-app/cycles
else
    skip cycles "Cycles library not built (scripts/build-cycles.sh)"
fi
if [ -d development/usd/install/lib ]; then
    run usd "$CARGO_BIN" test --locked --workspace --no-fail-fast --features operandi-app/usd
else
    skip usd "USD library not built (scripts/build-usd.sh)"
fi

# Failing test names from every log ("test foo::bar ... FAILED").
grep -h '^test .* FAILED$' "$LOGS"/*.log 2>/dev/null | sed 's/^test //; s/ \.\.\. FAILED$//' | sort -u >"$LOGS/failing.txt"
PREVIOUS=$(ls -1d "$OUT"/runs/*/ 2>/dev/null | grep -v "/$STAMP/\$" | tail -1)
NEW=""
if [ -n "$PREVIOUS" ] && [ -f "$PREVIOUS/failing.txt" ]; then
    NEW=$(comm -23 "$LOGS/failing.txt" "$PREVIOUS/failing.txt")
fi

{
    if [ "$FAILED" = 0 ]; then
        echo "# Nightly $STAMP: all passed"
    else
        echo "# Nightly $STAMP: $FAILED step(s) failed"
    fi
    echo
    echo "main at \`$COMMIT\`. Logs: \`$LOGS\`."
    [ -z "$FETCH_NOTE" ] || { echo; echo "$FETCH_NOTE"; }
    echo
    echo "| Step | Result | Time |"
    echo "|---|---|---|"
    printf '%s' "$LINES"
    if [ -s "$LOGS/failing.txt" ]; then
        echo
        echo "## Failing tests"
        echo
        sed 's/^/- /' "$LOGS/failing.txt"
    fi
    if [ -n "$NEW" ]; then
        echo
        echo "## New since the run before"
        echo
        printf '%s\n' "$NEW" | sed 's/^/- /'
    fi
} >"$REPORT"
cp "$REPORT" "$OUT/latest.md"
# The nightly test build (installed with `nightly-install.sh --test-builds`):
# only after the workspace tests pass. It stays on this Mac with its "what
# to check" list; publishing is a separate step after a hand check. It
# skips itself when main hasn't changed.
if [ "${OPERANDI_NIGHTLY_TEST_BUILD:-}" = 1 ]; then
    if [ "$TESTS_RESULT" = pass ]; then
        sh "$REPO/scripts/nightly-test-build.sh" || true
    else
        printf '# Test build %s: skipped, the tests failed\n' "$STAMP" >"$OUT/latest-test-build.md"
    fi
fi
# The wiring sweep (about 10 minutes): presses every control and Tool
# Properties setting and writes latest-wiring-sweep.md, comparing with the
# night before. Report only; it never fails the night.
# OPERANDI_NIGHTLY_WIRING=0 leaves it out.
if [ "${OPERANDI_NIGHTLY_WIRING:-1}" = 1 ]; then
    OPERANDI_NIGHTLY_OUT="$OUT" sh scripts/nightly-wiring-sweep.sh || true
fi
# The real-key test (a few minutes): opens the real app with a throwaway
# data folder and presses real keys in it, which the headless sweeps can't
# (the Mac menu bar, #1990). Writes latest-real-keys.md; it skips itself
# when the Mac is in use and never fails the night.
# OPERANDI_NIGHTLY_REAL_KEYS=0 leaves it out.
if [ "${OPERANDI_NIGHTLY_REAL_KEYS:-1}" = 1 ] && [ "$(uname)" = Darwin ]; then
    OPERANDI_NIGHTLY_OUT="$OUT" sh scripts/nightly-real-keys.sh || true
fi
[ "$FAILED" = 0 ]
