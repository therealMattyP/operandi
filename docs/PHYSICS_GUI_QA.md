# Physics GUI checklist (stages 0 and 1, branch physics-core)

For Jason or Codex (Claude can't click in Operandi). QA build:
`OPERANDI_USD=0 OPERANDI_HYDRA=0 scripts/bundle-dev.sh`
(physics is on by default since 2026-12-09, maintainer).

1. New scene, Add a Cube, move it to Y 3 m. Add a second cube, scale it to
   10 × 0.2 × 10 at Y 0. Properties of the first: no **Physics** tab.
   Animate > Dynamics > Bodies > Make Dynamic: the **Physics** tab appears with its
   rows and a **Dynamics Solver** item appears in Items. Make the floor a
   Collider. In a build without physics, Animate has no Dynamics menu.
2. Press play: the cube falls and lands on the floor; the cache bar under
   the ruler turns green as frames are reached. Stop, drag the time back
   and forth: the cube follows the cache, its Position fields still say
   3 m.
3. Select the Dynamics Solver: its tab has the solver rows and Simulate,
   Clear Cache, Bake to Keys. Simulate: frames count up; Cancel halfway
   keeps the green part. Simulate again finishes it.
4. Change the cube's Bounce to 0.8: the bar turns amber; play or Simulate
   again: it bounces.
5. Ctrl+Z the Bounce change: the old fall shows again without moving the
   time.
6. Save the scene: an `.opsim` file appears beside it; the title has no
   `*` after Simulate alone. Close, reopen: scrubbing shows the fall
   without simulating.
7. Bake to Keys on the solver: the cube gets position and rotation keys
   (timeline track), its Type turns Kinematic; one Ctrl+Z undoes it all.
8. Animate a third cube's Position X from frame 50 to 60 and Make Kinematic;
   Simulate; change its key at frame 60: the bar stays green before about
   frame 50 and turns amber after.
9. Physics tab on a Locator: Collider Size is available; on a mesh it is
   greyed. Start Velocity is greyed unless Type is Dynamic.
10. Add Dynamics Solver (solver tab), set the second cube's Solver to it:
    both solvers simulate; the timeline shows two bars on top of each other.
11. Solver Method AVBD: the cache turns amber; Simulate drops the cubes as
    with Rapier, a stack of eight cubes stands, and undo puts Rapier back.
12. Constraints (stage 2). Two dynamic cubes side by side at 3 m and a
    collider ceiling just above them. Select the left cube, then the right
    one, Animate > Dynamics > Constraints > Add Hinge Constraint: a Constraint item sits
    between them with an axis cross, a long red X axis and dotted lines to
    both cubes; the Dynamics Constraint tab shows Body A Left, Body B Right.
    Ctrl+Z removes it.
13. Select one cube, Add Ball Constraint, move the constraint 1 m to the
    side: Simulate, the cube swings about it and the constraint rides with
    it. Switch the solver Method to AVBD: it swings the same way.
14. Select both cubes and the ceiling, Glue Touching Bodies: three Glue
    items; Simulate: the cubes hang. Turn Break Force on at 5 N on one
    glue: it breaks, the tab says "Broken at this frame", the cube falls.
15. A hinge with Motor on (90 °/s, 1000 N·m) to the world: the cube turns
    about the item's X axis; Limits on at -45° / 45°: it stops there.
    Save, reopen: the constraint and its settings come back.
16. Forces (stage 3). Four dynamic cubes on a collider floor. Animate >
    Dynamics > Forces > Add Wind Force: a Force item with an arrow along Y and two
    dotted lines; its Dynamics Force tab shows Type Wind, Strength 2 1/s,
    Speed 5 m/s. Rotate it 90° about Z: Simulate, the cubes slide sideways.
    Ctrl+Z removes the force.
17. Type Vortex: the arrow becomes a ring with a green axis; Simulate: the
    cubes turn around the item. Falloff Sphere, Size X 1 m: a dotted
    sphere; only cubes inside move. Invert: only the ones outside move.
18. All Dynamic Bodies off: the first cube's switch is on, only it moves.
    Type Turbulence, Seed 3: Simulate twice, the same motion both times.
19. Goal: a locator animated from 0 to 3 m on X over 48 frames; a cube's
    Physics tab Goal = that locator: Simulate, the cube follows it and
    bumps into the others. Goal Turns on and the locator rotated: the cube
    turns too. Goal on a Collider body: the Goal rows are greyed.
20. Events: drop a cube from 3 m onto the floor: a light tick appears above
    the cache bar where it lands. A breaking glue (step 14) gives a red
    tick. Save, reopen: force, goal and their settings come back.
21. Particles (stage 4). A collider floor. Animate > Dynamics > Particles > Add
    Particles (Point Emitter): a Particles item and a Particle Emitter at
    the origin with an arrow up. Lift the emitter 2 m and play: dots
    rise, fall and bounce on the floor; the Particles tab counts them.
    Ctrl+Z removes both items.
22. Emitter Type Sphere, Size X 0.5 m: a dotted sphere; particles start
    inside it. Disc: a dotted circle. Spread 180: they spray every way.
    Rate 500, Max Particles 200: never more than 200.
23. Add a Wind Force along X: the particles drift sideways. Gravity Scale
    0: they float. Die on Hit on: they vanish on the floor.
24. Select the floor, Add Particles (Surface Emitter): particles leave the
    floor's polygons upward. Drop a cube onto the floor with an Add
    Particles (Impact Emitter): a puff where it lands.
25. Select the Particles item and two small meshes, Replicate on
    Particles: an Instancer shows a mesh on every particle, tumbling and
    mixed between the two; the dots are gone. Save, reopen: particles,
    emitters and the Instancer come back, and so does the cached motion.
26. Dynamic Replicator (stage 5). A collider floor, a small rock mesh and
    an Instancer with a Point Source of about 200 points 2 m up and the
    rock as Prototype, Random Rotation 180°. Select the Instancer,
    Animate > Dynamics > Bodies > Make Dynamic: it gets a Physics tab (no Goal
    section). Play: the rocks fall, tumble and pile up on the floor.
27. Random Scale 50 %: Simulate again; big rocks rest higher than small
    ones and keep their size. Collision Shape Sphere: they roll away.
    Make Kinematic: the Physics tab shows a red problem and the rocks stay.
28. A Directional Force whose Bodies lists the Instancer: all rocks are
    pushed; a plain dynamic cube that isn't listed isn't.
29. At the last frame, Freeze Simulation: the rocks stay where they lie,
    the Physics tab is gone, the Point Source's points moved. Ctrl+Z puts
    the points and the Physics tab back. Save, reopen: the frozen pile.
30. Cloth (stage 6). A collider box 0.5 m high, and above it a plane
    1.5 m wide with about 30 × 30 segments at y = 1. Select the plane,
    Animate > Dynamics > Cloth > Make Cloth: it gets a Cloth tab. Play: it falls,
    drapes over the box with folds at the corners and stops; nothing
    pokes through. Scrub back to the start: the flat plane.
31. A vertical plane; in Vertex mode select its top row, Pin Selected
    Points: the tab says how many are pinned. Play: it hangs. Key the
    plane moving 2 m along X over a second: the top row follows exactly,
    the bottom trails and swings. Tethers on, Stretch 0.01: it sags less.
32. A closed subdivided cube made cloth, Gravity Scale 0, Pressure 1.5:
    it puffs up round. Self Collision on a cloth falling onto itself in
    folds: the layers stay apart, also where the points of one layer
    don't sit over the points of the other, and with a coarse mesh
    (10 × 10) dropped from 1 m. Two such cloths laid on a tilted
    board with Friction 0.6: the top one stays on the bottom one; with
    Friction 0 it slides off. A Wind Force listing the cloth in
    Bodies: it flutters.
33. At the last frame, Freeze Simulation on the Cloth tab: the draped
    shape stays and the Cloth tab is gone; Ctrl+Z brings both back.
    Save, reopen, open the cache: the same cloth at the same frame.
    Simulate again, go to the last frame and hold Alt (Option on a
    Mac): Freeze Simulation reads Duplicate and Freeze, and back when
    you let go. Alt+click it: it gives a new selected mesh item with the draped shape while
    the cloth keeps its Cloth tab and still plays. Select the cloth,
    Polygon mode, nothing selected, Copy; New Mesh; Paste: the paste is
    draped too, not flat (#2645).
34. Particles on the graphics card (stage 7). A fountain of about
    5000 particles a second over a collider box and a collider sphere.
    Simulate and note how long it takes. On the Dynamics Solver's tab set
    Compute to Graphics Card: the cache turns out of date; Simulate again:
    faster, and the particles bounce, roll and pile up as before (side by
    side with the CPU run they look the same). Add a Directional Force:
    it still works (that system runs on the CPU again). Save, reopen: the
    setting and the cache come back.
35. Ropes and soft bodies (stage 6b). Draw a polyline of about 20 points
    with the Pen (Type Polyline), Make Cloth, pin its first point and
    play: it swings down and hangs at its length. Drop a second rope
    across a collider sphere: it drapes over it. A closed cube with a few
    subdivisions, Animate > Dynamics > Cloth > Make Soft Body, dropped onto the
    corner of a collider box: it lands, wobbles and tumbles off keeping
    its shape; Keep Shape 0 on the Cloth tab: the same cube slumps. Save,
    reopen: Keep Shape and Mass per Length come back.
36. Shatter (stage 8). A 1 m cube at y = 3 over a collider floor;
    Animate > Dynamics > Shatter > Shatter: it gets a "Pieces" group with 20 piece
    meshes and a Bonds group, the cube itself hides. Play: it lands and
    breaks apart. Select the Bonds' constraints and set Break Force to
    100000: it lands whole. Shatter (Impact) on a sphere: small pieces in
    its middle. Ctrl+Z: the cube is back and alone.
37. Bonds and presets (stage 8b). Shatter a 1 m cube resting on a
    collider floor (y = 0.5) with the default settings: it stays whole when
    simulated. Drop the same cube from y = 3: it bursts where it lands, the top
    stays in bigger chunks. Shatter Preset > Glass on a sphere: many small
    pieces around its middle, light bonds. Switch the solver to AVBD: the
    pieces still hold until the landing.38. Sand, snow, soil and liquids (stages 8 and 10). A 0.5 m cube at y = 1
    over a collider floor; Animate > Dynamics > Materials > Make Sand: it gets a
    Material Body tab. Play: past the start frame the cube turns into
    points that fall and settle into a pile; frame 0 shows the cube again.
    Type Soil: the pile stands steeper. Type Liquid: the points spread flat
    across the domain and splash against its walls. Turn Automatic off on
    the Domain section: Min and Max rows show the box it had. Add a
    Replicator with a small sphere on the cube: a sphere on every grain.
    Save, reopen: the type and settings come back, and so does the cache.
39. Smoke and fire (stage 9). A 0.3 m box at y = 0.3; Animate > Dynamics > Smoke and Fire >
    Make Fire Source: a Smoke Domain appears around it and the box gets a
    Smoke Source tab. Play: flames rise from the box and turn to smoke
    above them; frame 0 shows an empty domain. Put a collider sphere
    above the box: the smoke flows around it. Make Smoke Source on a
    Locator instead: grey smoke from a ball. Voxel Size 0.0001 on the
    domain: the tab refuses it past 2048³. Export VDB Sequence… into an
    empty folder: one .vdb per simulated frame; load one into a new VDB
    Volume item: the same smoke. Save, reopen: domain and source settings
    come back.
40. Motion blur of simulations. A ground collider and a 0.5 m box above it
    made Dynamic with Spin 0,15,0 and Velocity 4,3,0; a camera looking
    at it with Motion Blur on (Shutter 0.5). Simulate, go to a frame
    where the box flies, F9: the box is smeared along its path and its
    corners along an arc, not frozen. Shutter Position Start and End move
    the smear ahead of or behind the box. Make a 1 m sheet cloth above
    the ground and drop it: F9 mid-fall blurs it downwards. Add particles
    with a Particle Surface: F9 blurs the surface where it moves fast.
    Motion Blur off: everything sharp again.
41. Particles shown by their values. Add Particles (Point Emitter), two
    small meshes (a box and a sphere), Replicate on Particles with both.
    On the emitter's Values, Add Value scale 0.5: the copies and the
    viewport balls are half as big, and the particles fly the same way.
    Add Value member 1: every copy is the second mesh. Remove both, add
    scale 1 and a rule Set scale To max(0.1, 1 - @age): older copies are
    smaller. The Add Value list shows scale and member with their hover
    text.
42. A Particle Surface coloured by its particles' values. Two Point
    Emitters 2 m apart on one Particles item; on the left one Add Value
    phase 0, on the right one phase 1. Add Particle Surface. In the
    surface's material add a Vertex Map texture layer: its Vertex Map list
    offers "phase (Weight)" before anything is simulated. Pick it,
    simulate, F9 in Cycles: the texture shows on the right blob only. The Vertex Maps list shows phase on
    the surface. Freeze Surface: the frozen mesh keeps the map.
44. Thin liquid sheets and surface tension. A flat box 0.16 × 0.004 ×
    0.16 m on a collider floor and a 16 mm sphere 0.32 m above it, both
    Make Liquid, Surface Tension 0.17, Resolution 1 mm. Play frame by
    frame: the sphere splashes into the layer, the crown's wall rises and
    its top edge rolls into a round rim; no flat, ragged collar spreads
    outward from the top.
45. VBD cloth on the graphics card. A 100 × 100 plane (Cloth, Solver
    VBD, Self Collision on, Thickness 4 mm) 1 m over a collider sphere on
    a collider floor. Simulate on the CPU and note how long it takes. Set
    the Dynamics Solver's Compute to Graphics Card: the cache turns out of
    date; Simulate again: faster, and the cloth drapes over the sphere
    and folds on the floor without going through itself (side by side it
    looks close to the CPU run, not the same). Add a Wind force across
    the cloth: it blows on the card as on the CPU. Swap the sphere for a
    cone with Collision Shape Convex Hull, then Mesh, then Convex
    Decomposition: each time the cloth drapes over the tip and the tip
    stays under it. Switch the solver to XPBD: it still works (that cloth
    runs on the CPU).
46. Cloth pushes bodies. A collider floor, a Dynamic box 0.3 m with
    Density 50 on it, and 1 m above it a 1 m subdivided plane (16 × 16)
    made cloth with Mass 2. The Cloth tab shows Push Bodies on (hover
    text names Dynamic bodies). Play: the sheet drapes over the box and
    the box stays where it is, not sunk into the floor. Move the sheet
    0.4 m to one side and play again: the falling sheet catches one edge
    of the box and tips or slides it. Turn Push Bodies off: the box stays
    put whatever lands on it. Undo brings it back on. Make a closed
    subdivided cube a soft body (Keep Shape 0.5) and drop it onto a stack
    of three light boxes: the stack falls over. Save, reopen: Push Bodies
    keeps its state.
47. Particles push bodies. Gravity off on the Dynamics Solver, a Dynamic
    box 0.4 m with Density 100 at the origin, and a Particles item whose
    point emitter sits 0.8 m to its left aimed at it (Speed 4, Rate 0,
    Burst 60, Radius 0.03, Mass 0.05). The Particles tab shows Push
    Bodies off (hover text names Dynamic bodies). Play: the particles
    bounce off and the box stays. Turn Push Bodies on and play again:
    the box drifts off along the shot and keeps going. With Density 1
    the box is carried off at about the particles' speed, not thrown
    faster. Undo turns it off again. Save, reopen: Push Bodies keeps its
    state; the file is version 196.
48. Attach points to bodies. A kinematic box 0.2 m at y = 5 and a 2 m
    polyline of 20 segments hanging from it, made cloth; a Dynamic box
    0.5 m, Mass 20, under its lower end. Select the top point, pick the
    kinematic box under Attachments and Attach Selected Points; the
    lower point to the Dynamic box the same way. The list shows both
    bodies with 1 point each. Play: the load hangs about 2 m under the
    hook, doesn't fall through or fly up. Give the load a sideways start
    velocity: it swings on the rope. Key the kinematic box moving 2 m to
    one side: the rope and load follow and swing. Detach the load: it
    falls. Undo brings it back. Make a sheet with one edge attached to a
    Dynamic box on a collider floor and the far edge pinned to an
    animated item: the box is dragged. Save, reopen: the attachments
    and their weight maps are kept.
49. Custom constraints. A ground collider and a 1 m box at 2 m, Make
    Dynamic. Select the box, Animate > Dynamics > Add Custom Constraint:
    the tab shows six sections, Axis: Move X ... Turn Z, every Mode
    Locked; simulate: the box hangs still. In Move Y set Mode Limited,
    Lower -0.5 m, Drive Spring, Stiffness 20000, Damping 2000; simulate:
    the box sinks a little and settles like a car on its springs. In
    Turn X set Mode Free, Drive Motor, Motor Speed 90°/s, Motor Strength
    10000: the box spins about X while it bobs. Each row shows its key
    light, Undo takes back one row at a time, save and reopen keeps the
    axes. Change Type to Hinge: the axis sections go and Limits and
    Motor comes back.
50. Constraints that change while they simulate. A ground collider, a
    1 m box at 2 m, Make Dynamic, Add Hinge Constraint, Motor on, Motor
    Strength 100000. At frame 1 set Motor Speed 0° and key it, at frame
    24 set 360° and key it; simulate: the box hangs still, then starts
    to turn at frame 24. Untick Enabled at frame 48 and key it: the box
    falls from frame 48. Change the frame 24 key to 180°: the frames
    before 23 stay, the rest simulate again. Add a rule with the hinge
    as Target, When frame > 60, Set motorSpeed, To 0, on a copy with
    Enabled on: the turning stops at frame 60. Save and reopen with
    Enabled off: it stays off.
51. Slow motion. A 0.5 m cube at y = 5 made Dynamic, nothing below it.
    On the Dynamics Solver tab set Time Scale to 0.25: Play, the cube
    falls much slower (a sixteenth as far by frame 12 as at 1). Key Time
    Scale at 1 on frame 0 and 6 and at 0.1 on frame 7: it falls normally
    until frame 6, then almost hangs. Time Scale 0 or 1000: the row
    refuses it. Save, reopen: the value and its keys come back.
52. Particle Surface blobs. A 0.3 m box made a liquid (Animate > Dynamics),
    simulate to frame 24, Add Particle Surface on it: the Blobs section
    shows Point Smoothing 0.9 and Blob Shape Stretched, and the water is
    one smooth body. Set Point Smoothing 0 and Blob Shape Round: the top
    turns into a heap of balls; back to 0.9 and Stretched: smooth again.
    Stretch is greyed out while Round. Each change is one undo step.
53. Fire that swells. Add a cube 0.2 m wide, Smoke Source type fire on
    it, and in the Smoke Domain set Voxel Size 0.03 m. Simulate 30 frames
    and look at the flame from the side. Set **Expansion** to 4 in the Fire
    section (its hover text explains it) and simulate again: the flame is
    wider, rounder at the top and its edge folds into curls. Undo puts 0
    back. Save, reopen: Expansion is still 4.
54. Fire that rises. Add a cube 0.2 m wide and make it a Smoke Source of
    type fire. In the new Smoke Domain's Fire section, **Burn Mode** reads
    Share of Fuel. Simulate 48 frames: the flame rises well above the cube
    and fades towards its top. Set Burn Mode to Fixed Amount and simulate
    again: only the cube's own box glows. Undo puts Share of Fuel back.
    Raise Burn Rate to 6: the flame gets shorter. Save, reopen: the mode
    is kept.
55. Fire that burns where the air is. Add a cube 0.2 m wide and make it a
    Smoke Source of type fire with **Fuel** 20. Simulate 30 frames: the
    flame glows as a filled cloud. In the Smoke Domain's Fire section set
    **Rich Limit** to 3 (its hover text explains it) and simulate again:
    the flame's core goes dark and it burns as a thin glowing sheet around
    it, rising higher. Undo puts 0 back. Save, reopen: Rich Limit is 3.
56. Thick, heavy liquid. Make a cube 0.3 m wide a Liquid Material Body
    over a ground collider (Resolution 0.02). In Behaviour set
    **Viscosity** to 5 (its hover text explains it): simulating, the
    liquid sags and spreads slowly instead of splashing. Set **Density** to
    4000: it spreads faster again, as if Viscosity were 1.25. Undo each.
    Save and reopen with both set: they are kept.
57. Rules that read fields (plan section 8). Sleeping particles at
    y = 1 (an emitter with the value sleep 1) and a 0.3 m Fire Source box
    at y = 0.3 below them; rename its Smoke Domain to Steam. Add a rule on
    the particles: When `temperature(Steam) > 1`, Set `sleep`, To `0`.
    Play: the particles hang until the flame's heat reaches them, then
    fall. Change When to `dist(Ball) < 0.3` with a collider sphere Ball
    off to the side: nothing wakes; move Ball next to them: they fall.
    Type `dist(Steam)`: the solver's tab lists the rule as not a body.
58. Particles born from elements (plan section 9). Add Particles (Point
    Emitter) with Burst 1, Rate 0, Speed 8. Add Particle Emitter for the
    same Particles item, Type Element Values: Elements From, Emit by Value
    and Inherit Values light up, the Event System row stays grey. Elements
    From Its Own, Emit by Value `burst`, Rate 30, Speed 4, Spread 180. On
    the solver add rules on the Particles: Set `burst` To
    `@age > 1 && @generation < 2`, then Set `remove` To `@burst`. Play: a
    rocket rises, bursts into sparks, and each spark bursts again. Clear
    Emit by Value: the solver's tab names the emitter. Save, reopen: the
    emitter keeps its type and rows.
59. A fine, wide smoke domain (section 12). A Smoke Domain at the origin,
    Grow off, Size 6, 1, 6, Voxel Size 0.01: the tab shows 600 × 100 ×
    600 voxels and takes it. Two 0.1 m boxes made Smoke Sources near
    opposite corners (−2.6, 0.2, −2.6 and 2.6, 0.7, 2.6). Simulate to
    frame 10: both plumes show, sharp, and memory stays low. Voxel Size
    0.0005: refused past 2048³. Export VDB Sequence…: the files load into
    a new VDB Volume item with both plumes. Size 0.05, 0.1, 0.05 and Voxel
    Size 0.0002 (a match flame's box): taken, 250 × 500 × 250.
60. Simulation at the timeline. A scene with a dynamic cube, nothing
    selected: the timeline's button row ends in Simulate and Clear Cache.
    Simulate: Cancel, Clear Cache and "Simulating 37 of 250, about 2 min
    left" take their place; hover Cancel for the long text. Cancel: the
    status line says the frames done are kept. Extended buttons (») on
    in a narrow window: first the progress, then Clear Cache is left out
    before it would cover the gear at the right. Play over frames that aren't simulated and Cancel: playback
    stops too. Delete the solver: the buttons are gone. Animate > Dynamics
    > Cancel Simulation is greyed while nothing runs.
61. Start size and estimate. A 10 cm cube, Animate > Dynamics > Materials >
    Make Liquid: Resolution reads 1 cm and Estimate 8,000
    particles (Make Sand: 5 mm, 8,000 grains); it plays as splashing water, not two drops. A 1 m cube
    still gets 5 cm. Type Resolution 1 cm on the 1 m cube: Estimate turns
    red and says it is more than 4 million. A 10 cm cube, Smoke and Fire >
    Make Fire Source: a 40 × 60 × 40 cm domain with 1 cm voxels around it,
    flames of a fitting size. The Dynamics Solver's tab shows Estimated
    Size for the whole range.
62. Dynamics menu. Animate > Dynamics has eight submenus (Bodies,
    Constraints, Shatter, Forces, Particles, Cloth, Materials, Smoke and
    Fire) and below them Add Dynamics Solver, Simulate, Cancel Simulation,
    Clear Cache and Bake to Keys. Forces > Add Surface Force adds a
    Surface force.
63. Liquid on a ground without thickness. A one-polygon 4 m plane made a
    Collider, a 40 cm cube 1 m above it made Liquid, Simulate to frame 60:
    the water splashes and spreads on the plane, none shows under it. Turn
    the plane 180° about X: the same. A sphere with its top half deleted,
    made a Collider, and a smaller cube of Liquid in it: the bowl holds
    the water.
64. Coupled constraints. Two 1 m boxes 0.2 m thick standing apart on
    edge, each made Dynamic with a Hinge to the world through its
    centre, hinge axes along Z. On the first hinge switch the Motor on
    (2 rad/s). On the second, under Follow, pick the first and set Ratio
    to -0.5. Play: the second box turns the other way at half the speed,
    and after several turns still keeps the ratio. Set Ratio to -2: it
    turns twice as fast. Make a third box with a Slider (X axis
    sideways) and let it follow the first hinge with Ratio 0.1: it slides
    back and forth as a rack would. Two loads on vertical sliders, one
    twice as heavy, the second following the first with -1: the heavy one
    sinks, the light one rises as far. Pick Nothing under Follows: the
    Ratio row greys out. Save, reopen: Follows and Ratio are kept.
65. Linked copies. A floor collider and a thin box ridge 1 m up. An
    Instancer puts a 0.2 m cube on eight points in a row 0.25 m apart
    above the ridge; make it Dynamic. Under Link Copies choose Add Link
    Constraint: a Ball constraint appears and Link With names it. Play:
    the row drapes over the ridge as one chain and its ends hang down;
    pick Nothing and play again: the cubes fall apart. Change the
    pattern to a Hinge, turned so its X axis is the cubes' Z: the chain
    only folds about Z. Put the points on a ring and switch Closed Loop
    on: the ring stays closed. Save, reopen: Link With and Closed Loop
    are kept.
66. A flame that lasts. With the fire from item 51 (Rich Limit 3), set
    **Flame Life** to 0.05 s in the Fire section (its hover text explains
    it) and simulate again: the thin sheet now trails tongues of flame
    upward and the flame looks fuller; the smoke and the way the fire
    rises don't change. Undo puts 0 back. Save, reopen: Flame Life is
    0.05 s.
67. Smoke that pushes things (plan section 10). Make a 0.3 m box a Fire
    Source at y = 0.3 and give the source Velocity [0, 2, 0]. Add
    Particles (Point Emitter) at y = 0.8 with Gravity Scale 0, Rate 0,
    Burst 50, Speed 0. Choose Animate > Dynamics > Forces > Add Flow Force:
    the Force tab shows Type Flow and Flow Source the fire's domain,
    and the viewport draws three rising wisps. Play: the particles rise
    with the flame and spread where it curls; switch the force off: they
    hang still. Put a pinned cloth and a small dynamic box in the plume:
    both are blown up. Set Flow Source to None: the solver's tab names the
    force. Save, reopen: Type and Flow Source stay.
68. A water balloon (plan section 10). Make a 1 m box a Liquid Material
    Body with its domain around a 0.3 m cube, and switch Fill Mesh off:
    playing shows no liquid. Make the 0.3 m cube a cloth. On the liquid's
    Take In rows, set Take In From to the cube and Take In by Value to
    pop. Add a rule on the cube that sets pop to frame == 10. Play: on
    frame 11 the cube is full of water, which falls out of its shape.
    Set Take In From to Nothing: Take In by Value greys out and no water
    comes. Undo: the rows come back, one step each. Save, reopen: the
    three rows stay.
69. Stretched rubber (restScale). Add a 1 m plane with 10 × 10 segments
    standing upright and make it cloth with its top edge pinned. In the
    Cloth tab's **Values**, Add Value **restScale**: it starts at 1 and its
    hover text explains it. Set it to 0.6 and play: the cloth hangs
    clearly shorter and pulls in at the sides. Set it to 1.4: it hangs
    lower and folds. Add **breakStretch** 0.5 with restScale 0.5: the cloth
    tears along the pinned top edge in the first frames. Undo each. Save,
    reopen: the values are kept.
70. A water balloon. Add a sphere 8 cm across (24 segments) and make it
    cloth with Push Bodies on, its top vertices pinned, **restScale** 0.8
    and **breakStretch** 0.6. Add a slightly smaller sphere inside it and
    make it a Liquid Material Body with Push Bodies on (Resolution 5 mm).
    Play: the balloon hangs full and keeps its size, no water runs out.
    Add a rule on the cloth: When `frame >= 20 && @x > 0.03`, Set
    `breakStretch`, To `0.01`. Play again: at frame 20 the rubber tears on
    that side and snaps away, and the water falls out. Key the solver's
    Time Scale to 0.02 from frame 19 to watch it in slow motion.
71. Swelling sand. Make a 0.4 m cube at y = 0.2 a Sand Material Body and
    add the value **swell** from the Values list: it starts at 1. Set it
    to 1.5 and play: over the first frame the sand grows and its grains
    push apart, so the pile ends wider than the same sand without swell.
    Add a rule on the body: When `frame >= 10`, Set `swell`, To `0.7`.
    The sand doesn't pull back together. Try to add a value named
    **swollen**: it is refused, the solver writes it.
72. A tap (plan section 15). Add a cube 0.1 m wide at y = 0.6 and make it
    a Liquid Material Body; Domain: Automatic off, Min −0.5, 0, −0.5, Max
    0.5, 0.8, 0.5; Start Velocity 0, −1, 0. Under Behaviour, Keep Full
    Start and Keep Full End are grey and say to switch Keep Full on. Switch
    it on: they light up, both Auto. Play: a square stream pours from the
    cube and pools on the floor, and the cube stays full. Keep Full Start
    10: the cube is empty until frame 10, then pours. Keep Full End 30: it
    stops pouring after frame 30 and the last of it falls. Undo three
    times: Keep Full is off and the cube only falls. Save, reopen: the rows
    stay.
73. Jelly. Make a 0.4 m cube at y = 0.8 and choose Animate > Dynamics >
    Materials > Make Jelly. On the Material Body tab the Type reads Jelly,
    Stiffness 50000 Pa, Poisson's Ratio 0.4 and Density 1050 kg/m³;
    Friction Angle, Cohesion, the snow rows and Bulk Modulus are greyed.
    Play: the cube drops, squashes as it lands, wobbles and keeps its
    shape. Preset > Rubber makes it bounce stiffly, Preset > Foam makes it
    light and soft. Save, reopen: it is still jelly.
74. A flame that runs along fuel. A Smoke Domain at the origin, Grow off,
    Size 0.6, 0.12, 0.08, Voxel Size 0.01. Make a 0.56 × 0.02 × 0.06 m box
    at y = 0.02 a Smoke Source with Fuel 20, Density 0, Temperature 0,
    Start 1, End 2, and a sphere 3 cm across at x = −0.27, y = 0.02 a
    Smoke Source with Temperature 900, Density 0, Start 6, End 7. Simulate
    to frame 40: only the left end burns, then the flame dies and the fuel
    stays. Set **Flame Speed** to 0.5 m/s in the Fire section (its hover
    text explains it) and simulate again: the flame runs right along the
    layer, about 20 cm in the first half second, and burns most of it.
    Undo puts 0 back. Save, reopen: Flame Speed is 0.5 m/s.
