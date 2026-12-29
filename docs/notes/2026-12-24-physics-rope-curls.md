## What's new

- **Curly hair and ropes keep their curl.** A curled rope or strand of
  hair no longer unwinds under its own weight and hangs out nearly
  straight: it keeps its rest bend and twist, and springs back after
  the head it hangs from shakes. This works with the XPBD solver; VBD
  ropes behave as before.

## Build log

- Ropes as Cosserat rods (Kugelstadt and Schömer 2016, written from the
  paper's constraints; branch physics-rope-curls). `cloth_rod.rs`: each
  line piece has a turn (its material frame), a stretch-shear constraint
  keeps the frame along the piece and a bend-twist constraint keeps the
  turn from piece to piece at rest; four symmetric passes a substep after
  the springs, XPBD only. The turns and spins are in
  `ClothFrame::turns`/`spins` (cache cloth chunk format 4; format 3 and
  older still read, their ropes start at rest). The cloth's bend
  compliance acts per joint length cubed, so ordinary ropes stay about as
  soft as with the old bend springs (kept as well). Tests:
  `cloth_rod::tests` (2), `cloth_curl_tests.rs` (curl under its own
  weight, resume from the cache; by hand: `curly_hair_on_a_shaking_head`,
  240 curls hang out 1.30 times their rest after 3 s instead of 2.18,
  34 s instead of 20 s on the cloud machine).
- Not done or not checked: VBD ropes (they shook without rods already,
  and rods after the VBD solve shook a resting curl apart), the GPU cloth
  path, a root that holds its curl's direction when only one point is
  attached (only two pinned points hold it), branching ropes (a point
  that starts two lines keeps one rod piece), a long fine curl still
  bounces a little at 20 substeps, no UI for a separate twist stiffness,
  not hand-checked in the app.
