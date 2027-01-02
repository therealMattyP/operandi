# Spiral: Operandi's own choices

Spiral is Operandi's own design (Jason, 2027-01-01), not modeled on another
application's tool. These parts Jason hasn't said yes or no to, and expects
to adjust after trying it (`curve_tools/spiral.rs`).

- **SPI-Q01 (open, for Jason).** Is one **Easing** for the whole spiral
  enough, or should each ring have its own? Today there is one.
- **SPI-Q02 (open, for Jason).** Are the starting values right? 12 turns
  (Jason's), a radius of a quarter of the first two clicks' distance, and 12
  points per turn. They are constants at the top of `spiral.rs`.
- **SPI-Q03 (open, for Jason).** Should a spiral close into a ring? Version 1
  doesn't.
- **SPI-Q04 (open, for Jason).** Should the center line get Bezier handles to
  bend it by hand? Today it is the Curve tool's own smooth curve through the
  points, without handles.
- **SPI-Q06 (open, for Jason).** With **Wind By** on Spacing (Jason,
  2027-01-01) the radius runs straight from ring to ring, because Easing is
  off. Is that what a tapered coil should do?
- **SPI-Q07 (open, for Jason).** With **Flat** on, Spacing is still measured
  along the center line, not between the flat coils. Should it be the gap
  between the flat coils instead?
- **SPI-Q05 (answered 2027-01-01, Jason).** How many turns does a click that
  goes on from the end give? As many as keep the coil spacing of the stretch
  before it.
