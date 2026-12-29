## What's new

- A newly added **Curve Sweep** step has **Flip** on, so its tube faces
  outward. Steps in saved scenes keep their setting.

## Build log

- A new Curve Sweep starts with Flip on (CSW-01..04, CSW-61; the maintainer,
  2026-12-24, branch curve-sweep-flip-on). Its tube comes out right side
  out: an approved difference from the reference, whose new steps start with
  Flip off. Only `TypedOp::created` sets it; what Flip means, saved scenes
  and files without a Flip value (off) are unchanged.
  `OpDef::starting_values` is what the panel resets to. Tests:
  `curve_sweep_faces_inward_without_flip_and_flip_turns_walls_and_caps_together`,
  `a_new_curve_sweep_starts_right_side_out`. Not hand-checked.
