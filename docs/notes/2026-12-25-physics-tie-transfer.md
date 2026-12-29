## What's new

- **Cloth and rope tied to a body now pull it with their full force.** A
  sheet tied over a falling box works as a parachute: with Air Drag 10 a
  1 kg box under a 1 m sheet sinks at the 1.2 m/s the drag allows, where
  before it fell almost freely. With no air the box falls exactly as fast
  as it should; before it fell a little slow and the sheet sank onto it.

## Build log

- `cloth_attach::pull` took each attached point alone and gave the body
  the impulse that moved it at that point, turn included: with four
  corners on one box each corner's pull mostly turned the box and the
  turns cancelled, so about a hundredth of the pull arrived. A body now
  takes all its points' moves at once (`follow_points`, one 6×6 solve:
  the least change that keeps every point with its move, so even pulls
  move it along and one point off centre also turns it). The points on a
  body share its mass in the spring solve (`Attached::share`).
- The impulse used the point's speed against the body's speed at the end
  of the substep, which gave a falling box a small lift every substep
  (0.2 m/s slow after a second). It now uses how far the springs moved the
  point off the body.
- `Afloat::settle` took away the motion the body had been given in
  earlier substeps of the frame, so a body pulled by a sheet lost that
  speed again every substep. It now leaves it, as a position step does.
- `cloth_attach::lead` puts each attached point where its body is about
  to be in the substep, moved on by what the cloth has given the body so
  far (`Afloat::bodies_at` has it where it was). Measured from there, a
  load the rope had just caught moved on twice as fast and bounced off the
  rope's end every frame (0.3 m/s from frame to frame).
- Tests in `cloth_attach_tests.rs`, on both rigid solvers with XPBD and
  VBD cloth: `a_box_under_a_sheet_falls_freely_in_no_air` (within 1 %),
  `a_sheet_in_the_air_brakes_the_box_tied_under_it` (Air Drag 2.5 and 10,
  within 10 % of a body under linear drag); the crane test now also checks
  that the load hangs still (under 0.05 m/s). Not hand-checked.
- Merged with main's "cloths on one body share it": `Attached::cloth_share`
  is now that 1 over the number of cloths on the body. Each cloth sees the
  body that much heavier in its spring solve and in `follow_points`, and
  hands it that share of the push, the turn and the settle.
- The body followed its points' motions exactly, turning included. Points
  tied a centimetre or two from a body's centre (leaves round a lettuce
  core) then made its turn from their rounding noise: a single leaf spun
  its core up to 277 rad/s and threw it 2.9 m off the floor, ten leaves
  threw it 37 m. The body still moves along with its points as closely as
  before, but what is left of their motions turns it only as a push of
  each point's share of the body at its arm would (`follow_points`). Test:
  `a_leaf_tied_near_a_cores_centre_lets_it_land_and_rest`, both rigid
  solvers; fails without the change. In the showcase lettuce (ten cupped,
  self-colliding leaves) the core lands and stays; the leaves keep swaying
  at 0.5 to 0.8 m/s against main's 0.1 to 0.4 m/s, and the core turns on
  its point at about 7 rad/s, which it doesn't without self-collision.
