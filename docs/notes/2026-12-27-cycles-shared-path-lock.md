## What's new

- Fixed a rare crash when several Cycles renders started at the same moment, just after opening Operandi.

## Build log

- Renders starting together all wrote Cycles' shared resource folder (`path_init`, a plain global
  string) with no lock, which corrupted the heap; the crash then showed up in unrelated code
  (`SurfaceExport::push_face`, 1 run in 6 of `kit_renderer_3delight_match_tests` on the Mac).
  `operandi_cycles.cpp` `set_resource_path` writes it under a lock and only when it changes. No ABI
  change; rerun `scripts/build-cycles.sh`. No new test: the damage only happens on a program's first
  renders, so the parallel Cycles tests are what cover it.
