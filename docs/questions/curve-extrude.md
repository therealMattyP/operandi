# Curve Extrude and Curve Clone in the Mesh Stack

Measured rules: CURVE-EXTRUDE-SECTIONS, CES-01 to 51.

- **CES-Q01 (open).** How Automatic picks a step between its smallest and its
  largest on a curve that bends unevenly (CES-26). Ours goes on until the
  curve has turned by twice the Smoothing Angle. Even bends and straight
  lines get the measured number of steps; uneven ones get up to seven fewer
  out of fifty.
- **CES-Q02 (own choice).** On a closed curve that isn't flat the reference
  adds one more section (CES-27). Ours doesn't.
- **CES-Q03 (own choice).** On a path of straight lines our steps keep a
  section on every corner. The measured rule spaces them evenly and cuts the
  corners, which would change saved scenes.
- **CES-Q04 (own choice).** Which way round slanted polygons go when they lie
  exactly along the path (CES-46), and which direction Angle turns about when
  two sides of the box are equally thin. Ours take the largest part as
  positive, and the first direction.
- **CES-Q05 (open).** Polygons joined to others, and curves swept on their
  own, with an Angle or a Pivot. They keep the placement from before, and
  Pivot does nothing there.
- **CES-Q06 (open).** With Align to Normal off and the polygons lying along
  the path, the walls have no width and the step refuses, as before. The
  reference makes them.
- **CES-Q07 (open).** A Size of 0.5 did nothing in the one scene measured;
  ours shrinks toward the end.
