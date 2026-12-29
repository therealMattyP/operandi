#!/bin/sh
# Builds liboperandi_cycles (Cycles + Operandi's C bridge) into
# development/cycles/install/lib, ready for `--features cycles`.
#
#   scripts/build-cycles.sh            # Blender's precompiled libraries (macOS, Windows, Linux x64)
#   scripts/build-cycles.sh --system   # libraries already installed on this machine (Homebrew, apt...)
#
# GPU rendering: Metal on macOS. On Linux and Windows, NVIDIA (CUDA, plus
# OptiX for RTX cards) and AMD (HIP) each switch on when their compiler is
# installed here (nvcc from the CUDA Toolkit 12.x, hipcc from ROCm or AMD's
# HIP SDK 6.x): the GPU programs
# ("kernels") are compiled ahead of time and shipped in share/cycles/lib, so
# users need only their graphics driver (plus AMD's HIP runtime on Linux).
# A back end whose compiler is missing stays off, so a build never offers a
# GPU it can't render on. See docs/RELEASE_BUILDS.md, "GPU rendering".
#   OPERANDI_CYCLES_GPU=0         CPU only (and Metal on macOS)
#   OPERANDI_CYCLES_GPU=require   stop unless both CUDA and HIP are found
#                                 (release builds that must have the GPU)
#   OPERANDI_CYCLES_OPTIX=0       CUDA without OptiX
#
# Cycles is pinned to one commit so every machine builds the same renderer,
# plus the patches in crates/operandi-cycles/cycles/patches.
# Enabled: CPU, Metal on macOS, CUDA and HIP when their compilers are here
# with OptiX (above), OpenImageDenoise, and OpenVDB with NanoVDB (smoke, fire
# and VDB Volumes in renders: this Cycles keeps 3D images only as NanoVDB).
# With --system, OpenVDB must be 11 or newer (older NanoVDB headers lack what
# Cycles calls). Switched off for now: oneAPI, HIP RT, OSL, OpenSubdiv, USD
# and Alembic.
set -eu
cd "$(dirname "$0")/.."
CYCLES_URL="${CYCLES_URL:-https://projects.blender.org/blender/cycles.git}"
CYCLES_COMMIT=3eb35f85996baa6c1b2e19bf297b22745c85e321 # main, 2026-10-26 (Cycles 5.3.0 alpha)
# Git Bash on Windows: CMake needs C:/... paths, not /c/...
HERE="$PWD"
command -v cygpath >/dev/null 2>&1 && HERE="$(cygpath -m "$PWD")"
ROOT="$HERE/development/cycles"
# python.org's Windows installer adds `python`, not `python3`, and Windows'
# own `python3` may be a Microsoft Store shortcut that doesn't run Python.
PYTHON=python3
"$PYTHON" -c "" >/dev/null 2>&1 || PYTHON=python
SRC="$ROOT/src"
# OPERANDI_CYCLES_OUT (a folder under the repo) keeps a second build apart
# from the normal one, e.g. the older-Linux container build; the Cycles
# download in development/cycles/src is shared.
OUT="$ROOT"
[ -n "${OPERANDI_CYCLES_OUT:-}" ] && OUT="$HERE/$OPERANDI_CYCLES_OUT"
BUILD="$OUT/build"
INSTALL="$OUT/install"
SYSTEM_LIBS=OFF
[ "${1:-}" = "--system" ] && SYSTEM_LIBS=ON

mkdir -p "$ROOT"
if [ ! -d "$SRC/.git" ]; then
    git clone --filter=blob:none "$CYCLES_URL" "$SRC"
fi
git -C "$SRC" fetch --quiet origin "$CYCLES_COMMIT" 2>/dev/null || true
git -C "$SRC" -c advice.detachedHead=false checkout --quiet "$CYCLES_COMMIT"
# Operandi's few changes to Cycles, applied once on top of the pinned commit
# (skipped when already there). Each patch says what it is for.
for patch in crates/operandi-cycles/cycles/patches/*.patch; do
    [ -e "$patch" ] || continue
    if ! (cd "$SRC" && git apply --reverse --check -p1 "$HERE/$patch") 2>/dev/null; then
        (cd "$SRC" && git apply -p1 "$HERE/$patch")
    fi
done

if [ "$SYSTEM_LIBS" = OFF ]; then
    # Downloads only this platform's library pack (large: several GB, once).
    git lfs version >/dev/null 2>&1 || { echo "git-lfs is required (brew install git-lfs)"; exit 1; }
    (cd "$SRC" && "$PYTHON" src/cmake/make_update.py --no-cycles)
fi

# ---- GPU back ends (Linux and Windows)
# The first compiler found: on the PATH, then where its installer puts it.
find_compiler() {
    name=$1
    shift
    command -v "$name" 2>/dev/null && return 0
    for dir in "$@"; do
        [ -n "$dir" ] || continue
        for exe in "$dir/bin/$name" "$dir/bin/$name.exe" "$dir/bin/$name.bat"; do
            [ -f "$exe" ] && { printf '%s\n' "$exe"; return 0; }
        done
    done
    return 1
}
CUDA=OFF
HIP=OFF
OPTIX=OFF
OPTIX_DIR=""
OPTIX_URL="${OPTIX_URL:-https://github.com/NVIDIA/optix-dev.git}"
OPTIX_TAG=v8.0.0
# NVIDIA cards from the GTX 900 series (sm_50) to the RTX 50 series
# (sm_120), plus PTX (compute_75) the driver compiles for newer cards.
# Kepler (sm_3x) is too old for CUDA 12; an architecture the toolkit lacks
# is skipped with a warning. Building them takes a while, once per Cycles
# version. (CMake finds nvcc and hipcc itself, the same way as below.)
CUDA_ARCHS="sm_50;sm_52;sm_60;sm_61;sm_70;sm_75;sm_86;sm_89;sm_120;compute_75"
if [ "$(uname)" != Darwin ] && [ "${OPERANDI_CYCLES_GPU:-1}" != 0 ]; then
    if NVCC="$(find_compiler nvcc "${CUDA_PATH:-}" /usr/local/cuda)"; then
        CUDA=ON
        echo "CUDA: kernels built with $NVCC"
    fi
    if HIPCC="$(find_compiler hipcc "${HIP_PATH:-}" /opt/rocm)"; then
        HIP=ON
        echo "HIP: kernels built with $HIPCC"
    fi
    if [ "${OPERANDI_CYCLES_GPU:-1}" = require ] && [ "$CUDA$HIP" != ONON ]; then
        echo "OPERANDI_CYCLES_GPU=require: need nvcc (CUDA Toolkit 12) and hipcc (ROCm / HIP SDK 6);"
        echo "found CUDA=$CUDA HIP=$HIP. See docs/RELEASE_BUILDS.md, \"GPU rendering\"."
        exit 1
    fi
    [ "$CUDA" = ON ] || echo "CUDA: no nvcc found, NVIDIA GPU rendering stays off"
    # OptiX (NVIDIA's ray tracing on RTX cards) comes with CUDA: its
    # kernels are compiled with nvcc against NVIDIA's OptiX headers, pinned
    # here and downloaded once (the driver supplies OptiX itself). 8.0 is
    # the oldest Cycles takes and runs on the most drivers (R535+).
    # OPERANDI_CYCLES_OPTIX=0 leaves it out. Jason chose to ship it the way
    # Blender does (2026-12-01); its licence note is in docs/DEPENDENCIES.md.
    if [ "$CUDA" = ON ] && [ "${OPERANDI_CYCLES_OPTIX:-1}" != 0 ]; then
        OPTIX_DIR="$ROOT/optix"
        if [ ! -f "$OPTIX_DIR/include/optix.h" ]; then
            rm -rf "$OPTIX_DIR"
            git clone --quiet --depth 1 --branch "$OPTIX_TAG" "$OPTIX_URL" "$OPTIX_DIR"
        fi
        git -C "$OPTIX_DIR" describe --tags --exact-match 2>/dev/null | grep -qx "$OPTIX_TAG" ||
            { echo "$OPTIX_DIR isn't OptiX $OPTIX_TAG; delete it and run again"; exit 1; }
        OPTIX=ON
        echo "OptiX: headers $OPTIX_TAG"
    fi
    [ "$HIP" = ON ] || echo "HIP: no hipcc found, AMD GPU rendering stays off"
fi

GENERATOR=""
command -v ninja >/dev/null 2>&1 && GENERATOR="-G Ninja"
# On Windows, Ninja only finds the compiler inside a Visual Studio developer
# prompt; otherwise CMake's default Visual Studio generator finds it itself.
case "$(uname)" in
    MINGW* | MSYS* | CYGWIN*) [ -n "${VCINSTALLDIR:-}" ] || GENERATOR="" ;;
esac
# shellcheck disable=SC2086
cmake -S crates/operandi-cycles/cycles -B "$BUILD" $GENERATOR \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_INSTALL_PREFIX="$INSTALL" \
    -DCYCLES_SOURCE_DIR="$SRC" \
    -DWITH_LIBS_PRECOMPILED=$([ "$SYSTEM_LIBS" = ON ] && echo OFF || echo ON) \
    -DWITH_CYCLES_ALEMBIC=OFF \
    -DWITH_CYCLES_OPENIMAGEDENOISE=ON \
    -DWITH_CYCLES_OPENSUBDIV=OFF \
    -DWITH_CYCLES_OPENVDB=ON \
    -DWITH_CYCLES_NANOVDB=ON \
    -DWITH_CYCLES_OSL=OFF \
    -DWITH_CYCLES_USD=OFF \
    -DWITH_CYCLES_HYDRA_RENDER_DELEGATE=OFF \
    -DWITH_CYCLES_PATH_GUIDING=OFF \
    -DWITH_CYCLES_DEVICE_CUDA=$CUDA \
    -DWITH_CYCLES_CUDA_BINARIES=$CUDA \
    -DWITH_CYCLES_DEVICE_OPTIX=$OPTIX \
    -DOPTIX_ROOT_DIR="$OPTIX_DIR" \
    -DWITH_CYCLES_DEVICE_HIP=$HIP \
    -DWITH_CYCLES_HIP_BINARIES=$HIP \
    -DWITH_CYCLES_DEVICE_HIPRT=OFF \
    -DWITH_CYCLES_DEVICE_METAL=$([ "$(uname)" = Darwin ] && echo ON || echo OFF) \
    -DWITH_CYCLES_DEVICE_ONEAPI=OFF \
    -DWITH_CYCLES_EMBREE=ON \
    -DCYCLES_CUDA_BINARIES_ARCH="$CUDA_ARCHS" \
    ${OPERANDI_CYCLES_CMAKE_ARGS:-}
cmake --build "$BUILD" --config Release --target operandi_cycles
# The GPU kernels live in Cycles' own (excluded-from-all) folders, so
# they're named here. Each compile takes several GB of memory, so only a
# few run at once (OPERANDI_CYCLES_KERNEL_JOBS, default 4).
KERNELS=""
[ "$CUDA" = ON ] && KERNELS="$KERNELS cycles_kernel_cuda"
[ "$OPTIX" = ON ] && KERNELS="$KERNELS cycles_kernel_optix"
[ "$HIP" = ON ] && KERNELS="$KERNELS cycles_kernel_hip"
if [ -n "$KERNELS" ]; then
    # shellcheck disable=SC2086
    cmake --build "$BUILD" --config Release --parallel "${OPERANDI_CYCLES_KERNEL_JOBS:-4}" --target $KERNELS
fi
cmake --install "$BUILD" --config Release

# The precompiled pack ships some libraries (Embree, TBB, OpenImageIO,
# OpenColorIO, OpenEXR...) as shared libraries the bridge loads through
# @rpath. Copy them, and what they load in turn, next to the bridge so tests,
# examples and app bundles find them in one folder. Linux and Windows use
# scripts/gather-cycles-libs.py below.
if [ "$SYSTEM_LIBS" = OFF ] && [ "$(uname)" = Darwin ]; then
    pending="$INSTALL/lib/liboperandi_cycles.dylib"
    while [ -n "$pending" ]; do
        next=""
        for lib in $pending; do
            for dep in $(otool -L "$lib" | awk '/@rpath\//{sub("@rpath/","",$1); print $1}'); do
                [ -e "$INSTALL/lib/$dep" ] && continue
                found=$(find "$SRC/lib/macos_arm64" -name "$dep" -type f | head -1)
                [ -n "$found" ] || { echo "Missing $dep in the library pack"; exit 1; }
                cp "$found" "$INSTALL/lib/$dep"
                next="$next $INSTALL/lib/$dep"
            done
        done
        pending="$next"
    done
    # OpenImageDenoise loads its GPU back ends (Metal) at run time, so
    # otool doesn't list them; copy them too.
    find "$SRC/lib/macos_arm64" -name 'libOpenImageDenoise_device_*.dylib' -type f \
        -exec cp {} "$INSTALL/lib/" \;
fi

if [ "$SYSTEM_LIBS" = OFF ]; then
    case "$(uname)" in
        Linux)
            "$PYTHON" scripts/gather-cycles-libs.py "$INSTALL/lib/liboperandi_cycles.so" \
                "$SRC/lib/linux_x64" "$INSTALL/lib" ;;
        MINGW* | MSYS* | CYGWIN*)
            # Windows puts DLLs in bin/ (lib/ holds the import library).
            "$PYTHON" scripts/gather-cycles-libs.py "$INSTALL/bin/operandi_cycles.dll" \
                "$SRC/lib/windows_x64" "$INSTALL/bin" ;;
    esac
fi

# Metal compiles Cycles' kernels from source on first use, so ship the
# kernel and util headers (about 4 MB), plus Cycles' licence texts.
RES="$INSTALL/share/cycles"
rm -rf "$RES/source"
for dir in kernel util; do
    (cd "$SRC/src" && find "$dir" \( -name '*.h' -o -name '*.metal' \) -print) | while read -r f; do
        mkdir -p "$RES/source/$(dirname "$f")"
        cp "$SRC/src/$f" "$RES/source/$f"
    done
done
# The precompiled GPU kernels (compressed .cubin / .fatbin), where Cycles
# looks for them: <resources>/lib.
rm -rf "$RES/lib"
if [ -n "$KERNELS" ]; then
    mkdir -p "$RES/lib"
    find "$BUILD/cycles/src/kernel/device" \( -name '*.cubin.zst' -o -name '*.ptx.zst' -o -name '*.fatbin.zst' \) \
        -exec cp {} "$RES/lib/" \;
    echo "GPU kernels: $(ls "$RES/lib" | wc -l | tr -d ' ') files in $RES/lib"
fi
mkdir -p "$RES/license"
cp "$SRC"/src/doc/license/*-license.txt "$SRC"/src/doc/license/readme.txt "$RES/license/"
echo "Installed $(ls "$INSTALL"/lib/*operandi_cycles* | head -1)"
