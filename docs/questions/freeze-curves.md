# Freeze as a Mesh Stack step, on curves

Rules: FREEZE-CURVES.md (FZC-01..13). Code: `curve_tools/curve_walk.rs`.

- **FZC-Q01 (open).** How the reference picks each step at a Curve Refinement
  Angle below 0.3 radians. It turns by 1.8 to 2.1 times the angle; ours
  takes exactly twice. The number of points is the same or one fewer.
- **FZC-Q02 (open).** Closed curves. They are cut as the Freeze command does.
- **FZC-Q03 (open).** **Freeze Curves As** Polylines. It gets the same points as
  Faces, and a Curve of two points stays a line.
- **FZC-Q04 (our choice, FZC-13).** An S-shaped span always gets points and the
  end of a straight span is always hit; the reference misses both at times.
