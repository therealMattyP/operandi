# Axis Drill step: Auto, sliced edges, front side

Rules: booleans/BOOLEAN-TYPES.md BTY-20..26 (2026-12-28).

- **ADS-Q01 (answered 2026-12-31, EOC-12; not built).** Axis Auto with a bent
  outline follows a best fit through all of the cutter's points, in the
  cutter's own space. The step doesn't have that space yet, so it still asks
  for X, Y or Z (`slicing/drill_front.rs` `auto_direction`).
- **ADS-Q02 (open).** Front Face Only when something covers only part of the
  outline: refused (`front_sides`, 2026-12-29).
- **ADS-Q03 (open).** Front Face Only when the outline runs through a side
  that faces it: refused (`View::place`, 2026-12-29). Lying right on the side
  is measured (BTY-27): it is cut.
- **ADS-Q04 (open).** Front Face Only with Auto and sides facing the outline
  both before and behind it: refused (`front_sides`, 2026-12-29).
- **ADS-Q05 (open).** A set of the same name that the mesh has already: the
  new edges join it, as in the slice steps (`keep_edges`, 2026-12-29).
