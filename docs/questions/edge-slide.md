# Edge Slide

Rules: EDGE-SLIDE-CORNERS.md (ESC-01..30) and LXO-MESH-OPERATIONS.md
(LMO-121). Code: `edges/edge_slide.rs`, `edges/edge_slide_duplicate.rs`.

- **SL-Q19 (answered 2026-12-31, ESC-30).** What the step does to the UVs when it
  names a UV map: nothing, neither points nor UVs change.
- **SL-Q20 (answered 2026-12-31, ESC-01..07).** Which side a positive amount
  slides to when the chosen edges turn a corner: the first edge decides, and
  the rest follows on that side. The corner point stays on the inside and
  goes straight on outside.
- **SL-Q21 (answered 2026-12-31, ESC-10..13).** **Duplicate** round a corner.
- **SL-Q22 (open).** The side with Symmetry on. A chain and its mirror image can
  have their first ends at opposite ends, so the first edge could send them
  the same way instead of mirrored. Until it's measured Symmetry keeps the
  older rule, where every point counts.
- **SL-Q23 (open).** The interactive tool round corners. The rules were measured
  with the Mesh Stack step; the tool shares them. Of the seven slanted loops
  measured with the tool earlier (SL-02) three fit, up from two
  (`KNOWN_DIFFERENT` in `tests/edge_slide_duplicate.rs`).
- **SL-Q24 (open).** Corners where more or fewer than four polygons meet, and a
  negative amount when the first edge is on the border (ESC-04). They follow
  the same rules; more than two chosen edges at one point keep the older
  ones.
- **SL-Q25 (our choice, ESC-20/21).** Rings, and chains whose ends are level: the
  reference changes from run to run. Ours is always the same: level ends are
  compared on the next longest axis, then by point number.
