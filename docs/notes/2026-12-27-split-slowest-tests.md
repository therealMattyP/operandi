## Build log

- Four tests that each kept one core busy for 40-80 s run their parts side by
  side: painted pixels (`paint_identity.rs`, one test per case), the shortcut
  list and the real-key list (rows shared over four threads) and the value
  strip's handle drags (four parts). They check the same cases against the
  same values.
