## What's new

- Your **Default Texture Map** name in Preferences now counts everywhere.
  **Project**, **Unwrap**, **Pack**, **Extrude**, **Edge Extend**,
  **Radial Sweep**, curves, new UV maps and the bake windows used to go back to
  "Texture".
- A new Mesh Stack step takes that name too when the mesh already has the map.
  Saved steps look the same on every computer, whatever name is set there.

## Build log

- #2831, repairs and replaces #2835. `user_defaults::texture_map()` is the one
  place the tools ask. `user_defaults::for_saved_steps` runs every Mesh Stack
  step with the factory name, so the preference never reaches a saved scene
  (PRIM-OP-Q03); #2835 let it into the Cone, Ellipsoid, UV Unwrap, UV Peel and
  UV Pack steps. A step gets the user's name only when it is added, saved in
  the step (`use_default_uv_map`). Extrude drops a remembered map the mesh
  doesn't have. Imports, presets and shapes made by steps stay "Texture".
  Tests: `tests/default_uv_map_name.rs`, `projection_uses_custom_texture_map`.
  Not hand-checked.
