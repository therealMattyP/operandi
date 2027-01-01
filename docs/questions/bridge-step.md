# Bridge as a Mesh Stack step

Rules: BRIDGE-OPERATION-POLYGONS.md (BMO-01..20).

- **BMO-Q01 (open).** Which point the reference starts from when it joins two
  islands of 2 x 1 polygons: its result came out half a turn twisted, in the
  tool as well (BMO-12). Operandi keeps the least twisted pairing, which is
  straight there (`meshop_bridge_polygons.rs`, 2026-12-29).
- **BMO-Q02 (answered 2026-12-31, LMO-08).** An LXO file names Selection
  Type with a number of its own (BMO-03): a four-letter code, `POLY` for
  polygons. The import of Mesh Operations reads it
  (`lxo/mesh_stack_import.rs`).
- **BMO-Q03 (answered 2026-12-31, BZT-01..03).** A column with no direction at
  either end runs straight, in Curve and in Smooth. The limit is a length of
  1e-10, so a direction that is zero only by rounding can go either way, as
  in the reference (BZT-07).
- **BMO-Q04 (open).** Curve between two sections in one plane, such as two holes
  in a wall. Operandi arcs out of the plane there (`edges/bridge.rs`); the
  rule above says straight, but it was measured on sections at an angle.
  With one segment the sides of two aligned polygons there have no width, and
  Bridge still refuses them; between sections at an angle it keeps them.
