# Rig: Logic, Math Multi, Measure Distance and Random nodes

- **RLN-Q01 (answered, measured, 2026-12-31).** When are two numbers equal
  for Logic? When they differ by no more than the larger of `1e-10` and
  `2.97619e-7` times the value (`value_nodes.rs` `holds`), for all six
  comparisons. And and Or take anything but exactly 0 as true.
- **RLN-Q02 (answered, measured, 2026-12-31, RNB-20 to 26, RGM-50).** What
  does a disabled modifier give what it feeds? 0, and so does a division by
  zero in Math. Jason chose the measured rule on 2026-12-31; until then each
  channel went back to its own value (Sylvain, 2026-12-29). A formula gives
  infinity or "not a number" there: the next node reads that as it is, and a
  driven channel gets 0, which is Operandi's own rule (RNB-23).
- **RLN-Q05 (open).** Blend, Clamp and Math Multi switched off, and Math
  Multi dividing by zero, weren't measured. They follow the same rule.
- **RLN-Q06 (open).** How small a divisor still counts as 0? Measured at
  0.000000000001 only, which is where ours stops (`value_nodes.rs`).
- **RLN-Q03 (answered, measured, 2026-12-31).** Does a driven Visible of
  Yes show an item whose eye is off? Yes, and so does Default: only the
  driven value counts. Under a parent driven to No (Hide Children) a child
  whose Visible is Yes is still drawn. An undriven No (Hide Children) hides
  every child, as before.
- **RLN-Q04 (answered, 2026-12-31).** Random's numbers are Operandi's own
  (SplitMix64 of the seed): a scene from another program gets the same
  range, not the same numbers. Min and Max are sorted first.
