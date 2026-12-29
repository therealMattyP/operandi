## What's new

- A liquid can hold parts of different weight: a rule that sets a liquid particle's `density` (kg/m³) makes that part lighter or heavier than the rest, so oil rises through water and milk sinks in coffee, in one liquid. A particle's `viscosity` (Pa·s) makes its part thicker, so honey stays thick inside water.

## Build log

- Variable-density pressure solve (`operandi-physics` `flip_density.rs`, PHYS-Q66): per voxel the mean `density` of its particles (`flip_step_values.rs`), per face the liquid's density over the mean of the liquid voxels beside it, multiplied into the face weights and the pressure push (`flip_pressure.rs` `open_share`, `subtract_gradient`). Without a `density` value nothing changes (bit for bit). With one the pressure is solved on the processor. The viscous step weighs face masses by density and stress samples by viscosity (`flip_viscosity.rs` `ViscousGrid::scale`, from `CellMatter`); forces in newtons push a voxel at its own density; surface tension and floaters need nothing, as the pressure keeps the liquid's own density folded in. Tests: `flip_density_value_tests` (400 under 1000 kg/m³ turns over in 1.5 s; a dam marked 40 Pa·s runs like a 40 Pa·s liquid). Not hand-checked in the app.
