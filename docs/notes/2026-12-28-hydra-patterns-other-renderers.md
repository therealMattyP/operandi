## Build log

- The Hydra pattern tests also run in Arnold and 3Delight:
  `OPERANDI_PATTERN_RENDERER=arnold` or `3delight`, then `hydra_pattern` with
  `--test-threads=1` (`kit_renderer_hydra_pattern_tests.rs`). Storm stays the
  default. They report every pattern that differs, not only the first.
- Arnold shows the mean over each pixel, and 3Delight draws edges softer
  still. The tests expect both (`Softness`). 3Delight's measured spread also
  accounts for its lower contrast in Poisson Cells (0.169 measured, 0.168
  worked out, 0.295 when sharp).
- Left to #2736, in the Hydra helper: 3Delight's view direction isn't one
  unit long, so a gradient over the viewing angle draws black; Arnold's glow
  is 1000 times too dark.
