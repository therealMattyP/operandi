## What's new

- **Sculpt HUD**: while a sculpt brush or a weight map brush is on, a small
  panel at the bottom of the 3D view has MultiRes, the levels and the brush's
  Offset and Step. Its × hides it; **Sculpt HUD** at the top of the Sculpt
  Tools tab brings it back.

## Build log

- Sculpt HUD (BHD-01 to BHD-19, UIC-336 proposed, branch sculpt-hud):
  `sculpting/sculpt_hud.rs`, command `operandi.sculpt.hud`. The value strip
  stands above it. New core: `operandi.multires.off` (base back, detail
  dropped, one undo step) and `levels:` on `operandi.multires.subdivide`.
  Tests: `sculpt_hud_tests.rs`, `tests/multires.rs`. Open: BHD-Q03, BHD-Q04 in
  `docs/questions/sculpt-hud.md`; a torn-off view's window doesn't show it.
