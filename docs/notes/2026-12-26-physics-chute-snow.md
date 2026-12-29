## What's new

- **A body landing on sand or snow next to a cloth stays down.** When a
  cloth meets the material, the frame is cut into slices. A box falling
  onto snow was stopped again in every slice and thrown up at 11 m/s. It
  now lands and stays.

## Build log

- The solver keeps a body where it was going to end the frame, and each
  slice blended it from the frame before towards there. A push in a slice
  changed the body's velocity but not that end, so the next slice still
  moved the box on along its old path, deep into the snow, and the snow
  stopped it again: four or twenty times over. A push now also moves the
  body's end of the frame by what the velocity change carries it in the
  rest of the frame (`carried_on` in `stepper_slices.rs`), and each slice
  starts where the slice before left the bodies, pushes included, instead
  of blending from the frame before (`bodies_of`, `moved`).
- `moved` turns a body about where it is, not about its centre of mass;
  the turns in a slice are tiny.
- Test in `mpm_couple_tests.rs`, both rigid solvers, both material
  solvers: `a_box_lands_on_sand_while_a_cloth_takes_turns_with_it` (a
  pinned cloth meets the sand; the box must never rise faster than 1 m/s
  and must end on the sand). Fails without the change. Not hand-checked.
- Still open: the app's parachute (a 1.2 m canopy at Air Drag 10 on four
  1.2 cm ribbons of quads) flutters harder and harder in still air, its
  fastest point reaching 7 m/s, with or without snow or the box. Without
  the ribbons it doesn't. Tied to a box, that flutter throws the box after
  a few seconds. The drag per substep is small (a fifth of a point's
  speed), so it isn't the explicit step alone.
