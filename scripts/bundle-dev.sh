#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
CARGO_BIN="${CARGO_BIN:-$HOME/.cargo/bin/cargo}"
# QA apps are always optimized: debug builds draw large meshes many times
# slower, which reads as a bug when someone is testing a tool. They use the
# `qa` profile (Cargo.toml): optimized like release but incremental, so a
# rebuild after a small app change takes seconds instead of about a minute.
# OPERANDI_DEV_PROFILE=release builds exactly what a release ships; pass
# OPERANDI_DEV_PROFILE=debug only on purpose. Either way other than `qa`,
# the app name says which.
PROFILE="${OPERANDI_DEV_PROFILE:-qa}"
# OPERANDI_CYCLES=1 adds the Cycles renderer (File > Render Viewport);
# run scripts/build-cycles.sh once first.
FEATURES=""
[ "${OPERANDI_CYCLES:-0}" = 1 ] && FEATURES="cycles"
# USD import and export (File > Open/Import a .usd*, File > Export ▸ USD)
# are on by default on macOS (docs/BEHAVIOR-USD-IMPORT.md, U0); they need
# scripts/build-usd.sh's development/usd/install, which this builds once
# when it's missing. OPERANDI_USD=0 leaves USD out.
[ "$(uname)" = Darwin ] && : "${OPERANDI_USD:=1}"
if [ "${OPERANDI_USD:-0}" = 1 ]; then
    FEATURES="${FEATURES:+$FEATURES,}usd"
    [ -f development/usd/install/lib/liboperandi_usd.dylib ] || scripts/build-usd.sh
    # The bundled Hydra renderer kit (Storm) shares that OpenUSD. Its
    # build is incremental (seconds when nothing changed). OPERANDI_HYDRA=0
    # leaves it out.
    if [ "${OPERANDI_HYDRA:-1}" = 1 ]; then
        scripts/build-hydra-helper.sh >/dev/null
        HYDRA_KIT=development/hydra/kit/hydra
        # Nothing of Arnold's goes into the app: Arnold is its own kit
        # (operandi-kit-arnold), installed like any other.
    fi
fi
# Python scripting is always on (default feature `python`, Jason
# 2026-11-30). The app links and carries the pinned CPython, which
# scripts/fetch-python.sh puts in development/python (run here the first
# time). OPERANDI_PYTHON_BUILD=system links the python3 on PATH without
# carrying it (that app runs only on this Mac); OPERANDI_PYTHON_BUILD=0
# leaves Python out.
PYTHON_INSTALL=""
NO_DEFAULT=""
case "${OPERANDI_PYTHON_BUILD:-1}" in
    0) NO_DEFAULT="--no-default-features" ;;
    system)
        PYO3_PYTHON="$(command -v python3)"
        export PYO3_PYTHON
        ;;
    *)
        [ -f development/python/pyo3-config.txt ] && [ -x development/python/python/bin/python3 ] ||
            scripts/fetch-python.sh
        PYTHON_INSTALL="$(cd development/python/python && pwd -P)"
        PYO3_CONFIG_FILE="$(cd development/python && pwd -P)/pyo3-config.txt"
        OPERANDI_PYTHON_BUILD_HOME="$PYTHON_INSTALL"
        export PYO3_CONFIG_FILE OPERANDI_PYTHON_BUILD_HOME
        ;;
esac
# Python and physics are on by default. Physics joined the defaults on
# 2026-12-09 (maintainer). If any is disabled, name the others. Painting
# is always built in (2026-12-11).
if [ "${OPERANDI_PHYSICS:-1}" = 0 ]; then
    NO_DEFAULT="--no-default-features"
fi
if [ -n "$NO_DEFAULT" ]; then
    [ "${OPERANDI_PHYSICS:-1}" != 0 ] && FEATURES="${FEATURES:+$FEATURES,}physics"
    [ "${OPERANDI_PYTHON_BUILD:-1}" != 0 ] && FEATURES="${FEATURES:+$FEATURES,}python"
fi
[ -n "$FEATURES" ] && FEATURES="--features $FEATURES"
CARGO_PROFILE="$PROFILE"
[ "$PROFILE" = debug ] && CARGO_PROFILE=dev
# Test builds hide this machine's folders in crash reports
# (scripts/remap-paths.sh). Off for everyday QA builds: new flags rebuild
# everything once.
if [ "${OPERANDI_REMAP_PATHS:-0}" = 1 ]; then
    . scripts/remap-paths.sh
    remap_build_paths
fi
# shellcheck disable=SC2086
"$CARGO_BIN" build --locked --profile "$CARGO_PROFILE" -p operandi-app $NO_DEFAULT $FEATURES
STAGE=$(mktemp -d /tmp/operandi-rust-bundle.XXXXXX)
trap 'rm -rf "$STAGE"' EXIT
# Every QA build from every branch lands in one folder,
# ~/Developer/Operandi-Builds, as "Operandi <branch> <commit>.app" (or
# "<OPERANDI_DEV_NAME> <commit>.app"). A new build replaces the older builds
# with the same name, so there is one app per branch. Each name gets its own
# bundle id so two branches can run side by side.
COMMIT="$(git rev-parse --short HEAD 2>/dev/null || echo unknown)$(git diff --quiet HEAD 2>/dev/null || echo +)"
BRANCH="$(git rev-parse --abbrev-ref HEAD 2>/dev/null || echo unknown)"
[ "$BRANCH" = HEAD ] && BRANCH=detached
BRANCH="$(printf '%s' "${BRANCH#claude/}" | sed 's#^codex/##; s#/#-#g; s#[^A-Za-z0-9._-]#-#g')"
DEV_BUNDLE_NAME="${OPERANDI_DEV_NAME:-Operandi $BRANCH}"
[ "$PROFILE" = qa ] || DEV_BUNDLE_NAME="$DEV_BUNDLE_NAME $PROFILE"
ID_SUFFIX="$(printf '%s' "$DEV_BUNDLE_NAME" | tr 'A-Z' 'a-z' | sed 's#[^a-z0-9]\{1,\}#-#g; s#^-##; s#-$##')"
DEV_BUNDLE_ID="${OPERANDI_DEV_ID:-org.operandi.dev.$ID_SUFFIX}"
APP_NAME="$DEV_BUNDLE_NAME $COMMIT"
STAGED_BUNDLE="$STAGE/$APP_NAME.app"
OUTPUT_ROOT="${OPERANDI_DEV_OUTPUT:-$HOME/Developer/Operandi-Builds}"
BUNDLE="$OUTPUT_ROOT/$APP_NAME.app"
mkdir -p "$OUTPUT_ROOT"
# Shared with scripts/release-macos.sh: binary, Info.plist, icons, Cycles
# libraries and licence texts.
. scripts/macos-app-bundle.sh
CYCLES_INSTALL=""
[ "${OPERANDI_CYCLES:-0}" = 1 ] && CYCLES_INSTALL=development/cycles/install
USD_INSTALL=""
[ "${OPERANDI_USD:-0}" = 1 ] && USD_INSTALL=development/usd/install
PROFILE="$PROFILE" USD_INSTALL="$USD_INSTALL" HYDRA_KIT="${HYDRA_KIT:-}" PYTHON_INSTALL="$PYTHON_INSTALL" assemble_app "$STAGED_BUNDLE" "$DEV_BUNDLE_NAME" "$DEV_BUNDLE_ID" 0.1.1 1 "$STAGE" $CYCLES_INSTALL
PLIST="$STAGED_BUNDLE/Contents/Info.plist"
/usr/libexec/PlistBuddy -c 'Add :LSEnvironment dict' "$PLIST"
# The window title names the build (commit and time) so QA can tell
# rebuilds of the same app apart.
BUILD_LABEL="$COMMIT $(date '+%b %d %H:%M')"
/usr/libexec/PlistBuddy -c "Add :LSEnvironment:OPERANDI_DEV_TITLE string $DEV_BUNDLE_NAME · build $BUILD_LABEL" "$PLIST"
if [ -n "${OPERANDI_DEV_DATA:-}" ]; then
    /usr/libexec/PlistBuddy -c "Add :LSEnvironment:OPERANDI_DEV_DATA string $OPERANDI_DEV_DATA" "$PLIST"
fi
for lib in "$STAGED_BUNDLE"/Contents/Frameworks/*.dylib; do
    [ -e "$lib" ] || continue
    codesign --force --sign - "$lib"
done
# The Hydra kit's helper is code too.
if [ -d "$STAGED_BUNDLE/Contents/Resources/kits" ]; then
    find "$STAGED_BUNDLE/Contents/Resources/kits" -type f -perm -u+x -path '*/bin/*' -exec codesign --force --sign - {} +
fi
# Python's extension modules are code too.
if [ -n "$PYTHON_INSTALL" ]; then
    find "$STAGED_BUNDLE/Contents/Resources/python" -name '*.so' -exec codesign --force --sign - {} +
fi
codesign --force --sign - "$STAGED_BUNDLE"
codesign --verify --deep --strict "$STAGED_BUNDLE"
# Only replace this script's own generated bundles, never an installed app:
# the same name followed by a single commit word (hex, maybe "+").
for old in "$OUTPUT_ROOT/$DEV_BUNDLE_NAME "*.app; do
    [ -e "$old" ] || continue
    rest="${old#"$OUTPUT_ROOT/$DEV_BUNDLE_NAME "}"
    case "$rest" in
        *" "*) continue ;;
        [0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]*.app|unknown*.app) rm -rf "$old" ;;
    esac
done
rm -rf "$BUNDLE"
ditto --norsrc --noextattr "$STAGED_BUNDLE" "$BUNDLE"
xattr -dr com.apple.FinderInfo "$BUNDLE" 2>/dev/null || true
xattr -dr com.apple.ResourceFork "$BUNDLE" 2>/dev/null || true
codesign --verify --deep --strict "$BUNDLE"
# A stable link in this checkout's development/ folder points at the newest
# build. Skip it when the output folder IS development/: the link would
# replace the app it points to (the old self-pointing symlink trap).
mkdir -p development
LINK="development/$DEV_BUNDLE_NAME.app"
if [ "$(cd "$OUTPUT_ROOT" && pwd -P)" != "$(cd development && pwd -P)" ]; then
    if [ -L "$LINK" ] || [ ! -e "$LINK" ]; then
        rm -f "$LINK"
        ln -s "$BUNDLE" "$LINK"
    fi
fi
# Python inside the app: the link order always; the live import check
# (it opens the app briefly) with OPERANDI_PYTHON_CHECK=1.
if [ -n "$PYTHON_INSTALL" ]; then
    OPERANDI_PYTHON_CHECK_LIVE="${OPERANDI_PYTHON_CHECK:-0}" scripts/check-bundled-python.sh "$BUNDLE" >&2
fi
printf '%s\n' "$BUNDLE"
