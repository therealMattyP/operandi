# LXO import: Modo Dynamics

What the LXO importer (`lxo/dynamics_import.rs`, `lxo/sim_cache_import.rs`)
takes from a Modo scene's dynamics, and where each rule comes from. Every
measurement was made on 2026-12-25 in Modo 17.1 through its public
scripting interface, on scenes built for it (no SDK source, no Foundry
material): the bodies were simulated and their cached positions read back
channel by channel. The scenes are `modo_dynamics_checks.lxo` and
`modo_dynamics_test_simulated.lxo` (Leo's project files, not committed).
Unless a line says otherwise: 30 fps, gravity off for force tests, balls of
1 kg and 4 kg, 1 s of simulation.

## Measured (answered)

- **LXOD-Q01 (answered 2026-12-25, measured).** Modo's cached result: a
  `BAKE` chunk per item and channel (item reference, sample count, first
  sample's time in s, samples per second, channel, type, samples). Rigid
  bodies: `wposMatrix` and `wrotMatrix`, a 4×4 matrix per sample, row by
  row with the position last; the first sample is one frame after the
  simulation start. Played back as keys, checked against Modo at frames
  30, 60 and 90 to 3 decimals.
- **LXOD-Q02 (answered 2026-12-25, measured).** Units: a 0.2 m cube of
  density 1000 on a spring of stiffness 100 and rest length 0.5 settles
  at 1.70 m (1.715 predicted for kg/m³ and N/m); a 2 kg Local Mass cube
  at 2.31 (2.304 predicted). Density is kg/m³, mass kg, spring stiffness
  N/m.
- **LXOD-Q03 (answered 2026-12-25, measured).** Hinge: limits are stored
  in radians; with limits 0..30° the free body falls to -30° about +Z and
  with -30..0° it stays at 0, so a positive angle turns Body B about the
  hinge's -Z. Operandi's hinge turns about X, turned onto -Z. An Operandi
  run of the same scene ends at (0.933, 2.750) turned -30°, Modo at
  (0.933, 2.749) turned -30°.
- **LXOD-Q04 (answered 2026-12-25, measured).** Constraint bodies: ordinal
  0 of the `dynamic` link is Body A, 1 Body B, and Body B is the one that
  moves from the constraint's place (the pendulum above).
- **LXOD-Q05 (answered 2026-12-25, measured).** Linear force: pushes along
  the item's +Y, turning with its own and its parent's rotation (a parent
  turned 90° about Z pushes along -X); a force in newtons (the 4 kg ball
  moves a quarter as far); it acts as strength × frame rate / physics rate
  (strength 1 at physics rate 60, 120, 240: 0.5, 0.254, 0.128 m/s²;
  strength 0.5 and 10 scale linearly).
- **LXOD-Q06 (answered 2026-12-25, measured).** Radial force: a positive
  strength pulls in, the same at every distance, with the same step
  scaling as Linear. Operandi's Radial pushes out for a positive strength,
  so the sign is turned round.
- **LXOD-Q07 (answered 2026-12-25, measured).** Impulse On Wake: a body
  with impulse 3 leaves at 3 m/s whatever its mass, so it is a start
  velocity.
- **LXOD-Q08 (answered 2026-12-25, measured).** Plane collision shape:
  endless, through the item's centre, at right angles to its Y axis (a
  ball dropped beside a 1 m plane mesh lands on the plane's height; a
  plane tilted 30° makes it roll downhill).
- **LXOD-Q09 (answered 2026-12-25, measured).** Solver: Physics Rate is
  steps per second (the force scaling above follows it); it becomes
  substeps = physics rate / frame rate.
- **LXOD-Q10 (answered 2026-12-25, measured).** Newton force: no effect
  on rigid bodies; not imported.

- **LXOD-Q19 (answered 2026-12-25, measured).** Linear and Angular
  Damping act as Bullet's: velocity × (1 - d) per second. Read as
  Operandi's damping rate -ln(1 - d), the two springs of
  `modo_dynamics_checks.lxo` (Modo's usual damping 0.04 and 0.1) swing as
  in Modo's cache at frames 30, 60 and 90 to 3 mm (density spring
  1.235/1.970/1.604 against 1.232/1.971/1.605, mass spring
  2.372/2.312/2.296 against 2.373/2.311/2.296).
- **LXOD-Q20 (answered 2026-12-25, measured).** A soft body's cached
  points: a `BAKE` of channel `mesh`, type `tgroup`, no samples of its
  own, then per sample `3GRP` (1 group, the sample number with the top
  bit set, 0), `3SRF` (point count, 0, 1, 0, 0) and `VRTS` (the points
  in the item's own space as 32-bit floats, in the mesh's point order).
  Played as an embedded point cache; the cube of
  `modo_dynamics_test_simulated.lxo` falls and settles as in Modo.
- **LXOD-Q21 (answered 2026-12-26, measured).** Drag slows a moving body
  as v × e^(-c t) with c = strength × frame rate / physics rate per
  second, the same for 1 kg and 4 kg bodies (1 m/s at 30 fps and 120
  steps a second: 0.607 after 2 s at strength 1, 0.366 at strength 2).
  Its Torque setting doesn't slow spin (a spinning body keeps 0.24 rad/s
  at Torque 0, 1 and 2). Imported as Operandi's Drag per kilogram with
  no spin drag.
- **LXOD-Q22 (answered 2026-12-26, measured).** A constraint's Stress
  Break is an impulse per physics step: a 1 kg body held against 9.8
  m/s² by a Point breaks at Stress Break 0.08 and holds at 0.085 with
  120 steps a second (9.8 / 120 = 0.082), and breaks at 0.039, holds at
  0.043 with 240 (9.8 / 240 = 0.041). Imported as a break force of Stress
  Break × physics rate newtons.
- **LXOD-Q23 (answered 2026-12-26, measured).** The hinge motor's Target
  Velocity is rad/s the same way round as the hinge angle (Q03): 1 turns
  Body B at 1 rad/s about the hinge's -Z, -1 the other way. Max Force is
  an impulse per physics step: at 0.0001 a cube of 1 kg and 0.5 m (0.0417
  kg·m² about its axis) speeds up by 0.288 rad/s² at 120 steps a second
  and 0.576 at 240 (0.0001 × 120 / 0.0417 = 0.288). Imported as a motor of
  that speed and a most of Max Force × physics rate N·m.
- **LXOD-Q24 (answered 2026-12-26, measured).** Constraint types: Modo
  has Hinge, Point, Spring, Pin and Slide Hinge (no Slider). A Pin holds
  Body B to Body A in every direction and turn (no push or spin in X, Y
  or Z moved it): imported as Fixed. A Slide Hinge lets Body B slide along
  and turn about the constraint's X axis only, and its limits are of
  Body A against Body B: with linear limits -0.1 to 0.3 the body slides
  from -0.3 to 0.1, with turn limits -0.05 to 0.2 it turns from -0.2 to
  0.05. Imported as Custom with Move X and Turn X free or limited
  (mirrored), the rest locked. An end Modo leaves open becomes 10 km.
- **LXOD-Q25 (answered 2026-12-26, measured).** Torque Impulse is
  angular momentum (N·m·s) given on wake: 0.01 about Z turns a 1 kg cube
  of 0.5 m (0.0417 kg·m²) at 0.24 rad/s, counter-clockwise looking down
  +Z. Not imported yet: Operandi's start spin is rad/s, and the import
  doesn't know the body's inertia (see Q14).

- **LXOD-Q26 (answered 2026-12-26, measured).** A falloff hangs on a
  force through the `forceFalloff` graph (falloff to force). A Radial
  Falloff with its usual Smooth decay weighs a Linear force of 0.25 N on
  a 1 kg body by 1 - (3t² - 2t³), t the distance from the falloff's own
  centre over its radius (1 m: 1, 0.896, 0.648, 0.5, 0.352, 0.104, 0.007
  and 0 at 0, 0.2, 0.4, 0.5, 0.6, 0.8, 0.95 and 1.2 m). Its Strength
  scales the weight (0.5: 0.448 and 0.176 at 0.2 and 0.6 m), Invert gives
  1 - weight (0.104, 0.648, and 1 outside), and moving it moves where the
  force is full. Power and Gaussian decay weigh differently (0.96 and 0.74,
  0.95 and 0.61 at 0.2 and 0.6 m). Imported as Operandi's Sphere falloff
  with the Smooth curve, its Strength folded into the force's, for a
  round Radial Falloff of Smooth decay and no core; a Linear or Drag
  force moves to the falloff's centre (where they are doesn't change
  their push), a Radial force only maps when the falloff sits on its
  centre. Every other falloff leaves its force out, reported.
- **LXOD-Q27 (measured 2026-12-26).** A body made of two separate cubes
  with the Multi Hull shape falls and lands as one body; with Glue
  Strength -1, 0, 0.01, 1 and 100 it never came apart in a 1.15 m drop
  onto a static floor. What Glue does needs another setup (open);
  imported as before: Multi Hull as Convex Decomposition, glue strengths
  reported.

## Not measured (open; left out and listed in the import report)

- **LXOD-Q11 (measured 2026-12-26, no Operandi counterpart).** Wind
  doesn't pull a body's velocity towards the air's as Operandi's Wind
  does. At strength 1 and speed 0.5 it gives a 1 kg body 0.0042 m/s in
  its first step (strength × speed / physics rate) and then speeds it up
  by only 0.0005 m/s² (0.0024 at speed 1, 0.011 at speed 2), a 4 kg body
  a quarter of the first and a sixteenth of the rest, and a body already
  flying along at 1 m/s keeps its speed. Vortex pushes around its Y axis
  (counter-clockwise looking down it) with 0.0739 × strength × frame
  rate / physics rate × distance from the axis newtons (1 kg: 0.037 at
  0.5 m, 0.074 at 1 m, 0.222 at 3 m; a quarter for 4 kg), with a small
  pull in, and Inward 1 pulls in with 0.5 at 1 m and doesn't push
  around; Operandi's Vortex is the same at every distance. Turbulence is
  Modo's own noise, which no Operandi pattern repeats. All three stay
  out and are reported.
- **LXOD-Q12 (open, needs a yes as a stated difference).** Operandi has no
  endless collision shape: a Plane becomes a 1 km box locator under the
  plane mesh, its top face on the plane. A Mesh shape on a moving body
  becomes a convex hull (Operandi moves only convex shapes). Both are
  imported and named in the report as approximated until Jason says yes
  or no.
- **LXOD-Q13 (answered, see Q22 and Q23).**
- **LXOD-Q14 (open).** Torque impulse (measured, Q25): not imported until
  the import can turn angular momentum into a start spin.
- **LXOD-Q15 (open).** Wake rules other than Start (Collision Velocity,
  Collision Force, Velocity, Trigger, Frame, Time, Force): not imported
  (the body starts awake). Operandi has only Start Asleep, which wakes on
  a touch.
- **LXOD-Q16 (open).** Constraints under a parent (forces under a parent
  were measured): not imported.
- **LXOD-Q17 (open).** Friction and Bounce are copied as the same 0-1
  shares (Modo's documentation: friction 0 to 1, bounce as a percentage),
  not measured against Operandi's contact model.
- **LXOD-Q18 (open).** Not read at all yet: soft bodies' settings (their
  cached points play, Q20), dynamic curves, shatter, compounds and glue,
  stickiness, Affected by Gravity (Operandi has Gravity Scale now),
  continuous impulses, Curve Force, falloffs other than a round Smooth
  Radial Falloff (Q24 covers the constraint types, Q26 falloffs).
