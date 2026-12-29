#!/bin/sh
# Makes an Operandi release on GitHub: builds macOS (signed and notarized,
# here on the Mac), Linux and Windows (Linux on GitHub's own machine,
# Windows on Jason's Windows PC, through the "Release builds" workflow), then uploads all of them to the
# repo's Releases page in one go.
#
#   scripts/release.sh v0.1.0             build all three and publish
#   scripts/release.sh v0.1.0 --dry-run   only run the checks, change nothing
#   scripts/release.sh v0.1.0 --draft     upload as a draft (only visible to
#                                         you until you press Publish)
#   scripts/release.sh v0.1.0 --platforms mac,linux
#                                         only some platforms
#
# OPERANDI_WINDOWS_SSH=user@host builds Windows over ssh on that machine
# instead of through the workflow: it copies the tagged commit there with a
# git bundle, runs scripts/build-release.sh in its checkout
# (OPERANDI_WINDOWS_SSH_REPO, default Developer/Operandi under its home
# folder) and copies the zip back. That checkout keeps its Cycles build, so
# the machine needs no second copy (docs/RELEASE_BUILDS.md).
#
# A Mac disk image already built for the same commit by an earlier run that
# stopped later on (in release-<tag>/upload) is reused, not rebuilt.
#
# This is the ONLY thing that publishes a release (scripts/test-build.sh
# only replaces the files of the rolling "Test build" pre-release). Normal builds
# (scripts/bundle-dev.sh, scripts/release-macos.sh, scripts/build-release.sh)
# just leave files in ~/Developer/Operandi-Builds and never upload.
#
# Before it builds anything it checks: you're on main, nothing tracked is
# uncommitted, main matches GitHub's main, the version matches
# crates/operandi-app/Cargo.toml, CHANGELOG.md has a section for it
# (scripts/notes.py release), the tag and release don't exist yet, the
# signing certificate and notary login are there, and which build machines
# are online (a platform whose machine is off is skipped, and it says so).
# Then it runs scripts/test-all.sh, tags the commit and pushes the tag.
# If anything fails after that, it deletes the tag again so you can rerun.
#
# Needs the GitHub CLI, signed in: `brew install gh`, then `gh auth login`.
# Plain-words guide: docs/RELEASING.md, "Releasing all three".
set -eu
cd "$(dirname "$0")/.."

WORKFLOW=release-builds.yml
NOTARY_PROFILE="${OPERANDI_NOTARY_PROFILE:-operandi}"
SIGN_IDENTITY="${OPERANDI_SIGN_IDENTITY:-Developer ID Application: Jason Morris (PNA7R84ZP6)}"
if [ -z "${DEVELOPER_DIR:-}" ] && [ -d /Applications/Xcode.app/Contents/Developer ]; then
    DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
    export DEVELOPER_DIR
fi

say() { printf '%s\n' "$*"; }
stop() { printf '\nSTOPPED: %s\n' "$*" >&2; exit 1; }
usage() { sed -n '2,/^set -eu/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit "${1:-0}"; }

# ---- Arguments
TAG=""
PLATFORMS=mac,linux,windows
DRAFT=0
DRY_RUN=0
while [ $# -gt 0 ]; do
    case "$1" in
        -h | --help) usage 0 ;;
        --dry-run) DRY_RUN=1 ;;
        --draft) DRAFT=1 ;;
        --platforms) [ $# -ge 2 ] || usage 1; PLATFORMS="$2"; shift ;;
        --platforms=*) PLATFORMS="${1#--platforms=}" ;;
        -*) say "Unknown option $1"; usage 1 ;;
        *) [ -z "$TAG" ] || stop "Give only one version (got $TAG and $1)."; TAG="$1" ;;
    esac
    shift
done
[ -n "$TAG" ] || { say "Which version? For example: scripts/release.sh v0.1.0"; say; usage 1; }
printf '%s' "$TAG" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$' ||
    stop "\"$TAG\" isn't a version like v0.1.0 (or v0.1.0-beta.1)."
VERSION="${TAG#v}"

WANT_MAC=0; WANT_LINUX=0; WANT_WINDOWS=0
for p in $(printf '%s' "$PLATFORMS" | tr ',' ' '); do
    case "$p" in
        mac | macos) WANT_MAC=1 ;;
        linux) WANT_LINUX=1 ;;
        windows) WANT_WINDOWS=1 ;;
        *) stop "Unknown platform \"$p\" (use mac, linux, windows)." ;;
    esac
done

[ "$(uname)" = Darwin ] || stop "Run this on the Mac (it signs the Mac build there)."

# ---- Checks (nothing is changed until they all pass)
say "== Checks for $TAG"
command -v gh >/dev/null 2>&1 || stop "The GitHub CLI isn't installed. Run: brew install gh   then: gh auth login"
gh auth status >/dev/null 2>&1 || stop "The GitHub CLI isn't signed in. Run: gh auth login"
# Always the repo behind the "origin" remote. With more than one remote
# (origin plus archive), gh commands like `gh run watch` otherwise stop
# with "No default remote repository has been set"; GH_REPO pins every gh
# call below to the same repo.
ORIGIN_URL="$(git remote get-url origin 2>/dev/null)" || stop "This checkout has no \"origin\" remote."
REPO="$(gh repo view "$ORIGIN_URL" --json nameWithOwner -q .nameWithOwner)" || stop "Couldn't find this repo on GitHub."
GH_REPO="$REPO"
export GH_REPO

BRANCH="$(git rev-parse --abbrev-ref HEAD)"
[ "$BRANCH" = main ] || stop "You're on \"$BRANCH\". Releases come from main: git checkout main"
if [ -n "$(git status --porcelain --untracked-files=no)" ]; then
    git status --short --untracked-files=no >&2
    stop "There are uncommitted changes (listed above). Commit or stash them first."
fi
UNTRACKED="$(git status --porcelain | grep -c '^??' || true)"
[ "$UNTRACKED" -eq 0 ] || say "   note: $UNTRACKED untracked file(s) lying around; they aren't part of the build, so that's fine."

git fetch --quiet origin main
LOCAL="$(git rev-parse HEAD)"
REMOTE="$(git rev-parse origin/main)"
if [ "$LOCAL" != "$REMOTE" ]; then
    AHEAD="$(git rev-list --count origin/main..HEAD)"
    BEHIND="$(git rev-list --count HEAD..origin/main)"
    [ "$AHEAD" -eq 0 ] || stop "Your main has $AHEAD commit(s) GitHub doesn't have yet. Push first: git push"
    stop "GitHub's main has $BEHIND commit(s) you don't have. Get them first: git pull"
fi

# A feature without its scene file version is built with a stand-in number,
# and scenes saved with that could end up claiming another feature's.
python3 scripts/scene-features.py check --base HEAD ||
    stop "main has saved data without its scene file version (above)."

CARGO_VERSION="$(sed -n 's/^version *= *"\(.*\)"/\1/p' crates/operandi-app/Cargo.toml | head -1)"
[ "$CARGO_VERSION" = "$VERSION" ] || stop "The app says it's version $CARGO_VERSION (crates/operandi-app/Cargo.toml) but you asked for $VERSION. Change the version line in that file to \"$VERSION\", commit, push, and run this again."
grep -Eq "^## $(printf '%s' "$VERSION" | sed 's/\./\\./g')( |\$)" CHANGELOG.md || stop "CHANGELOG.md has no section for $VERSION. Run \"scripts/notes.py release $VERSION\", commit, push, and run this again."

git rev-parse -q --verify "refs/tags/$TAG" >/dev/null && stop "Tag $TAG already exists here. Pick a new version."
[ -z "$(git ls-remote --tags origin "refs/tags/$TAG")" ] || stop "Tag $TAG already exists on GitHub. Pick a new version."
gh release view "$TAG" >/dev/null 2>&1 && stop "A release called $TAG already exists on GitHub."

if [ "$WANT_MAC" = 1 ]; then
    security find-identity -v -p codesigning | grep -qF "\"$SIGN_IDENTITY\"" ||
        stop "Signing certificate \"$SIGN_IDENTITY\" isn't in the keychain. See docs/RELEASING.md, \"The certificate\" (double-click your .p12 to restore it)."
    xcrun notarytool history --keychain-profile "$NOTARY_PROFILE" >/dev/null 2>&1 ||
        stop "The notary login \"$NOTARY_PROFILE\" isn't saved (or Apple refused it). See docs/RELEASING.md, \"The notary login\"."
    say "   Mac: certificate and notary login OK"
fi

SKIPPED=""
skip() { SKIPPED="$SKIPPED
  - $1: $2"; say "   SKIPPING $1: $2"; }

# Linux and Windows need the workflow on GitHub; Windows its machine online.
if [ "$WANT_LINUX" = 1 ] || [ "$WANT_WINDOWS" = 1 ]; then
    if ! gh workflow view "$WORKFLOW" >/dev/null 2>&1; then
        [ "$WANT_LINUX" = 1 ] && skip Linux "the $WORKFLOW workflow isn't on GitHub's main yet"
        [ "$WANT_WINDOWS" = 1 ] && skip Windows "the $WORKFLOW workflow isn't on GitHub's main yet"
        WANT_LINUX=0; WANT_WINDOWS=0
    elif RUNNERS="$(gh api "repos/$REPO/actions/runners" --paginate \
        --jq '.runners[] | select(.status == "online") | [.labels[].name] | join(" ")' 2>/dev/null)"; then
        # Linux builds on GitHub's own machine (linux-build.yml), so only
        # Windows needs a machine of Jason's online.
        [ "$WANT_LINUX" = 1 ] && say "   Linux: builds on GitHub's machine"
        if [ "$WANT_WINDOWS" = 1 ]; then
            if printf '%s\n' "$RUNNERS" | grep -w self-hosted | grep -w Windows | grep -qw X64; then
                say "   Windows: build machine online"
            else
                skip Windows "no Windows build machine is online on GitHub (Settings > Actions > Runners; see docs/RELEASING.md)"
                WANT_WINDOWS=0
            fi
        fi
    else
        say "   note: couldn't ask GitHub which build machines are online; if one is off, its build waits until it's on."
    fi
fi
# Windows over ssh instead of the workflow (see the top of this file).
WIN_SSH="${OPERANDI_WINDOWS_SSH:-}"
WIN_REPO="${OPERANDI_WINDOWS_SSH_REPO:-Developer/Operandi}"
CI_WINDOWS=$WANT_WINDOWS
if [ -n "$WIN_SSH" ] && [ "$WANT_WINDOWS" = 1 ]; then
    CI_WINDOWS=0
    ssh -o ConnectTimeout=10 -o BatchMode=yes "$WIN_SSH" "cd $WIN_REPO && git rev-parse --git-dir" >/dev/null 2>&1 ||
        stop "Can't reach the Windows machine $WIN_SSH over ssh, or it has no checkout at $WIN_REPO."
    say "   Windows: building over ssh on $WIN_SSH"
fi

[ "$WANT_MAC$WANT_LINUX$WANT_WINDOWS" != 000 ] || stop "Nothing left to build."

INCLUDED=""
[ "$WANT_MAC" = 1 ] && INCLUDED="$INCLUDED macOS"
[ "$WANT_LINUX" = 1 ] && INCLUDED="$INCLUDED Linux"
[ "$WANT_WINDOWS" = 1 ] && INCLUDED="$INCLUDED Windows"
say
say "Plan: release $TAG of $REPO from main at $(git rev-parse --short HEAD), with:$INCLUDED"
[ -z "$SKIPPED" ] || say "Left out:$SKIPPED"
[ "$DRAFT" = 1 ] && say "As a draft (you press Publish on GitHub)."
if [ "$DRY_RUN" = 1 ]; then
    say
    say "Dry run: all checks passed, nothing was changed."
    exit 0
fi

# ---- Tests
say
say "== Tests (scripts/test-all.sh)"
scripts/test-all.sh || stop "Tests failed, so no release. Nothing was tagged or uploaded."

# ---- Tag (undone again if anything below fails)
OUT="${OPERANDI_RELEASE_OUTPUT:-$HOME/Developer/Operandi-Builds}/release-$TAG"
ASSETS="$OUT/upload"
MAC_FILE="Operandi-$VERSION-macOS.dmg"
# Keep a Mac disk image an earlier, failed run already built from this
# same commit: signing and notarizing it again only costs time.
REUSE_MAC=0
if [ "$WANT_MAC" = 1 ] && [ -f "$ASSETS/$MAC_FILE" ] && [ "$(cat "$OUT/mac.sha" 2>/dev/null)" = "$(git rev-parse HEAD)" ]; then
    REUSE_MAC=1
    KEEP="$(mktemp -d)"
    mv "$ASSETS/$MAC_FILE" "$OUT/mac.sha" "$KEEP/"
fi
rm -rf "$OUT"
mkdir -p "$ASSETS"
if [ "$REUSE_MAC" = 1 ]; then
    mv "$KEEP/$MAC_FILE" "$ASSETS/" && mv "$KEEP/mac.sha" "$OUT/" && rmdir "$KEEP"
fi
TAG_PUSHED=0
RUN_ID=""
RELEASED=0
cleanup() {
    status=$?
    [ "$RELEASED" = 1 ] && return
    [ -z "${WIN_PID:-}" ] || kill "$WIN_PID" 2>/dev/null || true
    if [ -n "$RUN_ID" ]; then
        gh run cancel "$RUN_ID" >/dev/null 2>&1 || true
    fi
    if [ "$TAG_PUSHED" = 1 ]; then
        say "Removing tag $TAG again (here and on GitHub), so you can rerun." >&2
        git push --quiet origin ":refs/tags/$TAG" || say "  couldn't remove it on GitHub: git push origin :refs/tags/$TAG" >&2
        git tag -d "$TAG" >/dev/null 2>&1 || true
    fi
    [ "$status" -eq 0 ] || say "Nothing was published." >&2
}
trap cleanup EXIT
trap 'exit 130' INT TERM

say
say "== Tagging $TAG"
git tag -a "$TAG" -m "Operandi $VERSION"
TAG_PUSHED=1
git push --quiet origin "refs/tags/$TAG"

# ---- Linux and Windows start on their machines while the Mac builds here
if [ "$WANT_LINUX" = 1 ] || [ "$CI_WINDOWS" = 1 ]; then
    say
    say "== Starting the Linux/Windows builds on GitHub"
    REQUEST="$(date +%Y%m%d%H%M%S)-$$"
    bool() { [ "$1" = 1 ] && echo true || echo false; }
    gh workflow run "$WORKFLOW" --ref main -f tag="$TAG" \
        -f linux="$(bool "$WANT_LINUX")" -f windows="$(bool "$CI_WINDOWS")" \
        -f request_id="$REQUEST" >/dev/null
    tries=0
    while [ -z "$RUN_ID" ]; do
        tries=$((tries + 1))
        [ "$tries" -le 30 ] || stop "Started the workflow but couldn't find its run on GitHub."
        sleep 3
        RUN_ID="$(gh run list --workflow "$WORKFLOW" --limit 20 --json databaseId,displayTitle \
            --jq ".[] | select(.displayTitle | contains(\"$REQUEST\")) | .databaseId" | head -1)"
    done
    say "   run: $(gh run view "$RUN_ID" --json url -q .url)"
fi

# ---- Windows over ssh, in the background while the Mac builds
WIN_PID=""
if [ -n "$WIN_SSH" ] && [ "$WANT_WINDOWS" = 1 ]; then
    say
    say "== Starting the Windows build over ssh on $WIN_SSH (log: $OUT/windows.log)"
    mkdir -p "$OUT/windows"
    git bundle create "$OUT/windows/release.bundle" "refs/tags/$TAG" 2>/dev/null
    # cmd quoting mangles inline bash, so the build steps go over as a file.
    cat > "$OUT/windows/operandi-release-windows.sh" <<EOF
#!/bin/bash
set -eu
rm -f ~/operandi-release-windows.zip
# Visual Studio's CMake and Python aren't on the ssh PATH by default.
export PATH="/c/Program Files/Python312:\$HOME/.cargo/bin:\$PATH"
cd ~/$WIN_REPO
git fetch -q ~/operandi-release.bundle "+refs/tags/$TAG:refs/tags/$TAG"
git checkout -q --detach "refs/tags/$TAG"
rm -f ~/operandi-release.bundle
OUT=~/operandi-release-out
rm -rf "\$OUT" && mkdir -p "\$OUT"
OPERANDI_RELEASE_OUTPUT="\$OUT" scripts/build-release.sh
# A fixed name to copy back: scp from Windows doesn't expand wildcards.
cp "\$OUT"/*.zip ~/operandi-release-windows.zip
EOF
    (
        set -e
        scp -q "$OUT/windows/release.bundle" "$WIN_SSH:operandi-release.bundle"
        scp -q "$OUT/windows/operandi-release-windows.sh" "$WIN_SSH:operandi-release-windows.sh"
        ssh "$WIN_SSH" '"C:\Program Files\Git\bin\bash.exe" -l operandi-release-windows.sh'
        scp -q "$WIN_SSH:operandi-release-windows.zip" "$OUT/windows/Operandi-Windows.zip"
    ) > "$OUT/windows.log" 2>&1 &
    WIN_PID=$!
fi

# ---- macOS
if [ "$WANT_MAC" = 1 ]; then
    say
    if [ "$REUSE_MAC" = 1 ]; then
        say "== macOS: reusing the disk image an earlier run built from this commit"
    else
        say "== macOS (scripts/release-macos.sh)"
        # The script's last line is the disk image's path; its log is kept too.
        OPERANDI_RELEASE_OUTPUT="$OUT/mac" scripts/release-macos.sh 2>&1 | tee "$OUT/mac.log"
        DMG="$(tail -1 "$OUT/mac.log")"
        case "$DMG" in *.dmg) ;; *) DMG="" ;; esac
        [ -n "$DMG" ] && [ -f "$DMG" ] || stop "The Mac build failed (its log: $OUT/mac.log)."
        cp "$DMG" "$ASSETS/$MAC_FILE"
        git rev-parse HEAD > "$OUT/mac.sha"
    fi
fi

# ---- Wait for Windows over ssh
if [ -n "$WIN_PID" ]; then
    say
    say "== Waiting for the Windows build on $WIN_SSH"
    if ! wait "$WIN_PID"; then
        WIN_PID=""
        tail -30 "$OUT/windows.log" >&2
        stop "The Windows build failed (above; whole log: $OUT/windows.log). The Mac disk image is kept, so a rerun skips it."
    fi
    WIN_PID=""
    f="$(find "$OUT/windows" -name '*.zip' | head -1)"
    [ -n "$f" ] || stop "The Windows build finished but no zip came back (log: $OUT/windows.log)."
    cp "$f" "$ASSETS/Operandi-$VERSION-Windows-x64.zip"
fi

# ---- Wait for Linux and Windows, then fetch their files
if [ -n "$RUN_ID" ]; then
    say
    say "== Waiting for the Linux/Windows builds"
    if ! gh run watch "$RUN_ID" --exit-status --interval 30; then
        gh run view "$RUN_ID" --json jobs --jq '.jobs[] | "   \(.name): \(.conclusion)"' >&2 || true
        stop "A Linux/Windows build failed (above). Its log: gh run view $RUN_ID --log-failed"
    fi
    gh run download "$RUN_ID" -D "$OUT/ci"
    if [ "$WANT_LINUX" = 1 ]; then
        f="$(find "$OUT/ci" -name '*.AppImage' | head -1)"
        [ -n "$f" ] || stop "The Linux build finished but left no AppImage."
        cp "$f" "$ASSETS/Operandi-$VERSION-Linux-x86_64.AppImage"
    fi
    if [ "$CI_WINDOWS" = 1 ]; then
        f="$(find "$OUT/ci" -name '*.zip' | head -1)"
        [ -n "$f" ] || stop "The Windows build finished but left no zip."
        cp "$f" "$ASSETS/Operandi-$VERSION-Windows-x64.zip"
    fi
fi

# ---- Publish
say
say "== Uploading to GitHub Releases"
(cd "$ASSETS" && shasum -a 256 Operandi-* > SHA256SUMS.txt)
NOTES="$OUT/notes.md"
{
    say "Operandi $VERSION."
    say
    say "Downloads:"
    [ "$WANT_MAC" = 1 ] && say "- **macOS** (Apple silicon): \`Operandi-$VERSION-macOS.dmg\`, signed and notarized. Open it and drag Operandi to Applications."
    [ "$WANT_WINDOWS" = 1 ] && say "- **Windows** (64-bit): \`Operandi-$VERSION-Windows-x64.zip\`. Unzip anywhere and run \`Operandi.exe\`. It isn't signed yet, so Windows may warn first (More info > Run anyway)."
    [ "$WANT_LINUX" = 1 ] && say "- **Linux** (x86_64): \`Operandi-$VERSION-Linux-x86_64.AppImage\`. Make it runnable (\`chmod +x\`) and open it."
    say
    say "\`SHA256SUMS.txt\` lists each file's checksum."
    say
    say "Operandi is free software under the GNU GPL v3. Not affiliated with or endorsed by Foundry."
} > "$NOTES"
set -- --title "Operandi $VERSION" --notes-file "$NOTES" --verify-tag
case "$VERSION" in *-*) set -- "$@" --prerelease ;; esac
[ "$DRAFT" = 1 ] && set -- "$@" --draft
gh release create "$TAG" "$ASSETS"/* "$@" >/dev/null
RELEASED=1

URL="$(gh release view "$TAG" --json url -q .url)"
say
say "Done: $URL"
say "Files are also in $ASSETS"
[ -z "$SKIPPED" ] || say "Left out:$SKIPPED"
if [ "$(gh repo view --json visibility -q .visibility)" != PUBLIC ]; then
    say "The repo is private, so only its collaborators can see or download this release."
fi
