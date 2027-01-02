## What's new

- **Cylinder lights** and closed **Mesh lights** light a scene as strongly
  as their **Radiance** says. They were twice as bright in Cycles renders,
  so scenes that use them render darker now. Double the **Radiance** to get
  the old look back. Flat mesh lights don't change.

## Build log

- A light's closed shape glows on its outside only (#3247, branch
  cylinder-light-brightness). Its near wall casts no shadow, so the far
  wall's glowing inside lit the scene a second time. `operandi-cycles`
  `light_glow.rs` decides the side from the triangles: closed and wound
  alike = outside, anything else = both, as before. One open piece in a
  mesh light leaves the whole mesh glowing on both sides. `cylinder_tube`
  keeps its outside out under a negative scale. Closed mesh lights were the
  maintainer's call (2027-01-02). Tests: `cylinder_light_tests.rs`,
  `light_glow.rs`. No Cycles interface change.
