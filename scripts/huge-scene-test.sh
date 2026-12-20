#!/bin/sh
# The huge-scene test (guardrails G3, 2026-12-06; docs/HUGE_SCENE_TEST.md):
# the three made-up 20-million-triangle scenes through import, first
# picture, orbit, select, hide, a point move, undo, journal, save and
# close, each scene in its own process so its memory peak is its own.
# Fails when any number's middle value over the runs is over its limit in
# crates/operandi-app/src/tools/huge_scene_limits.txt, naming the action
# (nightly runs each scene three times, so one noisy run can't fail it).
#
#   scripts/huge-scene-test.sh --machine windows-box
#   scripts/huge-scene-test.sh --machine mac --scenes "a c"
#   scripts/huge-scene-test.sh --machine mac --write-limits   # first night
#   scripts/huge-scene-test.sh --scale 0.01                   # quick try
#
# --write-limits runs without checking, then sets this machine's limits to
# the numbers plus 20% (with floors, so noise can't fail a fast action) in
# the limits file, for a pull request. --repeat 2 runs each scene twice
# and reports how far the two runs differ (the limits are useless if two
# runs of one commit differ by more than 5%).
#
# Results: $OPERANDI_HUGE_OUT (default development/huge-scene) gets
# results.txt (every HUGE line), one log per scene, and report.md.
# The scenes are generated once into $OPERANDI_HUGE_DIR (default
# development/huge-scene/scenes) and kept: about 2.5 GB.
set -u
cd "$(dirname "$0")/.." || exit 1

MACHINE=""
SCENES="a b c"
SCALE=1
WRITE_LIMITS=0
REPEAT=1
while [ $# -gt 0 ]; do
    case "$1" in
        --machine) MACHINE=$2; shift 2 ;;
        --scenes) SCENES=$2; shift 2 ;;
        --scale) SCALE=$2; shift 2 ;;
        --write-limits) WRITE_LIMITS=1; shift ;;
        --repeat) REPEAT=$2; shift 2 ;;
        *) echo "huge-scene-test: unknown argument $1" >&2; exit 2 ;;
    esac
done
if [ "$WRITE_LIMITS" = 1 ] && [ -z "$MACHINE" ]; then
    echo "huge-scene-test: --write-limits needs --machine" >&2
    exit 2
fi

OUT="${OPERANDI_HUGE_OUT:-$PWD/development/huge-scene}"
OPERANDI_HUGE_DIR="${OPERANDI_HUGE_DIR:-$OUT/scenes}"
export OPERANDI_HUGE_DIR
mkdir -p "$OUT" "$OPERANDI_HUGE_DIR"
RESULTS="$OUT/results.txt"
: >"$RESULTS"
LIMITS=crates/operandi-app/src/tools/huge_scene_limits.txt

# Features as each platform's release builds them: Windows carries no
# pinned Python yet (scripts/build-release.sh); elsewhere the defaults,
# linking the pinned CPython as CI and the nightly do.
case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*) set -- --no-default-features ;;
    *)
        [ -f development/python/pyo3-config.txt ] || scripts/fetch-python.sh || exit 1
        PYO3_CONFIG_FILE="$(cd development/python && pwd -P)/pyo3-config.txt"
        OPERANDI_PYTHON_BUILD_HOME="$(cd development/python/python && pwd -P)"
        export PYO3_CONFIG_FILE OPERANDI_PYTHON_BUILD_HOME
        set --
        ;;
esac

COMMIT=$(git log -1 --format='%h %s' 2>/dev/null || echo unknown)
START=$(date +%s)
FAILED=""
for scene in $SCENES; do
    run=1
    while [ "$run" -le "$REPEAT" ]; do
        log="$OUT/$scene-$run.log"
        echo "== scene $scene, run $run"
        # The limits are checked below on the middle of the runs, not by
        # each run: one noisy run mustn't fail the night.
        unset OPERANDI_HUGE_MACHINE
        if OPERANDI_HUGE_SCENE=$scene OPERANDI_HUGE_SCALE=$SCALE OPERANDI_HUGE_RESULTS="$RESULTS" \
            cargo test --locked --release -p operandi-app "$@" huge_scene_actions -- \
            --ignored --nocapture --test-threads 1 >"$log" 2>&1; then
            grep '^HUGE' "$log" | grep -v ' machine \| generated ' | sed 's/^/   /'
        else
            FAILED="$FAILED $scene"
            echo "   FAILED (log: $log):"
            tail -5 "$log" | sed 's/^/   /'
        fi
        run=$((run + 1))
    done
done
TOOK=$(($(date +%s) - START))

# The limits: each number's middle value over the runs (the median; the
# lower middle of two) against this machine's line. Only at full size.
OVER=""
if [ -n "$MACHINE" ] && [ "$WRITE_LIMITS" = 0 ] && [ "$SCALE" = 1 ]; then
    OVER=$(awk -v machine="$MACHINE" '
        FNR == NR {
            sub(/#.*/, "")
            if (NF == 5 && $1 == machine) limit[$2 " " $3 " " $4] = $5
            next
        }
        $1 == "HUGE" && $3 != "machine" && $3 != "generated" {
            ran[$2] = 1
            for (i = 4; i <= NF; i++) {
                split($i, kv, "=")
                k = $2 " " $3 " " kv[1]
                n[k]++
                v[k, n[k]] = kv[2] + 0
            }
        }
        END {
            for (k in limit) {
                if (!(k in n)) {
                    split(k, part, " ")
                    if (part[1] in ran) print k ": the action did not run"
                    continue
                }
                # Sort this number'"'"'s runs (few: insertion sort).
                m = n[k]
                for (i = 1; i <= m; i++) s[i] = v[k, i]
                for (i = 2; i <= m; i++) {
                    x = s[i]
                    for (j = i - 1; j >= 1 && s[j] > x; j--) s[j + 1] = s[j]
                    s[j + 1] = x
                }
                mid = s[int((m + 1) / 2)]
                if (mid > limit[k]) printf "%s: %.2f is over the limit %.2f\n", k, mid, limit[k]
            }
        }' "$LIMITS" "$RESULTS" | sort)
    # A scene whose runs all failed has no numbers: it already failed.
fi

# The report: one table per scene.
{
    if [ -z "$FAILED" ] && [ -z "$OVER" ]; then
        echo "# Huge-scene test: passed${MACHINE:+ on $MACHINE}"
    elif [ -n "$FAILED" ]; then
        echo "# Huge-scene test: FAILED for scene(s)$FAILED${MACHINE:+ on $MACHINE}"
    else
        echo "# Huge-scene test: OVER LIMITS on $MACHINE"
    fi
    if [ -n "$OVER" ]; then
        echo
        echo "Over the limit (the middle of $REPEAT run(s)):"
        echo
        printf '%s\n' "$OVER" | sed 's/^/- /'
    fi
    echo
    echo "Commit \`$COMMIT\`, scale $SCALE, $((TOOK / 60)) min $((TOOK % 60)) s."
    grep -h ' machine ' "$OUT"/*-1.log 2>/dev/null | head -1 | sed 's/^HUGE [a-z_]* machine /Machine: /'
    for scene in $SCENES; do
        label=$(grep -h "^HUGE ${scene}_" "$RESULTS" | head -1 | awk '{print $2}')
        [ -n "$label" ] || continue
        echo
        echo "## $label"
        echo
        echo "| Action | Seconds | Longest frame ms | Frame ms | Worst 5% ms | Peak MB | Card MB | Sent to card MB | Written MB | Draw calls a frame |"
        echo "|---|---|---|---|---|---|---|---|---|---|"
        grep "^HUGE $label " "$RESULTS" | awk '{
            delete v
            for (i = 4; i <= NF; i++) { split($i, kv, "="); v[kv[1]] = kv[2] }
            card = ("card_mb" in v) ? sprintf("%.0f", v["card_mb"]) : "?"
            draws = ("draws" in v) ? sprintf("%.0f", v["draws"]) : ""
            printf "| %s | %.2f | %.0f | %.1f | %.1f | %.0f | %s | %.0f | %.0f | %s |\n",
                $3, v["seconds"], v["stall_ms"], v["frame_ms"], v["frame_p95_ms"],
                v["peak_mb"], card, v["uploaded_mb"], v["written_mb"], draws
        }'
    done
    if grep -qh '^MEMORY' "$OUT"/*-1.log 2>/dev/null; then
        echo
        echo "## Memory by category (first run, MB)"
        echo
        echo "What the scene, undo, drawing lists and picking trees hold, against the process's own figure; unaccounted is what no category explains."
        echo
        grep -h '^MEMORY' "$OUT"/*-1.log | sed 's/^MEMORY /- /; s/_mb=/=/g'
    fi
    if [ "$REPEAT" -gt 1 ]; then
        echo
        echo "## Run-to-run spread"
        echo
        echo "Largest difference between runs of each timed number, as a share of the smaller (aim: under 5%; numbers under 0.25 s or 50 ms are left out)."
        echo
        awk '{
            key = $2 " " $3
            for (i = 4; i <= NF; i++) {
                split($i, kv, "=")
                if (kv[1] != "seconds" && kv[1] != "frame_ms" && kv[1] != "frame_p95_ms") continue
                floor = (kv[1] == "seconds") ? 0.25 : 50
                if (kv[2] < floor) continue
                k = key " " kv[1]
                if (!(k in lo) || kv[2] < lo[k]) lo[k] = kv[2]
                if (!(k in hi) || kv[2] > hi[k]) hi[k] = kv[2]
            }
        } END {
            for (k in lo) printf "- %s: %.1f%%\n", k, (hi[k] - lo[k]) / lo[k] * 100
        }' "$RESULTS" | sort
    fi
} >"$OUT/report.md"
echo
cat "$OUT/report.md"

if [ "$WRITE_LIMITS" = 1 ] && [ -n "$FAILED" ]; then
    echo "huge-scene-test: not writing limits, scene(s)$FAILED failed" >&2
elif [ "$WRITE_LIMITS" = 1 ]; then
    # This machine's lines for the scenes run, from the highest of the
    # runs plus 20%, with floors; every other line is kept as it was.
    for scene in $SCENES; do
        label=$(grep -h "^HUGE ${scene}_" "$RESULTS" | head -1 | awk '{print $2}')
        [ -n "$label" ] || continue
        grep -v "^$MACHINE $label " "$LIMITS" >"$LIMITS.new"
        grep "^HUGE $label " "$RESULTS" | awk -v machine="$MACHINE" -v label="$label" '{
            for (i = 4; i <= NF; i++) {
                split($i, kv, "=")
                m = kv[1]
                if (m == "seconds") floor = 0.25
                else if (m == "stall_ms" || m == "frame_p95_ms") floor = 50
                else if (m == "peak_mb" || m == "written_mb") floor = 64
                else if (m == "draws") floor = 16
                else continue
                # Frame limits only where the action draws frames.
                if ((m == "stall_ms" || m == "frame_p95_ms") && kv[2] == 0) continue
                if (m == "written_mb" && kv[2] == 0) continue
                k = $3 " " m
                if (!(k in most) || kv[2] > most[k]) { most[k] = kv[2]; fl[k] = floor; order[++n] = k }
            }
        } END {
            for (j = 1; j <= n; j++) {
                k = order[j]
                if (seen[k]++) continue
                v = most[k] * 1.2
                if (v < fl[k]) v = fl[k]
                printf "%s %s %s %.2f\n", machine, label, k, v
            }
        }' >>"$LIMITS.new"
        mv "$LIMITS.new" "$LIMITS"
    done
    echo "Limits for $MACHINE written to $LIMITS: review and commit them in a pull request."
fi
[ -z "$FAILED" ] && [ -z "$OVER" ]
