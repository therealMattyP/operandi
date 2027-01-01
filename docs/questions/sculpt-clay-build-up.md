# Sculpt Clay: how it builds up

Spec brush-fixes-2027-01-01 CLAY, CLB-01..11. The rule is fitted to
measurements (12 % off on average), not known to be the reference's own.

- **CLB-Q01 (open).** One 9-point line with long gaps between the mouse moves
  did nothing at all when measured. Ours builds as usual (CLB-11).
- **CLB-Q02 (open).** **Ctrl** and the Density Modes aren't measured with a
  drag. Ctrl works as before, and the fade applies in every Density Mode.
- **CLB-Q03 (open).** Offset Amount above 100 % isn't measured. A point never
  passes a dab's plane, as before (`sculpt_clay.rs`, 2027-01-01).
