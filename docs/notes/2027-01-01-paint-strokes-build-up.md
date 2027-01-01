## What's new

- **Paintbrush** and **Eraser** build up as you go over a spot in one stroke,
  so a low **Density** gets stronger with every pass, up to **Opacity**.
- **Airbrush** is about five times lighter per dab, so strokes build up
  gradually instead of going on at full strength.
- **Opacity** and **Density** fade colours evenly on color images: half
  strength white over black is now half the light, not a dark grey.
- Painting starts with the same soft tip as the sculpt brushes, and the
  **Hard** tip fades straight from its core to its edge.
- **Fill** colours only the connected area you click. Separate areas of the
  same colour stay as they are.

## Build log

- PBF-01..08 (branch paint-strokes-build-up). `painting/paint_stroke.rs`:
  `builds_up`, `AIRBRUSH_DAB`, `PaintSettings::dab_gap`, `MixIn`, `connected`;
  `paint.rs` `image_stores_srgb`; `brush_engine.rs` `Tip::paint_weight`.
  Tests: `paint_build_up.rs` holds the measured numbers; `paint_identity.rs`
  shows Smudge, Blur, Sharpen and Clone give their old pixels.
- The sculpt brushes' tips and spacing are unchanged
  (`sculpt_brush_engine.rs`).
- Open: docs/questions/paint-build-up.md. Not hand-checked.
