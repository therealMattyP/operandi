# A Mesh Stack step's on/off switch, driven

- **MSW-Q01 (answered 2026-12-31, RNB-30, RNB-31).** Which numbers count as
  on when a link drives a mesh operation's own switch? Above 0 is on, 0 is
  off; below 0 is off straight from a channel and on through a rig node.
- **MSW-Q02 (open).** That was measured on one mesh operation (RNB-36).
  Ours is one rule for all of them. A step's other on/off values still
  switch at 0.5, not measured.
- **MSW-Q03 (open).** A rig node takes numbers as small as 0.000000000001
  as 0 (RNB-32), where the limit is isn't measured. Ours: only 0 itself.
