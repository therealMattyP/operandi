# Duplicate tools: polygons on top of each other after Merge Vertices

- **DUP-Q09 (open).** When a copy lands exactly on the original, facing the
  same way (a closed mesh centred on the mirror plane), which polygons stay?
  It isn't measured. Operandi keeps the original and drops the copy
  (`duplicate.rs` `coincident_faces`, GitHub #2212, 2026-12-26). Back-to-back
  pairs still both go (MR-43, DUP-Q01).
  Measured 2026-12-31 (BED-05, BED-07): the reference keeps every polygon,
  back to back or facing the same way. Operandi's clean-up is therefore its
  own rule, kept until the maintainer decides otherwise: dropping it changes
  every Mirror of a closed half.
- An edge may now hold three or more polygons after Merge Vertices (BED-03,
  BED-04, #3109), so that is no longer a reason for the clean-up. Whether
  Radial Array, Scatter Clone and the curve and path clones merge the same
  way isn't measured; they share the step.
