# Material bodies: swelling points

- **PHYS-Q64 (open).** How a swelling material behaves isn't in a spec.
  Operandi's own reading: a point's deformation stays against its size
  as made, the material law sees it against the size it has swollen to,
  and its stress acts over the swollen volume on the same mass. A new
  value is eased in over one frame from the size the last frame reached
  (`swollen`). Grains (sand, snow, soil) follow their own laws: they push
  apart and don't pull together. Liquids ignore it
  (`crates/operandi-physics/src/mpm_swell.rs`, 2026-12-24).
