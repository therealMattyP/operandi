# Curves in renders (Render Curves): what is ours or still to come

Spec: SECTION-CUTS part B (CRV-01 to CRV-84, measured 2027-01-01).

- **CRV-Q01 (to build).** The radius and twist gradients along a curve
  (CRV-11 to CRV-17) and filled closed curves (CRV-50 to CRV-54) are
  measured, but not built: each needs its own editor or command.
- **CRV-Q02 (ours).** Pixels has a radius of its own that starts at 1. The
  reference's start value, 0.05, is measured for metres only (CRV-01), and
  0.05 pixels would show nothing.
- **CRV-Q03 (ours).** Where the reference is at odds with itself we follow
  the spec's own advice: Start and End on lines work as on any curve
  (CRV-08), a polygon tube's corners don't turn when Start moves (CRV-22),
  its ends are lit flat (CRV-26), Pixels means pixels with Polygon Tubes and
  in views without perspective too (CRV-32, CRV-33), a closed line's last
  corner is pointed like the others (CRV-41), and round tubes get the same
  UVs as polygon tubes (CRV-64).
- **CRV-Q04 (ours).** A polygon tube's corner points are cut off past 10
  radii, for lines that all but double back.
- **CRV-Q05 (ours).** A round end and a flat end take the texture's edge
  (V 0 or 1) all over. Not measured in the reference (CRV-84).
- **CRV-Q06 (ours).** A strip of 2 sides is one sheet, seen from both sides.
