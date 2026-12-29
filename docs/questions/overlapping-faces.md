# Overlapping faces in one plane: which one renders

Of two faces that face the same way the later one shows (item order, then
polygon order; a light over everything), as the 3D view draws them. That is
**Operandi's own rule, not parity**: the reference has no fixed rule there.
Of two that face opposite ways, each shows on its own side
(`operandi-cycles/src/overlaps.rs`, 2026-12-27).

- **OVF-Q01 (answered 2026-12-27, SPF-01..03).** Which of the two does the
  reference's renderer show? Facing the same way: mostly a mix of both, not
  decided by any order, so our own rule stays. Facing opposite ways: the one
  turned to the camera, as here (measured within one mesh).
- **OVF-Q02 (answered 2026-12-27, SPF-04).** Is the overlap lit exactly like
  the faces around it? Yes, as here.
- **OVF-Q03 (open difference, SPF-05).** Where a see-through face shows, the
  reference looks past the other face in the same plane to what lies behind
  both. Here the other face still shows through it.
