#!/bin/sh
# The full Linux tests on our own Linux machine: Debian in WSL on the Windows
# build machine. GitHub runs them for other people's pull requests, for main
# and every night; for our own work they run here (docs/CI.md, "Which check
# counts").
#
#   scripts/linux-check.sh <branch>   test a branch that is on GitHub
#   scripts/linux-check.sh --here     test this checkout, on this machine
#
# merge-train.sh --push starts it for every train, next to the Mac check.
#
# The machine (the same settings as scripts/test-build.sh):
#   OPERANDI_LINUX_WSL=user@host        ssh login of a Windows machine with WSL
#                                       (default: OPERANDI_WINDOWS_SSH)
#   OPERANDI_LINUX_WSL_DISTRO=<name>    its WSL distro (default Debian)
#   OPERANDI_LINUX_SSH=user@host        a real Linux machine instead
#   OPERANDI_LINUX_CHECK_REPO=<folder>  its checkout for this, under the home
#                                       folder (default
#                                       Development/Operandi-linux-check; made
#                                       the first time)
#   OPERANDI_LINUX_CHECK_JOBS=<n>       compile jobs at once (default 6)
#
# READ THE CODE FIRST. This runs the branch's own code on a machine of ours.
# It takes only branches of our own repository, never a pull request number
# or a fork, and nothing on GitHub can start it: an agent or a person does.
# Someone else's pull request gets here in a merge train, after review.
#
# That machine has other jobs (the bug fixer, test builds, nightly runs), so
# this runs at low priority, one at a time (a second run waits), and with a
# limit on compile jobs. It has its own checkout, so it never changes files
# under another job. It holds the bug fixer's lock when that is free, so no
# batch or speed test starts in the middle. It waits for a huge-scene speed
# test, whose numbers it would spoil, but not for the bug fixer, whose batches
# take an hour or more: then both run.
#
# Measured 2027-01-02 on that machine, otherwise quiet: 32 minutes from
# scratch, 18 with its build folder kept (4 building, 12 testing, 2 kits),
# at least 24 of 39 GB memory free, 16 GB of disk.
#
# A branch tests the crates its change can break (scripts/test-scope.py); a
# train tests the whole workspace. Markdown and .github changes alone need
# nothing here, except User Guide pages, which the app's tests read.
set -eu

say() { printf 'linux-check: %s\n' "$*"; }
stop() { say "$*" >&2; exit 1; }
usage() { sed -n '2,/^set -eu/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit 2; }

GITHUB=https://github.com/operandi3d/operandi

# ---- On the Linux machine, in the checkout to test

# The bug fixer and the huge-scene speed test share this lock.
SHARED_LOCK="$HOME/bug-loop/.lock"
SPEED_TEST=huge-scene-kick
# Takes the shared lock for the rest of the run, or works out what to do.
share_machine() {
    [ -e "$SHARED_LOCK" ] || return 0
    exec 9>>"$SHARED_LOCK"
    until flock -n 9; do
        if ! pgrep -f "$SPEED_TEST" >/dev/null 2>&1; then
            say "the bug fixer is working too; running beside it."
            return 0
        fi
        say "waiting for the huge-scene speed test."
        sleep "${OPERANDI_LINUX_CHECK_POLL:-60}"
    done
}

check_here() {
    [ "$(uname)" = Linux ] || stop "--here is for the Linux machine."
    # One run at a time, and out of everyone's way.
    if [ -z "${OPERANDI_LINUX_CHECK_LOCKED:-}" ]; then
        export OPERANDI_LINUX_CHECK_LOCKED=1
        exec flock "$(git rev-parse --git-dir)/linux-check.lock" nice -n 10 sh scripts/linux-check.sh --here
    fi
    PATH="$HOME/.cargo/bin:$PATH"
    export PATH

    git fetch -q "$GITHUB" main
    base=$(git merge-base FETCH_HEAD HEAD)
    needed=$(git diff --name-only "$base" HEAD | grep -v -E '(\.md$|^\.github/)' || true)
    guide=$(git diff --name-only "$base" HEAD | grep '^docs/guide/' || true)
    if [ "$base" != "$(git rev-parse HEAD)" ] && [ -z "$needed$guide" ]; then
        say "only Markdown and workflow files changed; no Linux tests needed."
        exit 0
    fi
    if [ "${OPERANDI_LINUX_CHECK_ALL:-0}" = 1 ] || [ "$base" = "$(git rev-parse HEAD)" ]; then
        scope=--workspace
    else
        scope=$(python3 scripts/test-scope.py --base "$base")
    fi

    # As on GitHub's Linux machine: no GPU, no debug info.
    export OPERANDI_TEST_GPU=off CARGO_INCREMENTAL=0
    export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
    export CARGO_BUILD_JOBS="${OPERANDI_LINUX_CHECK_JOBS:-6}"
    [ -x development/python/python/bin/python3 ] && [ -f development/python/pyo3-config.txt ] ||
        scripts/fetch-python.sh
    export PYO3_CONFIG_FILE="$PWD/development/python/pyo3-config.txt"
    export OPERANDI_PYTHON_BUILD_HOME="$PWD/development/python/python"
    export LD_LIBRARY_PATH="$OPERANDI_PYTHON_BUILD_HOME/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"

    share_machine
    start=$(date +%s)
    say "testing $(git log -1 --format='%h %s') ($scope)"
    # shellcheck disable=SC2086
    python3 scripts/test-parts.py build $scope
    built=$(date +%s)
    say "built in $((built - start)) s"
    OPERANDI_TEST_SCOPE="$scope" scripts/test-all.sh
    tested=$(date +%s)
    say "tests took $((tested - built)) s"
    case " $scope " in
        *" --workspace "* | *" -p operandi-app "*)
            KIT_COMPAT_SCOPE="$scope" bash scripts/kit-compat.sh
            say "published kits took $(($(date +%s) - tested)) s"
            ;;
    esac
    say "passed in $(($(date +%s) - start)) s: $(git rev-parse HEAD)"
}

# ---- On the machine you are working at
[ $# = 1 ] || usage
case "$1" in
    --here)
        cd "$(dirname "$0")/.."
        check_here
        exit 0
        ;;
    -* | "") usage ;;
esac
BRANCH="${1#origin/}"
if printf '%s' "$BRANCH" | grep -Eq '^#?[0-9]+$' || printf '%s' "$BRANCH" | grep -Eq '[^A-Za-z0-9._/-]|^refs/|^pull/'; then
    stop "give a branch of our own repository, not a pull request number or a fork (see the top of this file)."
fi
COMMIT=$(git ls-remote "$GITHUB" "refs/heads/$BRANCH" | cut -f1)
[ -n "$COMMIT" ] || stop "there is no branch \"$BRANCH\" in our repository on GitHub; push it first."

LOGIN="${OPERANDI_LINUX_SSH:-}"
DISTRO=""
if [ -z "$LOGIN" ]; then
    LOGIN="${OPERANDI_LINUX_WSL:-${OPERANDI_WINDOWS_SSH:-}}"
    DISTRO="${OPERANDI_LINUX_WSL_DISTRO:-Debian}"
fi
BY_HAND="On GitHub instead: Actions > CI > Run workflow, branch $BRANCH."
[ -n "$LOGIN" ] || stop "no Linux machine named (OPERANDI_LINUX_WSL=user@host). $BY_HAND"

# Runs a one-line command on that machine. Windows' cmd sits in between for
# WSL, so the command goes over in double quotes, which cmd leaves alone: no
# double quotes or $ in it.
remote() {
    if [ -n "$DISTRO" ]; then
        ssh -n -o ConnectTimeout=10 -o BatchMode=yes "$LOGIN" "wsl -d $DISTRO -- sh -c \"cd && $1\""
    else
        ssh -n -o ConnectTimeout=10 -o BatchMode=yes "$LOGIN" "$1"
    fi
}
remote "true" >/dev/null 2>&1 || stop "can't reach $LOGIN${DISTRO:+ (WSL $DISTRO)}. $BY_HAND"

REPO="${OPERANDI_LINUX_CHECK_REPO:-Development/Operandi-linux-check}"
ALL=0
case "$BRANCH" in merge-train/*) ALL=1 ;; esac
say "$BRANCH ($(printf '%.9s' "$COMMIT")) on $LOGIN${DISTRO:+ (WSL $DISTRO)}"
# The lock covers the checkout too: a second run must not switch the files
# under the first.
remote "mkdir -p $REPO && cd $REPO && flock .linux-check.lock sh -c '(test -d .git || git init -q) && git fetch -q $GITHUB $COMMIT && git checkout -q -f --detach $COMMIT && git clean -q -f -d -e .linux-check.lock && OPERANDI_LINUX_CHECK_LOCKED=1 OPERANDI_LINUX_CHECK_ALL=$ALL OPERANDI_LINUX_CHECK_JOBS=${OPERANDI_LINUX_CHECK_JOBS:-6} nice -n 10 sh scripts/linux-check.sh --here'"
