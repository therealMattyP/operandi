# Boolean on smoothed meshes (2026-12-24)

- **BSM-Q01 (answered, in part a rule of ours).** Measured on a 1 m cube with
  a 0.4 x 2 x 0.4 m bar through it, Subdivision and Catmull-Clark alike.
  - *Command, plain cutter:* every polygon of the target becomes plain, the
    untouched sides too, and the result is closed. Built.
  - *Command, smoothed cutter:* the walls keep the cutter's kind, plain caps
    cover the hole's ends, and the smoothed walls sit inside as an open tube.
  - *Mesh Stack step:* the target stays smoothed. A plain cutter leaves no
    walls at all; a smoothed one leaves caps over the hole. Union leaves the
    walls inside the solid. Nearly all of these have open edges.

  Only the first gives a usable solid, so for the rest Operandi has its own
  rule (BTY-83, confirmed 2026-12-29): the command and the step keep a
  smoothed target's smoothing, makes the plain polygons the same
  kind and creases every one of their edges fully. Polygons with a notch are
  cut into convex pieces, as they fold when smoothed. The drawn surface is then
  closed, and plain walls stay flat.
- **BSM-Q02 (open).** A plain target with a smoothed cutter isn't measured. As
  before, the command leaves it plain and the step makes it smoothed, creased.
  Neither has gaps (`command_kinds`, 2026-12-29).
- Not measured: other shapes and levels, how the reference looks in its 3D
  view, and the other tools that share the engine (they keep each polygon's
  kind, as before).
