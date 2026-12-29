## Build log

- The Mac's huge-scene nightly runs again (branch huge-scene-nightly-setup).
  `scripts/huge-scene-nightly.sh` fetched `main` in the main checkout and
  then checked out `FETCH_HEAD` in its own worktree, where that name is
  missing or stale (each worktree has its own), so every night since
  2026-12-26 ended "Could not set up" as a quiet skip. It now checks out
  the fetched commit by id, names it in the report, and a night that can't
  fetch or set up is titled `FAILED TO RUN` with git's own words, not
  `skipped`. A lock left by a run that died is taken over after 12 hours.
  Tried by hand against a scratch repository (see the pull request).
