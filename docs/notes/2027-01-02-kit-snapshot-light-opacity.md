## What's new

- Renderer **kits** get a light's real brightness: `operandi.scene.snapshot`
  now counts its light material's **Opacity** and **Enable**, as Operandi's
  own renders do. Such lights look dimmer in kits that read it.

## Build log

- #3239 (Jason's decision, 2027-01-02): `intensity` in
  `command_registry/scene_snapshot.rs` `lights` is scaled by
  `material_factor`, in the full and the `transforms:true` answer, so it
  equals ORS's. Tests: `a_light_materials_opacity_and_enable_dim_its_intensity`,
  and `the_kit_snapshot_and_ors_describe_every_light_alike` now compares the
  two numbers directly (it expected the light material left out before).
