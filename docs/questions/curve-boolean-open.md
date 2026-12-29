# Curve Boolean with open curves

Rules: booleans/BOOLEAN-TYPES.md (BTY-30..35, 60..76, 2026-12-29). Code:
`curve_tools/curve_boolean_open.rs`. All of these are refused with a message
unless it says otherwise.

- **CBO-Q01 (open).** Smooth open curves (Bezier, B-Spline, Catmull-Rom).
- **CBO-Q02 (open).** Clip with an open curve.
- **CBO-Q03 (open).** Trim with Merge Curves on, beyond BTY-73. Trim with a
  line that ends exactly on the other curve, crosses itself, or crosses more
  than twice.
- **CBO-Q04 (open).** Self Intersection with Union, Intersect and Subtract.
- **CBO-Q05 (open).** Close Open Curves: BTY-33 has one shape measured only.
- **CBO-Q06 (open).** Several selected or several other curves when an open one
  takes part. An open curve beside closed ones that cut each other is left
  alone, as before.
- **CBO-Q07 (open).** Sides that run along each other, and two open curves
  where one ends exactly on the other.
- **CBO-Q08 (not refused).** Lines with only two points were never measured.
  They follow the same table as longer lines.
- **CBO-Q09 (ours).** Every open part runs like the curve it came from
  (BTY-66). A crossing on a corner keeps that corner's height.
