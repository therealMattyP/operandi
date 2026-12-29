# Edge Join: which edges pair up

The rule is KC-05: pairs by selection order, from the last edge back
(`edges/edge_commands.rs`, 2026-12-25).

- **EJ-Q01 (open).** With four or more selected edges, some sharing points, a
  few selections weld extra points, sometimes three into one. What decides it?
  Operandi follows KC-05 there too.
- **EJ-Q02 (open).** Where does Join start on a closed ring of edges? Operandi
  refuses a ring, as before.
- **EJ-Q03 (open).** With Symmetry on, how do more than two edges per side
  pair? Operandi still takes two edges, or two on each side.
