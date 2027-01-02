## What's new

- **Curve Extrude**, **Curve Clone** and **Strand Tubes** along a **Spiral** keep the same side outward, so a screw thread's profile no longer slowly rolls over. Other curves are followed as before.

## Build log

- Jason, 2027-01-01, after trying the Spiral. A profile carried along a helix
  without turning about it rolls 360° x sin(lead angle) a turn: about 18° a
  turn on a 5 mm radius with a 1.25 mm pitch.
- The Spiral step writes which way is outward at each point
  (`SpiralShape::points_outward`) into the weight map `outward`
  (`curve_tools/outward.rs`), as an angle to the curve's own bend, so it stays
  right when the curve is moved, turned, scaled or bent.
- `PathCurve::outward` carries it into `path_tools::turns`; the first section
  stays as it is drawn and the later ones keep their stand to outward.
  `meshop_strand_tubes::frames` starts its rings there.
- A curve without the map takes the old way, unchanged.
- Curve Sweep (round tubes) still rolls: not asked for.
- Tests: `tests/spiral_step.rs` (`a_profile_along_a_spiral_does_not_roll_over`,
  `a_tube_round_a_spiral_does_not_twist`), `outward.rs`.
  Looked at in the real app on Linux: an 8-turn thread before and after.
