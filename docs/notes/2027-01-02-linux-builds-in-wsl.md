## Build log

- Hand-started test builds make Linux in the Windows build machine's WSL, as
  the nightly builds already did, instead of on GitHub's machine, which had
  to rebuild Cycles whenever its saved copy was gone. `scripts/test-build.sh`;
  GitHub stays the fallback, or `OPERANDI_LINUX_ON_GITHUB=1` picks it.
