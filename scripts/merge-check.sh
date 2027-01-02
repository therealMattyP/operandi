#!/bin/sh
# The Mac half of the check before a merge (testing plan item 1, Jason
# 2026-11-18; split 2026-11-29). It runs, on this branch with main merged
# in, only what needs Jason's Mac:
# - the Cycles and USD extras (their libraries are only built here; their
#   code only compiles with `--features cycles` / `usd`, so plain builds
#   and CI never build it): one clippy build and every test with both on;
# - the spec-backed tests (the private specs checkout is only here);
# - the GPU tests on a real Apple GPU (they're in the same test run).
# The rest runs elsewhere (docs/CI.md, "Which check counts"): GitHub's quick
# checks (.github/workflows/ci.yml: fmt, the script checks, clippy), and the
# full Linux tests, in WSL for our own work (scripts/linux-check.sh) and on
# GitHub for other people's pull requests. The last thing this prints is
# GitHub's result for this commit. Each extra on its own (Cycles alone, USD alone) is no longer
# compiled here: the nightly builds and tests each alone (scripts/nightly.sh).
#
# Before 2026-11-29 this built the workspace six ways (plain clippy, each
# extra alone, two test builds) and ran every test twice; now it's two
# builds and one test run.
#
#   scripts/merge-check.sh
#
# A branch that changes only docs (Markdown, the User Guide's folder,
# .github) skips the Mac half: green cloud CI is enough for it (Jason,
# 2026-11-29), and User Guide pages also get scripts/linux-check.sh. OPERANDI_MERGE_CHECK_FORCE=1 runs it anyway. To check
# several branches as one merge, see scripts/merge-train.sh.
#
# Quick UI check (Jason, 2026-12-17): OPERANDI_MERGE_CHECK_QUICK=1 runs
# only fmt, area dependencies, the app's clippy and the app's own tests
# (`-p operandi-app`, plain build: no Cycles or USD), instead of the
# workspace with both extras. It's for small UI-only changes: colours,
# labels, layout tweaks. A thread asks for it only when the change touches
# no rendering, file format, geometry or core logic; when unsure, run the
# full check. The script also checks the changed files itself: anything
# outside crates/operandi-app (docs aside), or in the app's rendering,
# viewport, graphics, files, materials or painting folders, or its
# Cargo.toml / build.rs, turns the quick check back into the full one
# (and says so). Merge trains with any non-UI branch get the full check.
#
# Changed crates only (Jason, 2026-12-17): a single branch's full check
# builds and tests only the crates its change can break
# (scripts/test-scope.py: the changed crates and every crate that uses
# them; anything reaching operandi-core, or outside the crates, is the
# whole workspace). Merge trains (OPERANDI_MERGE_CHECK_TRAIN=1, set by
# merge-train.sh) and OPERANDI_MERGE_CHECK_ALL=1 test the whole workspace;
# the nightly always does.
#
# OPERANDI_MERGE_CHECK_COMMIT=<commit> checks that commit instead of this
# checkout's HEAD (and no uncommitted changes); merge-train.sh uses it.
#
# Exits non-zero on the first failing step. It changes nothing in this
# checkout or its branch: if main isn't merged in yet, it says so and stops.
#
# Where it builds (merge-check cache, 2026-11-26). Every branch is checked
# in one shared merge checkout, ../Operandi-merge-check next to the main
# checkout, with its own warm build folder, instead of in the branch's
# worktree. Each run checks out this branch's commit there (plus any
# uncommitted changes to tracked files) and runs the steps in it. Git
# rewrites only the files that differ from the last branch checked, so
# Cargo rebuilds only what those files touch, and the Cycles/USD/Python
# builds are warm too. A fresh worktree's first merge check otherwise
# rebuilds every Operandi crate, its C++ and every feature set.
# - Correct: the merge checkout's files are exactly this commit's, and a
#   file whose content changed gets a new time, so Cargo's usual checks
#   (file times) can't reuse another branch's results for it.
# - One run at a time: a lock in its .git folder; a second run waits.
# - Files that git doesn't track (new files you haven't `git add`ed) are
#   not part of the check, as they wouldn't be part of the merge.
# - OPERANDI_MERGE_CHECK_DIR=<folder> uses another merge checkout;
#   OPERANDI_MERGE_CHECK_DIR=here checks in this checkout, as before.
# - The build folder is deleted and starts over when it grows past
#   OPERANDI_MERGE_CHECK_MAX_GB (default 150).
set -eu
cd "$(dirname "$0")/.."
CARGO_BIN="${CARGO_BIN:-cargo}"
SRC=$(pwd -P)
REV="${OPERANDI_MERGE_CHECK_COMMIT:-HEAD}"
CHECK_SHA=$(git rev-parse --verify "$REV^{commit}")
if [ "$REV" = HEAD ]; then
    CHECK_NAME=$(git rev-parse --abbrev-ref HEAD)
else
    CHECK_NAME=$REV
fi

if [ -z "${OPERANDI_MERGE_CHECK_LOCKED:-}" ]; then
    if ! git merge-base --is-ancestor main "$CHECK_SHA"; then
        echo "merge-check: main has commits this branch lacks; merge main in first (git merge main)." >&2
        exit 1
    fi
    if [ "$REV" = HEAD ] && [ -n "$(git status --porcelain --untracked-files=no)" ]; then
        echo "merge-check: note, uncommitted changes to tracked files are included in this check."
    fi
    # Docs only? Then nothing here can catch what the other checks don't. The
    # guide's tests (guide_*_tests.rs) compare its pages with the code; they
    # need no Mac and run with the full Linux tests.
    CHANGED=$({
        git diff --name-only "$(git merge-base main "$CHECK_SHA")" "$CHECK_SHA"
        if [ "$REV" = HEAD ]; then git diff --name-only HEAD; fi
    } | sort -u)
    NOT_DOCS=$(printf '%s\n' "$CHANGED" | grep -v -E '(\.md$|^docs/guide/|^\.github/)' | grep -v '^$' || true)
    if [ -n "$CHANGED" ] && [ -z "$NOT_DOCS" ] && [ -z "${OPERANDI_MERGE_CHECK_FORCE:-}" ]; then
        echo "merge-check: docs only ($(printf '%s\n' "$CHANGED" | wc -l | tr -d ' ') files); the Mac check isn't needed."
        echo "merge-check: green cloud CI is enough for this merge (OPERANDI_MERGE_CHECK_FORCE=1 runs it anyway)."
        if printf '%s\n' "$CHANGED" | grep -q '^docs/guide/'; then
            echo "merge-check: it changes User Guide pages, which the Linux tests read: scripts/linux-check.sh <branch> too, if GitHub's \"Linux\" job didn't run."
        fi
        exit 0
    fi
    # New kinds of saved data get their scene file version when they land,
    # from merge-train.sh; what is checked here must already have it.
    python3 scripts/scene-features.py check --commit "$CHECK_SHA" --base main
    if [ "${OPERANDI_MERGE_CHECK_QUICK:-0}" = 1 ]; then
        NOT_UI=$(printf '%s\n' "$NOT_DOCS" | grep -v -E '^crates/operandi-app/(src|assets|tests)/' || true)
        HEAVY=$(printf '%s\n' "$NOT_DOCS" | grep -E '^crates/operandi-app/src/(render|graphics|viewport|files|materials|painting_ui)(/|\.rs$)' || true)
        if [ -n "$NOT_UI$HEAVY" ]; then
            echo "merge-check: quick UI check refused; these files need the full check:"
            printf '%s\n' $NOT_UI $HEAVY | sed 's/^/  /' | head -20
            echo "merge-check: running the full check instead."
            OPERANDI_MERGE_CHECK_QUICK=0
        fi
    fi
    export OPERANDI_MERGE_CHECK_QUICK="${OPERANDI_MERGE_CHECK_QUICK:-0}"
    OPERANDI_MERGE_CHECK_SCOPE=--workspace
    if [ -z "${OPERANDI_MERGE_CHECK_TRAIN:-}" ] && [ -z "${OPERANDI_MERGE_CHECK_ALL:-}" ]; then
        SCOPE_LIST=$(mktemp)
        printf '%s\n' "$CHANGED" >"$SCOPE_LIST"
        OPERANDI_MERGE_CHECK_SCOPE=$(python3 scripts/test-scope.py --changed "$SCOPE_LIST") ||
            OPERANDI_MERGE_CHECK_SCOPE=--workspace
        rm -f "$SCOPE_LIST"
    fi
    export OPERANDI_MERGE_CHECK_SCOPE
fi
# Read after the block above: the locked re-run (exec below) skips it and
# gets both from the environment the first run exported.
QUICK="${OPERANDI_MERGE_CHECK_QUICK:-0}"
SCOPE="${OPERANDI_MERGE_CHECK_SCOPE:---workspace}"

# The spec-backed tests (oracles, cases) build only when the private specs
# checkout is found (crates/operandi-core/build_specs.rs). A merge must run
# them, so a missing checkout stops here instead of skipping them quietly.
SPECS="${OPERANDI_SPECS:-../Operandi-specs}"
if [ ! -d "$SPECS/specifications" ]; then
    echo "merge-check: no private specs at $SPECS; clone them there or set OPERANDI_SPECS." >&2
    exit 1
fi

# The main checkout is the first entry `git worktree list` prints.
MAIN=$(git worktree list --porcelain | sed -n '1s/^worktree //p')
MC="${OPERANDI_MERGE_CHECK_DIR:-$(dirname "$MAIN")/Operandi-merge-check}"
if [ "$REV" != HEAD ] && [ "$MC" = here ]; then
    echo "merge-check: OPERANDI_MERGE_CHECK_COMMIT needs the merge checkout, not OPERANDI_MERGE_CHECK_DIR=here." >&2
    exit 1
fi

if [ "$MC" != here ] && [ "$SRC" != "$(cd "$MC" 2>/dev/null && pwd -P)" ]; then
    if [ -z "${OPERANDI_MERGE_CHECK_LOCKED:-}" ]; then
        if [ ! -d "$MC/.git" ]; then
            # Its own small git folder, borrowing the main repository's
            # objects (every worktree's commits are there), so checking out
            # a commit never touches the main repository.
            echo "merge-check: making the merge checkout $MC (once)."
            git clone -q --shared --no-checkout "$MAIN" "$MC"
        fi
        # Hold the lock for the rest of the run (it's dropped when this
        # process ends, however it ends). perl's flock is on macOS and Linux.
        OPERANDI_MERGE_CHECK_LOCKED=1 exec perl -MFcntl=:flock -e '
            $^F = 255; # keep the lock open across exec
            open(my $lock, ">>", shift) or die "merge-check: lock: $!\n";
            unless (flock($lock, LOCK_EX | LOCK_NB)) {
                print "merge-check: another merge check is running; waiting for it.\n";
                flock($lock, LOCK_EX) or die "merge-check: lock: $!\n";
            }
            exec @ARGV or die "merge-check: $!\n";
        ' "$MC/.git/merge-check.lock" sh "$0"
    fi

    COMMIT=$CHECK_SHA
    PATCH=$(mktemp)
    trap 'rm -f "$PATCH"' EXIT
    if [ "$REV" = HEAD ]; then
        git diff --binary HEAD >"$PATCH"
    fi
    echo "merge-check: checking $CHECK_NAME ($(git rev-parse --short "$CHECK_SHA")) in $MC"
    # -f also undoes the last run's uncommitted changes; clean removes
    # untracked files left from other branches (ignored ones, like the
    # build output and development/, stay).
    if ! git -C "$MC" checkout -q -f --detach "$COMMIT" 2>/dev/null; then
        # The commit it had checked out may have been pruned since. Start
        # its files over (the build folder stays; it's keyed by the path).
        echo "merge-check: refreshing the merge checkout's files."
        find "$MC" -mindepth 1 -maxdepth 1 ! -name .git ! -name target ! -name development -exec rm -rf {} +
        rm -f "$MC/.git/index"
        git -C "$MC" update-ref --no-deref HEAD "$COMMIT"
        git -C "$MC" reset -q --hard
    fi
    git -C "$MC" clean -q -f -d
    if [ -s "$PATCH" ]; then
        git -C "$MC" apply --whitespace=nowarn "$PATCH"
    fi
    # The built Cycles and USD this checkout tests with (git-ignored).
    for lib in cycles/install usd/install; do
        if [ -d "development/$lib" ]; then
            mkdir -p "$MC/development/$lib"
            rsync -a --delete "development/$lib/" "$MC/development/$lib/"
        else
            rm -rf "${MC:?}/development/$lib"
        fi
    done
    OPERANDI_SPECS="$(cd "$SPECS" && pwd -P)"
    export OPERANDI_SPECS
    cd "$MC"
    SPECS="$OPERANDI_SPECS"

    # Bound its disk use: start the build folder over past the limit.
    BUILD_DIR=$("$CARGO_BIN" metadata --format-version 1 --no-deps --offline |
        python3 -c 'import json, sys; m = json.load(sys.stdin); print(m.get("build_directory") or m["target_directory"])')
    MAX_GB="${OPERANDI_MERGE_CHECK_MAX_GB:-150}"
    if [ -d "$BUILD_DIR" ]; then
        USED_GB=$(($(du -sk "$BUILD_DIR" | cut -f1) / 1048576))
        echo "merge-check: build folder $BUILD_DIR, ${USED_GB} GB (limit ${MAX_GB} GB)."
        if [ "$USED_GB" -gt "$MAX_GB" ]; then
            echo "merge-check: over the limit; starting the build folder over (this run builds cold)."
            rm -rf "${BUILD_DIR:?}"
        fi
    fi
fi

# Each step's time, for the summary at the end.
TIMES=""
STEP=""
STEP_START=0
end_step() {
    if [ -n "$STEP" ]; then
        TIMES="$TIMES$(printf '  %5ss  %s' $(($(date +%s) - STEP_START)) "$STEP")
"
    fi
}
step() {
    end_step
    STEP="$*"
    STEP_START=$(date +%s)
    echo
    echo "== $*"
}
RUN_START=$(date +%s)

# The extras whose libraries are built here. The Mac half is meant to have
# both; without them it's only a plain build, which CI already covers.
FEATURES=""
add_feature() { FEATURES="${FEATURES:+$FEATURES,}operandi-app/$1"; }
if [ "$QUICK" = 1 ]; then
    : # the quick UI check builds without the extras
elif [ "$SCOPE" != --workspace ] && ! printf '%s' "$SCOPE" | grep -q -E -- '-p operandi-app( |$)'; then
    : # Cycles and USD are the app's features; the app isn't in this scope
elif [ -d development/cycles/install/lib ]; then
    add_feature cycles
else
    echo "merge-check: WARNING, no development/cycles (scripts/build-cycles.sh): Cycles isn't checked."
fi
if [ "$QUICK" = 1 ]; then
    :
elif [ "$SCOPE" != --workspace ] && ! printf '%s' "$SCOPE" | grep -q -E -- '-p operandi-app( |$)'; then
    :
elif [ -d development/usd/install/lib ]; then
    add_feature usd
else
    echo "merge-check: WARNING, no development/usd (scripts/build-usd.sh): USD isn't checked."
fi

# OPERANDI_MERGE_CHECK_PLAN=1 prints what would run and stops, for the
# script's own tests (scripts_gate.rs).
if [ -n "${OPERANDI_MERGE_CHECK_PLAN:-}" ]; then
    echo "merge-check: plan: quick=$QUICK scope=$SCOPE features=${FEATURES:-none}"
    exit 0
fi

# Python scripting is a default feature (always on, Jason 2026-11-30):
# link the pinned CPython the app bundles, as CI does
# (scripts/fetch-python.sh, fetched here the first time).
[ -f development/python/pyo3-config.txt ] && [ -x development/python/python/bin/python3 ] ||
    scripts/fetch-python.sh
PYO3_CONFIG_FILE="$(cd development/python && pwd -P)/pyo3-config.txt"
OPERANDI_PYTHON_BUILD_HOME="$(cd development/python/python && pwd -P)"
export PYO3_CONFIG_FILE OPERANDI_PYTHON_BUILD_HOME

step "fmt"
"$CARGO_BIN" fmt --check
# The Hydra helper (Storm, and 3Delight and Arnold when their kits are next
# to the checkouts), built from this commit: its tests skip themselves and
# count as passed without it (issue 2696). Only a small CMake build; it uses
# the library pack Cycles was built with, from here or the main checkout.
case "$QUICK $SCOPE " in
1*) ;;
*--workspace* | *"-p operandi-cycles "*)
    step "Hydra helper"
    if [ -z "${OPERANDI_LIBRARY_PACK:-}" ]; then
        for root in "$PWD" "$SRC" "$MAIN"; do
            for pack in "$root"/development/cycles/src/lib/*/usd; do
                [ -d "$pack" ] || continue
                OPERANDI_LIBRARY_PACK=$(dirname "$pack")
                break 2
            done
        done
        export OPERANDI_LIBRARY_PACK="${OPERANDI_LIBRARY_PACK:-}"
    fi
    if [ -n "$OPERANDI_LIBRARY_PACK" ]; then
        scripts/build-hydra-helper.sh
    else
        # Not last time's helper either: it isn't this commit's.
        rm -rf development/hydra/kit
        echo "merge-check: WARNING, no library pack (scripts/build-cycles.sh): the Hydra tests are SKIPPED."
    fi
    ;;
esac
# No new area link against the flow (docs/AREA_DEPENDENCIES.md); the same
# strict check CI runs. Seconds, and it keeps a merge train honest.
step "area dependencies"
python3 scripts/area-deps.py --self-test
python3 scripts/area-deps.py --check --strict --no-report
if [ "$QUICK" = 1 ]; then
    # Quick UI check: the app alone, plain build (`-p operandi-app` is the
    # one crate AGENTS.md allows narrowing to). Its tests are the UI ones:
    # panels, forms, theme, input map, guide pages.
    step "clippy (operandi-app, quick UI check)"
    "$CARGO_BIN" clippy --locked -p operandi-app --all-targets -- -D warnings
    step "tests (operandi-app, quick UI check)"
    "$CARGO_BIN" test --locked -p operandi-app
    end_step
    echo
    echo "merge-check: quick UI check passed in $(($(date +%s) - RUN_START)) s:"
    printf '%s' "$TIMES"
else
# Clippy with Cycles and USD on, warnings as errors: compiles their code
# (tests and examples too) and lints it. The plain build's clippy is CI's.
step "clippy ($SCOPE, ${FEATURES:-no extras})"
# shellcheck disable=SC2086
"$CARGO_BIN" clippy --locked $SCOPE --all-targets ${FEATURES:+--features "$FEATURES"} -- -D warnings
# Every test, once, with Cycles and USD on (and Python, a default
# feature): the spec-backed tests, the GPU tests and the Cycles, USD and
# Python tests among them. All three together used to stop Python
# starting (2026-11-26: the app's Python calls bound to the USD bridge's
# static Python); operandi-usd/build.rs now always links our libpython
# first.
step "tests ($SCOPE, ${FEATURES:-no extras})"
OPERANDI_TEST_SCOPE="$SCOPE" OPERANDI_TEST_FEATURES="$FEATURES" scripts/test-all.sh
end_step

echo
echo "merge-check: Mac half passed in $(($(date +%s) - RUN_START)) s:"
printf '%s' "$TIMES"
fi

# Cloud CI's result for this commit (the other half). Needs gh; best effort.
if [ -n "$(git status --porcelain --untracked-files=no)" ]; then
    echo "merge-check: uncommitted changes were checked here; cloud CI only sees pushed commits."
fi
ORIGIN=$(git -C "${MAIN:-.}" remote get-url origin 2>/dev/null || true)
REPO=$(printf '%s' "$ORIGIN" | sed -n 's#^.*github\.com[:/]\([^/]*/[^/.]*\)\(\.git\)*$#\1#p')
CI=""
if command -v gh >/dev/null 2>&1 && [ -n "$REPO" ]; then
    CI=$(gh api "repos/$REPO/commits/$CHECK_SHA/check-runs?per_page=100" \
        --jq '.check_runs[] | "\(.name)\t\(.status)\t\(.conclusion)"' 2>/dev/null) || CI=""
fi
if [ -z "$CI" ]; then
    echo "merge-check: cloud CI: no result found for $(git rev-parse --short "$CHECK_SHA") (not pushed yet, or no gh). Check it on GitHub before merging."
else
    # GitHub's Windows job, and its full Linux jobs where they ran ("Linux
    # tests (1 of 4)"), are reported here, never waited for: this commit's
    # Linux tests run in WSL (docs/CI.md). The rest (quick checks, USD
    # conformance, sign-off, split when touched) gates.
    ADVISORY='^(Linux|Windows)( .*)?$'
    GATE=$(printf '%s\n' "$CI" | awk -F'\t' -v adv="$ADVISORY" '$1 !~ adv')
    SIDE=$(printf '%s\n' "$CI" | awk -F'\t' -v adv="$ADVISORY" '$1 ~ adv')
    FAILS=$(printf '%s\n' "$GATE" | awk -F'\t' 'NF && $2 == "completed" && $3 != "success" && $3 != "skipped" && $3 != "neutral" { print $1 }' | sort -u | tr '\n' ' ')
    WAITING=$(printf '%s\n' "$GATE" | awk -F'\t' 'NF && $2 != "completed" { print $1 }' | sort -u | tr '\n' ' ')
    SIDE_FAILS=$(printf '%s\n' "$SIDE" | awk -F'\t' 'NF && $2 == "completed" && $3 != "success" && $3 != "skipped" && $3 != "neutral" { print $1 }' | sort -u | tr '\n' ' ')
    if [ -n "$SIDE_FAILS" ]; then
        echo "merge-check: advisory cloud jobs failed: $SIDE_FAILS- worth a look, not a merge blocker."
    fi
    if [ -n "$FAILS" ]; then
        echo "merge-check: cloud CI FAILED for this commit: $FAILS- don't merge until it's green."
    elif [ -n "$WAITING" ]; then
        echo "merge-check: cloud CI still running for this commit: $WAITING- merge once it's green."
    else
        echo "merge-check: cloud CI gates green for this commit (Windows and its own Linux tests are advisory)."
    fi
fi
if [ "$QUICK" = 1 ]; then
    echo "merge-check: all passed (Mac half, quick UI check)."
else
    echo "merge-check: all passed (Mac half)."
fi
