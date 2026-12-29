# Axis Drill step: Auto, sliced edges, front side

Rules: booleans/BOOLEAN-TYPES.md BTY-20..26 (2026-12-28).

- **ADS-Q01 (open).** Axis Auto with a bent outline, or outlines that don't
  lie in one plane. No rule was found, so the step asks for X, Y or Z
  (`slicing/drill_front.rs` `auto_direction`, 2026-12-29).
- **ADS-Q02 (open).** Front Face Only when something covers only part of the
  outline: refused (`front_sides`, 2026-12-29).
- **ADS-Q03 (open).** Front Face Only when the outline runs through a side
  that faces it: refused (`View::place`, 2026-12-29). Lying right on the side
  is measured (BTY-27): it is cut.
- **ADS-Q04 (open).** Front Face Only with Auto and sides facing the outline
  both before and behind it: refused (`front_sides`, 2026-12-29).
- **ADS-Q05 (open).** A set of the same name that the mesh has already: the
  new edges join it, as in the slice steps (`keep_edges`, 2026-12-29).
