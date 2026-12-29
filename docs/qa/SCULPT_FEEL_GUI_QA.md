# Sculpt feel: GUI check (spec sculpt-feel SF-01..31)

A hands-on pass for Jason (or Codex) on the QA build of branch
`sculpt-feel`. Use a dense sphere (Sphere, then subdivide to about 50k
polygons) and the default brush settings unless a step says otherwise.
Compare with the reference side by side if you can.

1. **Push, one click.** Click on the sphere without moving. Nothing
   happens (SF-03). Now drag a short way: the first dab appears only once
   the pointer has moved a little (SF-04).
2. **Push, a line.** One steady stroke across the sphere. The ridge is
   rounded, soft at its edges, with no flat top or sharp rim (SF-01, SF-10).
3. **Push, back and forth.** Go over the same line several times in one
   stroke. It keeps rising, more slowly each time, instead of stopping dead
   (SF-11).
4. **Push vs the old build.** The stroke should feel lighter and smoother
   than before: dabs are twice as far apart and each one is softer at its
   edge (SF-05, SF-06). This is the main thing to judge.
5. **Inflate.** Same as 2 and 3 on a curved area: it swells, and on a flat
   area it lifts like Push. Points don't slide sideways as the bulge grows
   (SF-14).
6. **Smooth.** Drag over a lumpy area. Smoothing is strongest under the
   middle of the brush and fades softly toward the rim (SF-18). It doesn't
   depend on how fast you drag, and holding the pointer still adds nothing
   (SF-15). Offset Amount is greyed, and a
   middle-drag says why instead of changing it (SF-17).
7. **Shift smoothing** with Push: feels the same as the Smooth brush, and
   Smooth Amount is greyed until Smooth Mode is Low Pressure or Uniform
   (SF-19).
8. **Fold.** A line digs a groove (it used to come out raised) (SF-20).
9. **Scar.** A line pinches points in toward the stroke with a shallow dip:
   a crease rather than a dent (SF-21).
10. **Flatten** on a bump: one dab already flattens its top a little (SF-22).
11. **Emboss.** A press without moving raises the patch slightly (SF-25);
    dragging still raises or lowers it as before.
12. **Smudge.** A long stroke drags the surface about a third of the
    stroke's length, not all the way (SF-29).
13. **Pinches and Spin** act once per pointer move (holding still adds
    nothing). Their strengths are estimates (SF-Q5): say if they feel too
    strong or too weak.
14. **Interpolation Step 20 %** with Push: a line comes out about half as
    high as at 5 %, made of fewer, stronger dabs (SF-07).
15. **Painting** (painting builds): the Fat tip is the new soft bell there
    too. Check a paint stroke with the default tip still looks right.
16. **Pen tablet** (if you have one): pressure behaves as before (SF-Q3).
