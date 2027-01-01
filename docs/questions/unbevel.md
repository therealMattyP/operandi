# Unbevel

Measured 2026-12-31 (UNBEVEL.md v2, UNB-xx). Not built, or ours:

- **UNB-Q01 (not built).** The modes Flat and Square (UNB-40 to UNB-45), and
  the dialog that asks for the mode (UNB-02). Ours is Convergence.
- **UNB-Q02 (not built).** A chain whose sides are parallel, such as a rounded
  slab end, closes to the middle of its first and last point in the reference
  (UNB-18). The same rule wrecks a bevel when its long edges are selected
  (UNB-12), so ours refuses parallel sides.
- **UNB-Q03 (not built).** One strip alone on a cube with every edge beveled
  (UNB-22): the reference's points differ between one row and several. Ours
  refuses.
- **UNB-Q04 (ours).** Every edge of a bevel selected, as Edge Bevel leaves
  it: the reference does nothing (UNB-13). Ours refuses with a message.
- **UNB-Q05 (open).** Which end's map value a joined point takes (UNB-51).
  Ours takes the lowest-numbered point's.
