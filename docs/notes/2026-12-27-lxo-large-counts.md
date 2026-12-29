## What's new

- **LXO** scenes with very detailed CAD polygons (more than 1,023 corners)
  or more than about 65,000 different polygon tags open now. Before, the
  whole file was refused.

## Build log

- LXO import read a polygon's corner count as ten bits and a polygon's tag
  index as two bytes. The count is the whole
  16-bit word now (`lxo/phase1.rs` `polygons_chunk`, provisional, LXI-Q01),
  and the tag index is read like a point index, four bytes from 0xFF00 on
  (`phase1.rs` and `lxe.rs` `tag_chunk`); export writes it the same way.
  Tests: `lxo_large_counts.rs`. Unchanged: Hermite curve counts, the
  readers for formats 2.x to 4.x, and export's limits (1,023 corners,
  65,536 tags), which still refuse with a message.
