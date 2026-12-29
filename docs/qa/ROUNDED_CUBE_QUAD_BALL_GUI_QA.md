# Rounded Cube and Quad Ball: GUI check

Branch `rounded-cube-quad-ball` (2026-12-02). For Jason or Codex; tests
cover the shapes, this is the hands-on pass.

1. Create tab > **Cube**, drag a box. In Tool Properties set **Radius**
   0.1 m: edges and corners round, the box stays the same size.
2. **Radius Segments** 1, then 4: rows across each rounded edge change.
   Turn **Sharp** off: the holding rows next to each edge go away.
3. **Axis** X, Y, Z: the triangles at the corners turn to face that axis.
4. **Bulge** is grey with a reason while Radius is 0; with a Radius,
   0.5 makes the corners fuller.
5. Press Tab (subdivision) on the dropped box with Sharp on: edges stay
   tight.
6. Drop, then start **Cube** again: the rounding comes back. **Reset Tool
   Attributes** puts it back to Radius 0.
7. **Sphere** > Sphere Mode **Quad Ball**, Subdivision Level 0 to 6: a
   cube cage of quads that gets rounder; Tab-subdivided it's close to the
   Radius. Drop and start Sphere again: Quad Ball is remembered.
8. Mesh Stack > Add Operator > Create/Primitives > Cube and Sphere: the
   same rows (Radius, Radius Segments, Sharp, Bulge; Sphere Mode Quad
   Ball) change the step's shape. Undo each change.
