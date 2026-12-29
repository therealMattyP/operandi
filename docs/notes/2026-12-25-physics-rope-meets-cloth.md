## What's new

- **Ropes meet cloth and each other.** A sheet dropped on a taut rope
  hangs over it and weighs it down, and a rope dropped across another
  lies on it. Both need Push Bodies on, and the cloth that meets the
  rope has to use the XPBD solver.

## Build log

- Ropes meet the other cloths (branch physics-rope-meets-cloth).
  `cloth_strands.rs`: a cloth's lines, where the frame before left them,
  are capsules twice its Thickness round. Another cloth's points,
  rope pieces (segment against segment) and triangles (segment against
  triangle, keeping the side the triangle was on) are put out of them,
  with friction, and the push goes to the rope's two points for the
  next frame. `resettle` sends a rope piece that passed another rope
  between frames back to its side. `cloth_cloth.rs` `meet_strands`,
  `put_out`, `shift`. `ClothWorld::cloths_meet` replaces the "more than
  one sheet" check, so rope-only cloths count. A rope leaves an XPBD
  sheet to meet it from the sheet's side only: met from both sides, a
  heavy line and a light sheet (as the app makes them, with air drag)
  each put themselves out and pushed the other, and flew apart within a
  second. Tests: `cloth_strand_tests.rs` (4), `cloth_strands::tests`
  (2).
- Not done or not checked:
  - VBD cloths don't meet ropes. Put out after the solve, or with
    contact planes in it, a VBD sheet on a rope threw itself off within
    half a second.
  - A sheet over a thin springy line bounces on it and slides off after
    about two seconds: there is no capstan friction, and the line meets
    it where the frame before left it (on a fixed line it stays). A light
    sheet with air drag on a line shakes, its points up to about 15 m/s,
    and slides off along the line.
  - A VBD sheet also slides off a thin fixed capsule body.
  - A rope piece meets another cloth's triangles only at its points.
  - Nothing stops a point that crosses a rope within one substep.
  - The GPU path is not covered: such cloths step on the CPU.
  - Checked in the app only for a sheet over a line made from nodes.
- With #2445's rods in main, the rope dropped across the test clothesline
  slid off: the line's stretch springs gave by over 30 cm at the middle
  (31 points between two pins don't converge in 20 substeps) and threw the
  rope back up like a trampoline, higher with the rods. The test line now
  has a 1 % strain limit; ropes meet as before.
- On #2562's pushes: a point put out of a sheet pushes with its own mass and
  hands the pressing mass on, from ropes too. A rope takes its push whole,
  with none of the pressing mass laid on it (provisional): laden with the
  sheet's mass, the test clothesline let its sheet slide off within a
  second instead of hanging past two.
