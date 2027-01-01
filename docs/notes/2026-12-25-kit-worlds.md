## Build log

- Kit worlds: a world on the common solver interface can name the kit
  and version its kind comes from (`WorldDesc::kit`). Such a world is
  one-way: it steps after every other, reads the frame, rules and field
  shapes (no live smoke or free-air fields), and what it pushes or hooks
  is left out, so the rest of a frame is the same with the kit there or
  missing.
- With the kit missing, the setup still validates and simulates, and the
  kit world's cached frames are kept and saved untouched (Save, Save As).
  A built-in kind this build lacks is still refused.
- Every world frame carries its world's key (`SimSetup::world_key`: its
  description, kit and version, and the rest of the setup). A setup that
  differs only in its kit worlds or whitewater (`hash_without_layers`)
  keeps every frame, stale in those layers only; they are made again from
  the cached frames without stepping, kit worlds only where their key
  changed. A file keeps the layer hashes (`LAYR` chunk), so a new kit
  version on load also leaves the bodies valid.
- Checkpoints hold the built-in worlds only; kit worlds resume from their
  cached frames alone.
- `.opsim`: each world frame is its own postcard bytes in the `WRLD`
  chunk; one that doesn't read, is bigger than `MAX_WORLD_FRAME_BYTES` or
  whose grids don't add up is dropped alone and made again where it can
  be. The stepper refuses a frame over the limit.
- Tests: `kit_world_tests.rs` (7), with `test_kit_rain`.
