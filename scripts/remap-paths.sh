# Sourced by the release scripts (build-release.sh, release-macos.sh, and
# bundle-dev.sh when OPERANDI_REMAP_PATHS=1, as test-build.sh sets it).
#
# Rust writes the source path of every panic into the program when it is
# compiled, so a crash report from a user showed the build machine's
# account folder (C:\Users\<builder>\.cargo\registry\..., 2026-12-12). This
# tells rustc to write those paths as "cargo/..." and "~/..." instead.
# Rust's own library paths are already hidden ("/rustc/<hash>/...").
#
# It goes through CARGO_ENCODED_RUSTFLAGS (one flag per field) so folders
# with spaces survive; any RUSTFLAGS already set are kept. Changing the
# flags rebuilds everything once, which is why QA builds leave it off.
remap_build_paths() {
    _home="$HOME"
    _cargo="${CARGO_HOME:-$HOME/.cargo}"
    _sep="$(printf '\037')"
    _flags=""
    for _word in ${RUSTFLAGS:-}; do
        _flags="$_flags${_flags:+$_sep}$_word"
    done
    # rustc uses the last remap that matches, so the wider home folder
    # goes first. On Windows (Git Bash) rustc sees C:\... paths: add both
    # slash styles of those as well.
    for _pair in "$_home=~" "$_cargo=cargo"; do
        _from="${_pair%=*}"
        _to="${_pair##*=}"
        _flags="$_flags${_flags:+$_sep}--remap-path-prefix=$_from=$_to"
        if command -v cygpath >/dev/null 2>&1; then
            _flags="$_flags$_sep--remap-path-prefix=$(cygpath -w "$_from")=$_to"
            _flags="$_flags$_sep--remap-path-prefix=$(cygpath -m "$_from")=$_to"
        fi
    done
    CARGO_ENCODED_RUSTFLAGS="$_flags"
    export CARGO_ENCODED_RUSTFLAGS
    unset _home _cargo _sep _flags _word _pair _from _to
}
