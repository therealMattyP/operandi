#!/bin/sh
# Full-tier tests, faster: the same tests as `cargo test --locked
# --workspace`, but every test program runs at once instead of one after
# another (test speed, Jason 2026-11-16). `cargo test` waits for the app's
# tests (~35 s) before it starts core's (~20 s); here they overlap.
#
#   scripts/test-all.sh            build, then run every test program
#   scripts/test-all.sh <filter>   ... passing <filter> to each program
#
# OPERANDI_TEST_SCOPE="-p a -p b" tests only those crates instead of the
# workspace (scripts/test-scope.py; merge-check.sh sets it).
#
# Each program runs in its own package folder, as `cargo test` does. The
# workspace has no doc tests, so none are run. Output of each program goes
# to a log; failing programs' logs are printed at the end.
set -eu
cd "$(dirname "$0")/.."
CARGO_BIN="${CARGO_BIN:-cargo}"

LIST=$(mktemp)
JSON=$(mktemp)
ERRS=$(mktemp)
LOGS=$(mktemp -d)
trap 'rm -rf "$LIST" "$JSON" "$ERRS" "$LOGS"' EXIT

# Build first and keep Cargo's own exit code (Astra P1-001). The old version
# piped Cargo straight into the list reader, so a test program that failed
# to compile or link was silently left out while the others still ran and
# the script reported success.
BUILD_STATUS=0
# OPERANDI_TEST_FEATURES=<a,b> builds them with those Cargo features
# (merge-check.sh turns on the extras this way).
# shellcheck disable=SC2086
"$CARGO_BIN" test --locked ${OPERANDI_TEST_SCOPE:---workspace} ${OPERANDI_TEST_FEATURES:+--features "$OPERANDI_TEST_FEATURES"} \
    --no-run --message-format=json >"$JSON" 2>"$ERRS" ||
    BUILD_STATUS=$?
if [ "$BUILD_STATUS" != 0 ]; then
    # Show the compiler's messages, then Cargo's own.
    python3 -c '
import json, sys
for line in open(sys.argv[1]):
    try:
        m = json.loads(line)
    except ValueError:
        continue
    if m.get("reason") == "compiler-message":
        rendered = m.get("message", {}).get("rendered")
        if rendered:
            sys.stdout.write(rendered)
' "$JSON"
    cat "$ERRS" >&2
    echo "test-all: the test build failed (cargo exit $BUILD_STATUS); no tests were run." >&2
    exit "$BUILD_STATUS"
fi
python3 -c '
import json, os, sys
for line in open(sys.argv[1]):
    try:
        m = json.loads(line)
    except ValueError:
        continue
    if m.get("reason") == "compiler-artifact" and m.get("executable") and m["profile"]["test"]:
        crate = os.path.dirname(m["manifest_path"])
        # With the crate: two crates may name a test program the same (each
        # "all"), and one result would overwrite the other.
        name = "%s-%s (%s)" % (m["target"]["name"], m["target"]["kind"][0], os.path.basename(crate))
        print(name, crate, m["executable"], sep="\t")
' "$JSON" >"$LIST"
if [ ! -s "$LIST" ]; then
    echo "test-all: Cargo built no test programs; nothing was tested." >&2
    exit 1
fi

# As `cargo test` does through .cargo/config.toml: the app state is big,
# so tests get the main thread's 8 MB stack.
RUST_MIN_STACK="${RUST_MIN_STACK:-8388608}"
export RUST_MIN_STACK

START=$(date +%s)
PIDS=""
while IFS="$(printf '\t')" read -r name dir exe; do
    (
        status=0
        cd "$dir" && "$exe" "$@" >"$LOGS/$name.log" 2>&1 || status=$?
        echo "$status" >"$LOGS/$name.status"
    ) &
    PIDS="$PIDS $!"
done <"$LIST"
# shellcheck disable=SC2086
wait $PIDS

FAILED=0
PASSED=0
RESULTS=0
for status in "$LOGS"/*.status; do
    [ -e "$status" ] || continue
    RESULTS=$((RESULTS + 1))
    name=$(basename "$status" .status)
    if [ "$(cat "$status")" != 0 ]; then
        FAILED=$((FAILED + 1))
        echo "=== FAILED: $name"
        cat "$LOGS/$name.log"
    else
        PASSED=$((PASSED + $(sed -n 's/^test result: ok\. \([0-9]*\) passed.*/\1/p' "$LOGS/$name.log" | head -1)))
    fi
done
echo "test-all: $PASSED tests passed in $(($(date +%s) - START)) s; $FAILED test programs failed."
# Every program must have left a result of its own.
PROGRAMS=$(wc -l <"$LIST" | tr -d ' ')
if [ "$RESULTS" != "$PROGRAMS" ]; then
    echo "test-all: $PROGRAMS test programs ran but only $RESULTS left a result." >&2
    exit 1
fi
[ "$FAILED" = 0 ]
