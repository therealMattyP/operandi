# Edge Chamfer: Stop At Edge and the handle

- **EBC-Q-CSE1 (open).** A closed loop round one polygon (all four top edges
  of a box): its inside corners don't stop the chamfer (CSE-07), so past the
  middle the polygon would turn over. Stopping there too would be our own
  addition, for the maintainer to decide. Meanwhile an Offset that long is
  refused, as before (`edge_bevel_junctions.rs`, 2026-12-27).
- **EBC-Q-CSE2 (open).** Mitering above 0: the chamfer's own points hold at
  the limit, but no rule was found for the added edges. They keep their own
  rule, on the held chamfer.
- **EBC-Q-CSE3 (open).** Mode Width with Stop At Edge off isn't measured. A
  point that would run past its edge does so, as before.
- **EBC-Q-CSE4 (open).** The handle's direction for several edges (CSE-22).
  Operandi uses Edge Bevel's: the edges' average normal.
