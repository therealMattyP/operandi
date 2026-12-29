## What's new

- **Cone** and **Ellipsoid** work when you have changed the default texture
  map name in Preferences. They refused with "UV record map has no
  coordinate map".
- **Ellipsoid** opens again after you kept a flat one.

## Build log

- #2668. `append_geometry` (`primitives/primitive.rs`) gave the UV map the
  Default Texture Map name but left its record ids under "Texture"; only the
  Cone and the Ellipsoid have record ids. `arm_ellipsoid` refused a zero
  radius left by a flat base; it opens now, like the Cone. Tests:
  `cone_and_ellipsoid_take_a_texture_map_name_of_your_own`,
  `ellipsoid_opens_again_after_a_flat_one`. Not hand-checked.
