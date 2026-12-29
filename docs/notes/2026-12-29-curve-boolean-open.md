## What's new

- **Curve Boolean** works with open straight curves: cut a line with a square,
  a square with a line, or two lines with each other. **Trim Open Curves** cuts
  the loose ends off, and **Self Intersection** adds a point where a curve
  crosses itself. The Mesh Stack step has the same options.

## Build log

- Issue #2783, branch curve-boolean-open: BTY-30..32, 34, 35, 60..76 in
  `curve_tools/curve_boolean_open.rs`; two closed curves keep the old code.
  Tests: `tests/curve_boolean_open.rs`. Open: CBO-Q01..Q07. Not hand-checked.
