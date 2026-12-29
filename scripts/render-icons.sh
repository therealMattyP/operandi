#!/bin/sh
# Render the icon studio's icons with Cycles (tools/icon-studio/README.md).
#
#   scripts/render-icons.sh                 every icon in tools/icon-studio/icons
#   scripts/render-icons.sh <icon.opscene>  just these
#
# Each icon is rendered straight at 16, 20, 24 and 32 px and at 2× each,
# into development/icon-studio/<slug>/, with a contact sheet at
# development/icon-studio/contact-sheet.png. Extra options go to the
# renderer: --samples <n>, --no-outline, --out <folder>.
#
#   scripts/render-icons.sh --install
#
# also copies every render into
# crates/operandi-app/assets/rendered-icons/<set>/<slug>-<pixels>.png. The
# app draws only the ones listed in crates/operandi-app/assets/
# rendered-icons/icons.txt: install first, then add an
# icon's lines there (the build needs the files to exist).
#
# Needs the Cycles libraries (scripts/build-cycles.sh once).
set -eu
cd "$(dirname "$0")/.."
CARGO_BIN="${CARGO_BIN:-cargo}"
STUDIO=tools/icon-studio/studio.opscene
OUT=development/icon-studio

INPUTS=""
OPTIONS=""
INSTALL=0
while [ $# -gt 0 ]; do
    case "$1" in
        --out) OUT=$2; shift 2 ;;
        --samples) OPTIONS="$OPTIONS --samples $2"; shift 2 ;;
        --install) INSTALL=1; shift ;;
        --*) OPTIONS="$OPTIONS $1"; shift ;;
        *) INPUTS="$INPUTS $1"; shift ;;
    esac
done
[ -n "$INPUTS" ] || INPUTS=tools/icon-studio/icons

# The same optimized, incremental profile as QA builds (bundle-dev.sh).
# The studio is its own developer-tool crate (crates/operandi-icon-studio).
"$CARGO_BIN" build --locked --profile qa -p operandi-icon-studio --features cycles
BIN=target/qa/operandi-icon-studio
rm -rf "$OUT"
# Group the inputs once. Each studio invocation uses one material palette.
# Keep the default studio last so mixed runs leave its sheet at the usual path.
GROUPS_FILE="$OUT/studios.txt"
mkdir -p "$OUT"
for input in $INPUTS; do
    if [ -d "$input" ]; then
        printf '%s\n' "$input"/*.opscene
    else
        printf '%s\n' "$input"
    fi
done | awk '
    FILENAME != "-" { studio[$1] = $2; next }
    {
        slug = $0
        sub(/^.*\//, "", slug)
        sub(/\.opscene$/, "", slug)
        print (slug in studio ? studio[slug] : "studio"), $0
    }
' tools/icon-studio/satin-studios.txt tools/icon-studio/polygon-studios.txt tools/icon-studio/edge-studios.txt tools/icon-studio/vertex-studios.txt tools/icon-studio/uv-studios.txt - > "$GROUPS_FILE"

for group in $(cut -d " " -f 1 "$GROUPS_FILE" | sort -u); do
    scenes=$(awk -v group="$group" '$1 == group { print $2 }' "$GROUPS_FILE")
    if [ "$group" = satin-charcoal ]; then
        # UIC-23: keep the same charcoal silhouette in both themes.
        # shellcheck disable=SC2086
        "$BIN" render $scenes --studio tools/icon-studio/satin-silver.opscene --out "$OUT" --charcoal-outline $OPTIONS
        cp "$OUT/contact-sheet.png" "$OUT/contact-sheet-satin-charcoal.png"
    elif [ "$group" = satin-wires ]; then
        # Reused Animate scenes keep their charcoal masks under the control's own slug.
        # shellcheck disable=SC2086
        "$BIN" render $scenes --studio tools/icon-studio/satin-silver.opscene --out "$OUT" --no-outline --wires $OPTIONS
        cp "$OUT/contact-sheet.png" "$OUT/contact-sheet-satin-wires.png"
    elif [ "$group" = studio ]; then
        # shellcheck disable=SC2086
        "$BIN" render $scenes --studio "$STUDIO" --out "$OUT" $OPTIONS
    else
        # shellcheck disable=SC2086
        "$BIN" render $scenes --studio "tools/icon-studio/$group.opscene" --out "$OUT" --no-outline $OPTIONS
        # Keep the existing Create sheet name on mixed runs.
        sheet=$group
        if [ "$group" = satin-silver ]; then sheet=satin; fi
        cp "$OUT/contact-sheet.png" "$OUT/contact-sheet-$sheet.png"
    fi
done

[ "$INSTALL" = 1 ] || exit 0
ASSETS=crates/operandi-app/assets/rendered-icons
SLUGS=$(for d in "$OUT"/*/; do basename "$d"; done)
for set in dark-outline light-outline; do
    mkdir -p "$ASSETS/$set"
    for slug in $SLUGS; do
        from="$OUT/$slug/$set"
        if [ -d "$OUT/$slug/no-outline" ]; then from="$OUT/$slug/no-outline"; fi
        if [ -d "$OUT/$slug/charcoal-outline" ]; then from="$OUT/$slug/charcoal-outline"; fi
        case "$slug" in
            item-list-*)
                cp "$from/$slug-14.png" "$ASSETS/$set/$slug-14.png"
                cp "$from/$slug-14@2x.png" "$ASSETS/$set/$slug-28.png" ;;
        esac
        # The 16 pt Retina composition can differ from the native 32 pt one.
        cp "$from/$slug-16@2x.png" "$ASSETS/$set/$slug-16@2x.png"
        cp "$from/$slug-16.png" "$ASSETS/$set/$slug-16.png"
        cp "$from/$slug-20.png" "$ASSETS/$set/$slug-20.png"
        cp "$from/$slug-24.png" "$ASSETS/$set/$slug-24.png"
        cp "$from/$slug-32.png" "$ASSETS/$set/$slug-32.png"
        cp "$from/$slug-20@2x.png" "$ASSETS/$set/$slug-40.png"
        cp "$from/$slug-24@2x.png" "$ASSETS/$set/$slug-48.png"
        cp "$from/$slug-32@2x.png" "$ASSETS/$set/$slug-64.png"
        cp "$from/$slug-32@4x.png" "$ASSETS/$set/$slug-128.png"
    done
done
echo "Installed $(echo $SLUGS | wc -w | tr -d ' ') rendered icons into $ASSETS"
