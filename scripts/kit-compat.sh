#!/usr/bin/env bash
# Do the published kits still load and work as they did?
#
#   scripts/kit-compat.sh           run them, compare with the saved report
#   scripts/kit-compat.sh --save    run them, save the report as the new one
#
# Downloads each kit in fixtures/kit-corpus/kits.txt at its commit (once, to
# target/kit-corpus), adds the kits in this repository, and installs, turns
# on, uses and removes each one in a test app without a window. The report
# (fixtures/kit-corpus/report.txt) lists every part each kit registers and
# what each of its commands, menu entries and buttons said and did.
#
# A kit whose outside program isn't installed (Octane, Plasticity) answers
# "not running"; that answer is what gets compared. Helper programs aren't
# built, so for STEP and the renderers only what they register is checked. The saved report is from
# Linux, as CI runs it.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
CORPUS=$ROOT/target/kit-corpus
SAVED=$ROOT/fixtures/kit-corpus/report.txt
SAVE=0
case "${1:-}" in
"") ;;
--save) SAVE=1 ;;
*)
    sed -n '2,5p' "$0" >&2
    exit 2
    ;;
esac

mkdir -p "$CORPUS/git"
rm -rf "$CORPUS/kits"
mkdir -p "$CORPUS/kits"
while read -r repo commit; do
    case "$repo" in "" | "#"*) continue ;; esac
    git=$CORPUS/git/$repo
    # --git-dir, not -C: the cloud's saved copy of target/ keeps this folder
    # but empties it, and from there -C finds Operandi's own repository, whose
    # archive of an untracked folder is empty and no error.
    if ! git --git-dir="$git" cat-file -e "$commit^{commit}" 2>/dev/null; then
        git init --quiet --bare "$git"
        git --git-dir="$git" fetch --quiet --depth 1 \
            "https://github.com/operandi3d/$repo" "$commit"
    fi
    mkdir "$CORPUS/kits/$repo"
    git --git-dir="$git" archive "$commit" | tar -x -C "$CORPUS/kits/$repo"
done <fixtures/kit-corpus/kits.txt
mkdir "$CORPUS/kits/in-repo"
cp -R examples/kits "$CORPUS/kits/in-repo/examples"
cp -R kits/hydra "$CORPUS/kits/in-repo/hydra"
cp -R fixtures/kit-api "$CORPUS/kits/in-repo/kit-api"

# Helper programs come with a kit's release, not its source. An empty one
# stands in, so the importer or renderer it belongs to still registers.
while IFS= read -r manifest; do
    sed -n 's/^linux-x86_64 *= *"\(.*\)"$/\1/p' "$manifest" | while IFS= read -r helper; do
        program=$(dirname "$manifest")/$helper
        [ -e "$program" ] && continue
        mkdir -p "$(dirname "$program")"
        printf '#!/bin/sh\nexit 1\n' >"$program"
        chmod +x "$program"
    done
done < <(find "$CORPUS/kits" -name kit.toml)

# A home of its own: a kit that writes beside the person's files, or reads
# another program's settings, must not find this machine's.
REAL_HOME=$HOME
KIT_HOME=$(mktemp -d)
mkdir "$KIT_HOME/Desktop" # where the After Effects kit writes by default
trap 'rm -rf "$KIT_HOME"' EXIT
REPORT=$CORPUS/report.txt
rm -f "$REPORT"
# Kits with a program of their own (kit API 4) run in the app's program.
cargo build --locked ${KIT_COMPAT_SCOPE:---workspace} --bin operandi-app
HOME=$KIT_HOME \
    CARGO_HOME=${CARGO_HOME:-$REAL_HOME/.cargo} \
    RUSTUP_HOME=${RUSTUP_HOME:-$REAL_HOME/.rustup} \
    OPERANDI_KIT_COMPAT=$CORPUS/kits \
    OPERANDI_KIT_COMPAT_REPORT=$REPORT \
    cargo test --locked ${KIT_COMPAT_SCOPE:---workspace} --bins \
    -- --ignored --nocapture published_kits_report with_the_app_program

if [ "$SAVE" = 1 ]; then
    cp "$REPORT" "$SAVED"
    echo "Saved $SAVED"
elif diff -u "$SAVED" "$REPORT"; then
    echo "Every published kit loads and answers as saved."
else
    echo "A published kit changed (- saved, + now). A kit whose files didn't" >&2
    echo "change must not see a change: docs/KITS.md, \"Published kits\"." >&2
    exit 1
fi
