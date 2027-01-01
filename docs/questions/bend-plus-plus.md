# DForm (first called Bend++): what the public help leaves open

DForm is modeled on the public help page of another application's Bend
deformer (Jason, 2026-12-29). These are the places that page is silent, and
what Operandi does meanwhile (`bend_box.rs`, `deform_box.rs`).

- **BPP-Q01 (open).** What does the bend do with that page's "Keep Length"
  switch off? Not described, so there is no switch: the length is always
  kept.
- **BPP-Q02 (open).** Which Mode and Origin does it start with? Operandi's
  choice: Limited, Bottom.
- **BPP-Q03 (open).** How do the two Center origins share the Strength?
  Operandi's choice: the whole box turns by Strength, half on each side.
- **BPP-Q04 (open).** How much does a drag of the Strength handle bend?
  Operandi's choice: the end keeps up with the pointer for small bends; away
  from the handles 100 points turn 1 radian, as Bend's ring.

Operandi's own additions, not from that page: dragging the ends of the box,
the drag away from the handles, falloffs and Symmetry, and the rings along
the curve (`bend_rings.rs`; a click that sets the start; Jason's design, 2026-12-30): size and twist at
each ring, how softly the bend starts and stops, how much each stretch bends, the turn of the bend at the rings
between the ends (`bend_curve.rs`), dragging the curve to move the box, and
the warning when the mesh may fold.

- **BPP-Q05 (open, for Jason).** Should a ring size width and depth apart?
  Today one Size does both, so a flat plank gets thicker as it gets wider.
