# Extrude and Bridge on a curve (GitHub #1868, CM-05, CM-07, CM-13..15)

Spec `curve-in-mesh-1868` v4. Earlier questions (CMB-Q1..Q3) are in
[SPECIFICATION_QUESTIONS.md](../SPECIFICATION_QUESTIONS.md).

- **CMB-Q4 (our own rule, Jason 2026-12-24, CM-Q5).** Where Extrude's extra
  samples go in a sharp bend isn't measured. Operandi: each of a span's 7
  equal steps that turns by more than 10 degrees is cut again into equal
  pieces, as few as keep each piece within 10 degrees; collinear samples
  merge (`curve_tool_samples.rs`). Measured counts it doesn't match exactly:
  the 3-span fixture gives 27 segments here (reference 25), the 90-degree
  bend 20 (reference 18).
- **CMB-Q5 (our own rule, Jason 2026-12-24, CM-Q6).** Which face corner each
  Bridge curve point joins isn't measured. Operandi: points and corners are
  matched by fraction of length (along the curve, round the face in its own
  winding), starting and ending at the face's first corner; the curve runs
  whichever way gives the shorter joins (`edges/bridge/bridge_curve.rs`).
- **CMB-Q6 (open, CM-Q8).** Closed curves in Extrude and Bridge aren't
  measured: a picked one is refused; with nothing selected Extrude leaves it
  as it is.
- **CMB-Q7 (open).** Operandi's Bridge has no Steps setting, so a curve is
  always cut at the reference's default (Steps 10, 11 segments, CM-14).
  Bridge's Segments, Twist, Mode and Tension with a curve aren't measured
  and don't apply; one curve at a time, joined to one face group.
- **CMB-Q8 (open).** Extrude on a curve with a falloff or Symmetry on isn't
  measured: a picked curve is refused; with nothing selected curves stay.
- **CMB-Q9 (our own choices, not measured).** Face + curve picked: the face
  caps stay selected as usual and the strip isn't. Points used only by the
  removed curve go with it. Extrude with no offset leaves the curve.
  New strip and bridge polygons have no UVs.
