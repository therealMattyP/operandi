# Edge Chamfer with a profile (CPF-01..30, issue #2652)

Built from the measured rules (`edge_chamfer_profile.rs`). Answers the Edge
Chamfer half of PR-Q02 and EBC-Q-PRF1; Edge Bevel keeps its own layout.

- **CPF-24 Deliberate difference.** Ends that differ by less than a millionth
  of the profile's length count as level, so a dip stays a dip. The reference
  turns such a profile round when its last point is lower by even 0.00000003,
  which saving it can add.
- **CPF-30 (open for runs with two ends) Which side a lopsided profile starts
  from.** Measured for loops: away from the lowest-numbered polygon that shares
  an edge with the loop, each loop for itself (CPF-31). Built the same for a
  run that doesn't close.
- **CPF-Q01 (open) A user profile drawn as a smooth curve.** Built: a row for
  each point it was saved with.
- **CPF-Q02 (open) Bends within a flat surface, and slanted ends.** Built: the
  height goes by the strip's own width there too.
- **CPF-Q03 (open) Loops that cross or meet, Edge End Triangle
  Fan, open edges with Boundary Extend, the Mesh Stack's Edge Chamfer.** Not
  measured with a profile. The corner fills are unchanged, the flap on an open
  edge stays flat, and the Mesh Stack operation has no profile.
- **CPF-Q04 (open) Edge Bevel with a profile on a flat wall.** Not measured.
  Built: Edge Chamfer's layout when every selected edge is flat (its own used
  to come out flat there), as the maintainer is moving Edge Chamfer's options
  into Edge Bevel (2027-01-02). With any bent edge in the selection, Edge
  Bevel's own layout, as before. The Mesh Stack step is unchanged.
