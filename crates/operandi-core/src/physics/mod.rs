//! The `physics` area (docs/CODEMAP.md): rigid-body physics in the scene
//! (physics handoff spec, core side). The scene data and the commands are
//! always built; the adapter to the `operandi-physics` crate, the
//! simulation runtime and baking need the `physics` feature
//! (`physics_disabled.rs` stands in without it).

#[cfg(feature = "physics")]
pub mod physics_adapter;
#[cfg(feature = "physics")]
pub mod physics_bake;
pub mod physics_body_channels;
pub mod physics_bond_strength;
pub mod physics_channels;
pub mod physics_cloth;
#[cfg(feature = "physics")]
pub mod physics_cloth_adapter;
pub mod physics_cloth_commands;
pub mod physics_commands;
pub mod physics_constraint_commands;
pub mod physics_constraints;
pub mod physics_continua;
#[cfg(feature = "physics")]
pub mod physics_continua_adapter;
pub mod physics_continua_commands;
pub mod physics_continua_presets;
pub mod physics_emitter_channels;
#[cfg(feature = "physics")]
pub mod physics_force_adapter;
pub mod physics_force_commands;
pub mod physics_forces;
pub mod physics_items;
#[cfg(feature = "physics")]
pub mod physics_particle_adapter;
pub mod physics_particle_commands;
pub mod physics_particles;
#[cfg(feature = "physics")]
pub mod physics_replica_adapter;
pub mod physics_replicas;
#[cfg(feature = "physics")]
pub mod physics_runtime;
#[cfg(not(feature = "physics"))]
#[path = "physics_disabled.rs"]
pub mod physics_runtime;
pub mod physics_shatter;
pub mod physics_shatter_crumbs;
pub mod physics_shatter_hit;
pub mod physics_shatter_levels;
pub mod physics_shatter_look;
pub mod physics_shatter_presets;
pub mod physics_simulated_now;
pub mod physics_smoke;
#[cfg(feature = "physics")]
pub mod physics_smoke_adapter;
pub mod physics_smoke_commands;
#[cfg(feature = "physics")]
pub mod physics_smoke_output;
pub mod physics_solver_uses;
pub mod physics_surface;
pub mod physics_surface_cache;
pub mod physics_surface_commands;
pub mod physics_surface_mesh;
pub(crate) mod physics_surface_nets;
