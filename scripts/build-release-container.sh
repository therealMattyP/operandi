#!/bin/sh
# Builds the Linux release inside an older Linux (Rocky Linux 8, glibc 2.28)
# with podman, so the AppImage also runs on older distributions. Same output
# as scripts/build-release.sh on Linux. Needs podman (sudo apt install podman).
#
# The container's Cycles build goes in development/cycles-rocky8, its
# Hydra kit build in development/hydra-rocky8, its USD bridge in
# development/usd-rocky8 and its Rust build in target-rocky8, beside the
# normal ones; the Cycles download (development/cycles/src) is shared.
set -eu
cd "$(dirname "$0")/.."
# The image is tagged with its Containerfile's checksum, so checkouts on
# different branches (one with the GPU compilers, one without) never swap
# each other's image under one shared name.
IMAGE="operandi-linux-build:rocky8-$(cksum < scripts/linux-build-container/Containerfile | cut -d' ' -f1)"
podman build -t "$IMAGE" scripts/linux-build-container
OUTPUT="${OPERANDI_RELEASE_OUTPUT:-$HOME/Developer/Operandi-Builds}"
mkdir -p "$OUTPUT" "$HOME/.cache/operandi-container-cargo" "$HOME/.cache/operandi-container-rustup"
# The repo is mounted at /src and the output folder at /out. Cargo's
# download cache stays on the host between runs.
# OPERANDI_DEFAULT_UPDATE_CHANNEL (test builds) and OPERANDI_HYDRA are
# passed through when set.
#
# From a worktree (scripts/new-worktree.sh), git's own folder lives in the
# main checkout, so it is mounted at the same path (read-only) for the
# build's commit stamp; and when the worktree has no Cycles download of
# its own, the main checkout's development/cycles/src (Blender's library
# pack, which the Hydra kit uses too) is mounted in its place.
set --
COMMON="$(cd "$(git rev-parse --git-common-dir)" && pwd)"
if [ "$COMMON" != "$PWD/.git" ]; then
    set -- "$@" -v "$COMMON:$COMMON:ro"
    MAIN_SRC="$(dirname "$COMMON")/development/cycles/src"
    if [ ! -d development/cycles/src/lib ] && [ -d "$MAIN_SRC/lib" ]; then
        mkdir -p development/cycles/src
        set -- "$@" -v "$MAIN_SRC:/src/development/cycles/src"
    fi
fi
# shellcheck disable=SC2086
podman run --rm "$@" \
    -v "$PWD:/src:Z" -v "$OUTPUT:/out:Z" \
    -v "$HOME/.cache/operandi-container-cargo:/root/.cargo/registry:Z" \
    -v "$HOME/.cache/operandi-container-rustup:/root/.rustup:Z" \
    -w /src \
    -e OPERANDI_CYCLES_OUT=development/cycles-rocky8 \
    -e OPERANDI_HYDRA_OUT=development/hydra-rocky8 \
    -e OPERANDI_USD_OUT=development/usd-rocky8 \
    -e CARGO_TARGET_DIR=/src/target-rocky8 \
    -e OPERANDI_RELEASE_OUTPUT=/out \
    -e OPERANDI_CYCLES_GPU="${OPERANDI_CYCLES_GPU:-require}" \
    ${OPERANDI_DEFAULT_UPDATE_CHANNEL:+-e OPERANDI_DEFAULT_UPDATE_CHANNEL="$OPERANDI_DEFAULT_UPDATE_CHANNEL"} \
    ${OPERANDI_HYDRA:+-e OPERANDI_HYDRA="$OPERANDI_HYDRA"} \
    "$IMAGE" scripts/build-release.sh
