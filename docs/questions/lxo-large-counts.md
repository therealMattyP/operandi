# LXO import: large polygon counts

- **LXI-Q01 (open).** Are any of the 16 bits before a polygon's corners
  flags in newer LXO files (format 16)? Import reads all of them as the
  corner count (`lxo/phase1.rs` `polygons_chunk`, 2026-12-27): with only the
  low ten, files with bigger polygons lose their place and are refused.
  The files tried so far read to their exact end that way, but none had
  the top three bits set.
- **LXI-Q02 (open).** Is a Hermite curve's point count limited to ten bits?
  Import still reads ten there.
