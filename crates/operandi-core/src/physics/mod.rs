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
#[cfg(feature = "physics")]
pub(crate) mod physics_build;
pub mod physics_channels;
pub mod physics_cloth;
#[cfg(feature = "physics")]
pub mod physics_cloth_adapter;
pub mod physics_cloth_channels;
pub mod physics_cloth_commands;
pub(crate) mod physics_cloth_copy;
pub mod physics_cloth_solid;
#[cfg(feature = "physics")]
pub(crate) mod physics_cloth_surface;
pub mod physics_commands;
pub mod physics_constraint_axes;
pub mod physics_constraint_axis_channels;
pub mod physics_constraint_channels;
pub mod physics_constraint_commands;
#[cfg(feature = "physics")]
pub mod physics_constraint_tracks;
#[cfg(all(test, feature = "physics"))]
mod physics_constraint_tracks_tests;
pub mod physics_constraints;
pub mod physics_continua;
#[cfg(feature = "physics")]
pub mod physics_continua_adapter;
pub mod physics_continua_commands;
pub mod physics_continua_melting;
pub mod physics_continua_presets;
pub mod physics_continuum_channels;
pub mod physics_emitter_channels;
pub mod physics_estimate;
#[cfg(feature = "physics")]
pub(crate) mod physics_event_scan;
#[cfg(feature = "physics")]
pub mod physics_force_adapter;
pub mod physics_force_commands;
pub mod physics_forces;
pub mod physics_items;
pub(crate) mod physics_links;
pub mod physics_motion;
#[cfg(feature = "physics")]
pub mod physics_ocean;
pub mod physics_pace;
#[cfg(feature = "physics")]
pub mod physics_particle_adapter;
pub mod physics_particle_commands;
pub mod physics_particles;
pub mod physics_particles_channels;
pub mod physics_point_values;
pub mod physics_points_commands;
#[cfg(feature = "physics")]
pub mod physics_replica_adapter;
#[cfg(feature = "physics")]
pub(crate) mod physics_replica_links;
pub mod physics_replicas;
#[cfg(feature = "physics")]
pub mod physics_reshape;
pub mod physics_rules;
#[cfg(feature = "physics")]
pub(crate) mod physics_rules_adapter;
#[cfg(feature = "physics")]
pub mod physics_runtime;
#[cfg(not(feature = "physics"))]
#[path = "physics_disabled.rs"]
pub mod physics_runtime;
#[cfg(feature = "physics")]
pub(crate) mod physics_save;
#[cfg(feature = "physics")]
pub(crate) mod physics_shallow;
#[cfg(all(test, feature = "physics"))]
mod physics_shallow_tests;
pub mod physics_shatter;
pub mod physics_shatter_crumbs;
pub mod physics_shatter_hit;
pub mod physics_shatter_levels;
pub mod physics_shatter_look;
pub mod physics_shatter_presets;
pub mod physics_shown;
pub mod physics_simulated_now;
pub mod physics_smoke;
#[cfg(feature = "physics")]
pub mod physics_smoke_adapter;
pub mod physics_smoke_channels;
pub mod physics_smoke_commands;
#[cfg(feature = "physics")]
pub mod physics_smoke_output;
pub mod physics_solver_uses;
pub mod physics_start_size;
pub mod physics_strands;
pub mod physics_surface;
pub mod physics_surface_cache;
pub mod physics_surface_channels;
pub mod physics_surface_commands;
pub(crate) mod physics_surface_kernels;
pub mod physics_surface_mesh;
pub(crate) mod physics_surface_motion;
pub(crate) mod physics_surface_near;
pub(crate) mod physics_surface_nets;
pub(crate) mod physics_surface_values;
pub mod physics_values;
#[cfg(feature = "physics")]
pub(crate) mod physics_water_adapter;
pub mod physics_whitewater;
#[cfg(feature = "physics")]
pub(crate) mod physics_whitewater_adapter;
pub mod physics_whitewater_commands;
pub mod physics_world;
#[cfg(feature = "physics")]
pub(crate) mod physics_world_adapter;
pub mod physics_world_commands;
pub mod physics_world_kinds;
#[cfg(feature = "physics")]
pub(crate) mod physics_world_shown;
#[cfg(all(test, feature = "physics"))]
mod physics_world_tests;
