#!/bin/sh
# A merge train (Jason, 2026-11-29): several approved branches merged
# together on top of main and checked once, instead of one merge check
# each. If the train passes, main fast-forwards to it in one push, and
# every branch in it lands.
#
#   scripts/merge-train.sh [--push] <branch> [<branch> ...]
#
# A <branch> is a local branch, a branch on origin (origin/<name> or just
# <name>), or a pull request number (#123 or 123).
#
# 1. Fetches main and the branches, and merges them one by one, in the
#    order given, on top of origin/main. The merges are made without
#    touching any checkout (git merge-tree), so it's safe to run from the
#    main checkout or any worktree. A conflict stops the train and names the
#    branch: leave it out, or merge main into that branch first. New kinds
#    of saved data then get their scene file versions
#    (scripts/scene-features.py record).
# 2. Saves the result as the local branch merge-train/<date-time>. With
#    --push, it also pushes that branch: GitHub runs the quick checks on it
#    (the Mac check's last line shows their result), and the full Linux
#    tests start in WSL (scripts/linux-check.sh, which says how to name the
#    machine).
# 3. Runs scripts/merge-check.sh on that commit (the Mac half; a second
#    check waits for the first, as always), then waits for the Linux tests.
#
# When all three are green, main moves with (after "merge it"):
#   git push origin <train commit>:main
# which is a fast-forward, so a push that isn't one is refused.
#
# When it fails, it prints the two halves to try next (split and bisect).
set -eu
cd "$(dirname "$0")/.."

PUSH=""
if [ "${1:-}" = --push ]; then
    PUSH=1
    shift
fi
if [ $# -lt 1 ]; then
    echo "usage: scripts/merge-train.sh [--push] <branch> [<branch> ...]" >&2
    exit 2
fi
if ! git merge-tree --write-tree HEAD HEAD >/dev/null 2>&1; then
    echo "merge-train: this git is too old for 'git merge-tree --write-tree' (needs 2.38 or later)." >&2
    exit 1
fi

git fetch -q origin main
# Local main must be origin/main (merge-check.sh compares against main).
if [ "$(git rev-parse main)" != "$(git rev-parse origin/main)" ]; then
    echo "merge-train: local main isn't origin/main; update it first (git -C <main checkout> merge --ff-only origin/main)." >&2
    exit 1
fi

NAME=$(git config user.name)
EMAIL=$(git config user.email)
# Every train merge carries this email, and GitHub credits it to whoever owns
# it: a placeholder like "x@x" put a stranger on the contributor list (12-19).
if ! scripts/check-commit-emails.sh --email "$EMAIL"; then
    echo "merge-train: set a real git email first (git config user.email 3344262+manfriday@users.noreply.github.com)." >&2
    exit 1
fi
TIP=$(git rev-parse origin/main)
LANDED=""
for want in "$@"; do
    if printf '%s' "$want" | grep -Eq '^#?[0-9]+$'; then
        pr=${want#\#}
        git fetch -q origin "refs/pull/$pr/head"
        sha=$(git rev-parse FETCH_HEAD)
        label="pull request #$pr"
    else
        if git rev-parse -q --verify "refs/heads/$want" >/dev/null; then
            sha=$(git rev-parse "refs/heads/$want")
        else
            git fetch -q origin "refs/heads/${want#origin/}"
            sha=$(git rev-parse FETCH_HEAD)
        fi
        label="$want"
    fi
    if git merge-base --is-ancestor "$sha" "$TIP"; then
        echo "merge-train: $label is already in the train or main; skipping it."
        continue
    fi
    if ! tree=$(git merge-tree --write-tree --messages "$TIP" "$sha"); then
        echo "merge-train: $label conflicts with main or an earlier branch in the train:" >&2
        printf '%s\n' "$tree" | sed 1d >&2
        echo "merge-train: leave it out, or merge main into it first." >&2
        exit 1
    fi
    tree=$(printf '%s\n' "$tree" | head -1)
    TIP=$(printf 'Merge %s into the merge train\n\nSigned-off-by: %s <%s>\n' "$label" "$NAME" "$EMAIL" |
        git commit-tree "$tree" -p "$TIP" -p "$sha")
    LANDED="$LANDED $want"
    echo "merge-train: + $label ($(git rev-parse --short "$sha"))"
done
if [ -z "$LANDED" ]; then
    echo "merge-train: nothing to merge; every branch is already in main."
    exit 0
fi

# New kinds of saved data get their scene file versions here, in landing
# order (crates/operandi-core/scene-features/README.md): one more commit on
# the train when a branch brought any.
TIP=$(python3 scripts/scene-features.py record --commit "$TIP")

TRAIN="merge-train/$(date +%Y-%m-%d-%H%M%S)"
git branch "$TRAIN" "$TIP"
echo "merge-train: $TRAIN is $(git rev-parse --short "$TIP"):$LANDED"
if [ -n "$PUSH" ]; then
    git push -q origin "$TRAIN"
    echo "merge-train: pushed $TRAIN; GitHub's quick checks run on it."
fi

# The full Linux tests, on our own Linux machine, while the Mac works.
LINUX_LOG=""
LINUX_PID=""
if [ -n "$PUSH" ]; then
    LINUX_LOG=$(mktemp)
    scripts/linux-check.sh "$TRAIN" >"$LINUX_LOG" 2>&1 &
    LINUX_PID=$!
    echo "merge-train: the Linux tests started too (log: $LINUX_LOG)."
fi
# linux_result: waits for them; passes when they passed.
linux_result() {
    if [ -z "$LINUX_PID" ]; then
        echo "merge-train: NOTE, no Linux tests and no quick checks without --push; both are still needed."
        return 0
    fi
    echo "merge-train: waiting for the Linux tests."
    if wait "$LINUX_PID"; then
        tail -3 "$LINUX_LOG"
        return 0
    fi
    grep -E '^(test .* FAILED|linux-check:|test-all:|=== FAILED|error)' "$LINUX_LOG" | tail -30 || true
    echo "merge-train: the Linux tests did NOT pass (whole log: $LINUX_LOG)."
    return 1
}

# A train tests the whole workspace (OPERANDI_MERGE_CHECK_TRAIN): only
# single branches narrow to the crates they changed (Jason, 2026-12-17).
status=0
OPERANDI_MERGE_CHECK_TRAIN=1 OPERANDI_MERGE_CHECK_COMMIT="$TRAIN" scripts/merge-check.sh || status=$?
echo
linux_result || LINUX_FAILED=1
if [ "$status" = 0 ] && [ -z "${LINUX_FAILED:-}" ]; then
    echo
    echo "merge-train: passed. Once GitHub's quick checks are green and Jason says \"merge it\":"
    echo "  git push origin $(git rev-parse "$TIP"):main"
elif [ "$status" = 0 ]; then
    echo "merge-train: the Mac half passed, the Linux half didn't. Don't merge until it does:"
    echo "  scripts/linux-check.sh $TRAIN"
    exit 1
else
    # shellcheck disable=SC2086
    set -- $LANDED
    if [ $# -gt 1 ]; then
        half=$((($# + 1) / 2))
        first=""
        second=""
        i=0
        for b in "$@"; do
            i=$((i + 1))
            if [ "$i" -le "$half" ]; then first="$first $b"; else second="$second $b"; fi
        done
        echo
        echo "merge-train: failed. Split it and try each half:"
        echo "  scripts/merge-train.sh$first"
        echo "  scripts/merge-train.sh$second"
    fi
    exit "$status"
fi
