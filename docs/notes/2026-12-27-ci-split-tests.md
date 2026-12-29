## Build log

- Cloud CI's Linux run is split over machines: checks, one test build, four
  machines with a quarter of the tests each, and a last job that fails unless
  every test ran once (`scripts/test-parts.py`, docs/CI.md). The nightly has
  its own group and main's runs finish: pushes to main used to cancel both.
  macOS and Windows run their tests even when clippy finds something.
- The app no longer rebuilds once for nothing: its build script ran
  `git status`, which rewrote the index file the script watches
  (`operandi-app/build.rs`, `GIT_OPTIONAL_LOCKS`).
