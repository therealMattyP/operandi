# Duplicate tools: polygons on top of each other after Merge Vertices

- **DUP-Q09 (open).** When a copy lands exactly on the original, facing the
  same way (a closed mesh centred on the mirror plane), which polygons stay?
  It isn't measured. Operandi keeps the original and drops the copy
  (`duplicate.rs` `coincident_faces`, GitHub #2212, 2026-12-26). Back-to-back
  pairs still both go (MR-43, DUP-Q01).
