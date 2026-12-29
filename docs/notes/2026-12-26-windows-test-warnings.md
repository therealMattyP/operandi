## Build log

- GitHub's Windows check stopped at Clippy on test code that only Unix
  builds use, so its Test step never ran (every main commit looked at since
  7bd6633f0). `tests/kit_worker.rs`, `kits/kit_places_tests.rs` and
  `render/storm_view_tests.rs` now mark that code as Unix only.
- Eight tests that then failed there: `examples/` is checked out with LF
  line endings (`.gitattributes`), and `kit_places_tests.rs` and
  `headless_render.rs` expect the system's own paths. No change to the app.
- Still fails on Windows: `physics_shatter_levels`
  `a_landing_breaks_the_first_cuts_before_the_deeper_ones` (0.517 of the
  deeper bonds break against 0.586 of the first; the test allows 0.498).
