
## Build log

- The app's tests build again without Python and physics
  (`--no-default-features`), as the nightly huge-scene test on the Windows box
  builds them. Four kit test files that run a kit's Python are left out of
  that build. It failed there on 2026-12-25, 26 and 27. Cloud CI now checks
  this build too ("Clippy without Python and physics").
