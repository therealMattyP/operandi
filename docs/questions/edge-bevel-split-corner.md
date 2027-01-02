# Edge Bevel and Edge Chamfer: one edge ending where extra edges meet

Measured 2027-01-01 (CSP-01..47, issue #3212).

**Deliberate difference, decided by the maintainer on 2027-01-01. Don't
"fix" it back in a parity check.** Where the polygons beside an extra edge
bend, the reference keeps the old corner point, which sticks out past the
round (CSP-10, CSP-21, CSP-41). Operandi uses the clean corner it measured on
a flat top there too (CSP-01..03, CSP-40), for both tools.
`slides_off_point` in `edge_bevel_junctions.rs`; test file
`edge_bevel_split_corner.rs`.

- **CSP-Q01 (open).** Where a bent top ends and a steep cap begins. Steep
  caps keep the old point as measured (EBS-07..10, polygons 60° apart at the
  extra edge). Operandi draws the line at 45°, its existing limit for
  "one surface". This is our choice: the reference makes no such difference.
- **CSP-Q02 (open).** On a flat top the reference ends Edge Chamfer's extra
  edges on one of the strip's two outer points, without a rule anyone found
  (CSP-20, CSP-43). Operandi always takes the one measured with a single
  extra edge, also with several.
- **CSP-Q03 (open).** An extra edge too short for its new point. Not
  measured; the corner then closes as it did before, so the bevel still
  works.
- **CSP-Q04 (open).** Edge Chamfer with Edge Shape Square or Sharp, or beside
  a steep cap. Not measured; it keeps the old point, as before.
