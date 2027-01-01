//! Operandi's physics (stage 0: rigid bodies on Rapier).
//!
//! This crate knows nothing of Operandi's scene. Core turns the scene into
//! a plain-data [`SimSetup`], hands it over to a [`Simulation`], and turns
//! the answers ([`FrameState`], [`DebugDraw`], [`CacheStatus`]) back into
//! poses and overlays. See README.md for the calls and the stage plan.
//!
//! All names are provisional until the Dynamics behaviour spec lands.

mod abort;
mod avbd_contacts;
mod avbd_joints;
mod avbd_math;
mod avbd_restitution;
mod avbd_solver;
mod avbd_substeps;
pub mod bake;
mod body_rules;
mod cache;
mod carry;
pub mod clock;
mod cloth;
mod cloth_attach;
#[cfg(test)]
mod cloth_attach_tests;
mod cloth_drive;
pub mod cloth_extension;
#[cfg(test)]
mod cloth_extension_tests;
#[cfg(feature = "gpu")]
mod cloth_gpu;
#[cfg(feature = "gpu")]
mod cloth_gpu_shapes;
mod cloth_hold;
mod cloth_liquid;
mod cloth_rod;
mod cloth_self;
#[cfg(test)]
mod cloth_strand_tests;
mod cloth_strands;
mod cloth_surface;
mod cloth_tear;
mod cloth_vbd;
mod cloth_world;
mod collider_mesh;
mod constraint;
pub mod constraint_drive;
mod debug_draw;
mod error;
mod events;
pub mod expr;
pub mod fit;
mod flip;
mod flip_apic;
mod flip_band;
mod flip_cloth;
mod flip_curvature;
mod flip_density;
#[cfg(feature = "gpu")]
mod flip_gpu;
mod flip_gpu_pressure;
mod flip_grid;
mod flip_interface;
mod flip_islands;
mod flip_level;
mod flip_matter;
mod flip_packed;
mod flip_pressure;
mod flip_reseed;
mod flip_seed;
mod flip_sheet;
mod flip_sleep;
mod flip_solid_cache;
mod flip_source;
mod flip_step_values;
mod flip_take;
mod flip_thin;
mod flip_values;
mod flip_viscosity;
mod flip_world;
pub mod foam_field;
mod forces;
mod hits;
pub mod hooks;
pub mod joint_axes;
pub mod joint_couple;
#[cfg(test)]
mod kit_world_tests;
mod liquid_field;
mod mpm;
mod mpm_axes;
mod mpm_fill;
#[cfg(feature = "gpu")]
mod mpm_gpu;
mod mpm_material;
mod mpm_melt;
mod mpm_pb;
mod mpm_swell;
mod mpm_world;
pub mod ocean;
pub mod opsim;
mod opsim_read;
mod particle_cohesion;
#[cfg(feature = "gpu")]
mod particle_gpu;
mod particle_world;
mod particles;
mod rapier_bond_stress;
mod rapier_bonds;
mod rapier_joints;
mod rapier_sleep;
mod rapier_solver;
pub mod reshape;
mod rest;
mod results;
pub mod rule_fields;
pub mod rules;
pub mod runner;
mod setup;
mod shallow;
mod shallow_bed;
mod shallow_bodies;
mod shallow_grid;
mod shallow_item;
mod shallow_mesh;
#[cfg(test)]
mod shallow_sim_tests;
pub mod shallow_solver;
#[cfg(test)]
mod shallow_tests;
mod shallow_world;
mod shape_cache;
mod simulation;
mod smoke;
mod smoke_advect;
mod smoke_flame_speed;
mod smoke_frame_tiles;
mod smoke_free_air;
#[cfg(feature = "gpu")]
mod smoke_gpu;
#[cfg(feature = "gpu")]
mod smoke_gpu_pressure;
mod smoke_islands;
mod smoke_live;
mod smoke_matter;
mod smoke_multigrid;
mod smoke_pressure;
mod smoke_window;
mod smoke_world;
mod solid;
mod solid_extension;
mod solid_fill;
mod solid_float;
mod solid_tets;
pub mod solver;
pub(crate) mod solver_registry;
pub mod solver_world;
#[cfg(test)]
mod solver_world_tests;
mod spill;
mod stepper;
mod stepper_slices;
mod strand_guides;
mod strand_run;
mod strand_volume;
pub mod strands;
#[cfg(any(test, feature = "test-worlds"))]
pub mod test_worlds;
mod usd_samples;
pub mod values;
pub mod water_float;
mod water_float_world;
pub mod water_particles;
pub mod water_surface;
pub mod water_wake;
mod whitewater;
mod whitewater_field;
mod whitewater_world;

#[cfg(test)]
mod ocean_tests;
#[cfg(test)]
mod water_float_tests;
#[cfg(test)]
mod water_particles_tests;
#[cfg(test)]
mod water_wake_tests;

pub use cache::{CacheMemory, DEFAULT_CACHE_BUDGET};
pub use cloth::{ClothAttachment, ClothDesc, ClothFrame, ClothId, ClothSolver, DEFAULT_VBD_PASSES};
pub use cloth_surface::SurfaceTrack;
pub use constraint::{
    ConstraintDesc, ConstraintId, ConstraintKind, ConstraintTrack, Motor, touching_pairs,
};
pub use error::{PhysicsError, Result};
pub use events::{SimEvent, events_between};
pub use flip::{
    FlipDesc, FlipEmitter, FlipEmitterShape, FlipFill, FlipFrame, FlipId, FlipShape, FlipSource,
    FlipTake, FlipTransfer, InteriorCell, MAX_FLIP_PARTICLES, MAX_FLIP_SUBSTEPS,
    MAX_FLIP_VISCOSITY, MAX_FLIP_VOXELS, MAX_LIQUID_DENSITY, MAX_NARROW_BAND, MIN_LIQUID_DENSITY,
    WATER_DENSITY,
};
pub use forces::{
    FalloffCurve, FalloffRegion, ForceDesc, ForceFalloff, ForceId, ForceKind, ForceSurface,
    ForceTrack, GoalDesc,
};
pub use joint_axes::{AxisDrive, AxisMode, JointAxes, JointAxis};
pub use joint_couple::{Follow, validate_follows};
pub use mpm::{
    DEFAULT_PB_ITERATIONS, MAX_MPM_GRID_NODES, MAX_MPM_POINTS, MAX_PB_ITERATIONS, MpmDesc,
    MpmFrame, MpmId, MpmMaterial, MpmSolver, MpmSource,
};
pub use mpm_melt::MpmMelting;
pub use particles::{
    EmitterDesc, EmitterId, EmitterSource, ParticleFrame, ParticleSystemDesc, ParticleSystemId,
};
pub use rest::{MAX_REST_LAYERS, RestLayers, rest_weight};
pub use results::{
    BodyState, CacheStatus, Contact, DebugArrow, DebugDraw, DebugDrawOptions, DebugKind, DebugLine,
    DebugPoint, FrameState, FrameStatus, Outcome, Progress,
};
pub use setup::{
    BodyDesc, BodyId, BodyKind, ColliderDesc, ColliderShape, CollisionGroup, Compute, FrameRate,
    IDENTITY_QUAT, KinematicTrack, MassSpec, Pose, Quat, SimSetup, SolverMethod, SolverSettings,
    Vec3, Velocity,
};
pub use shallow::{
    MAX_SHALLOW_CELLS, ShallowDesc, ShallowFill, ShallowFrame, ShallowId, ShallowSides,
    ShallowSource, WaterAt,
};
pub use shallow_item::ShallowSettings;
pub use shallow_mesh::WaterMesh;
pub use simulation::{FrameEnd, FrameView, Simulation};
pub use smoke::{
    BurnMode, FRAME_TILE, FRAME_TILE_VOXELS, FireSettings, MAX_DOMAIN_VOXELS,
    MAX_EXPANSION as MAX_SMOKE_EXPANSION, MAX_FLAME_LIFE, MAX_FLAME_SPEED,
    MAX_SUBSTEPS as MAX_SMOKE_SUBSTEPS, MAX_VOXELS, SmokeAdvection, SmokeChannel, SmokeDesc,
    SmokeFrame, SmokeFrom, SmokeId, SmokeShape, SmokeSource,
};
pub use solid::{
    DEFAULT_DENSITY as DEFAULT_SOLID_DENSITY, DEFAULT_POISSON,
    DEFAULT_STIFFNESS as DEFAULT_SOLID_STIFFNESS, MAX_POISSON, SolidDesc,
};
pub use stepper::{FrameStep, Stepped};
pub use strands::{StrandDesc, StrandVolume};
pub use whitewater::{
    BodyPush as WhitewaterBodyPush, DEPTH as WHITEWATER_DEPTH,
    DEPTH_REACH as WHITEWATER_DEPTH_REACH, KIND as WHITEWATER_KIND, MAX_WHITEWATER_PARTICLES,
    PARTICLE_MASS as WHITEWATER_PARTICLE_MASS, SCALE as WHITEWATER_SCALE, WhitewaterBodies,
    WhitewaterDesc, WhitewaterDomain, WhitewaterFrame, WhitewaterId, WhitewaterKind,
    WhitewaterPush, WhitewaterWorld, whitewater_step,
};

#[cfg(test)]
mod avbd_fast_tests;
#[cfg(test)]
mod avbd_tests;
#[cfg(test)]
mod body_damping_tests;
#[cfg(test)]
mod body_rules_tests;
#[cfg(test)]
mod bond_tests;
#[cfg(test)]
mod cache_tests;
#[cfg(test)]
mod ccd_tests;
#[cfg(test)]
mod clock_tests;
#[cfg(test)]
mod cloth_burn_tests;
#[cfg(test)]
mod cloth_cloth_heavy_tests;
#[cfg(test)]
mod cloth_cloth_tests;
#[cfg(test)]
mod cloth_contact_tests;
#[cfg(test)]
mod cloth_couple_tests;
#[cfg(test)]
mod cloth_curl_tests;
#[cfg(test)]
mod cloth_drive_tests;
#[cfg(all(test, feature = "gpu"))]
mod cloth_gpu_tests;
#[cfg(test)]
mod cloth_hold_tests;
#[cfg(test)]
mod cloth_liquid_tests;
#[cfg(test)]
mod cloth_rest_scale_tests;
#[cfg(test)]
mod cloth_rest_tests;
#[cfg(test)]
mod cloth_sand_tests;
#[cfg(test)]
mod cloth_self_tests;
#[cfg(test)]
mod cloth_tear_tests;
#[cfg(test)]
mod cloth_tests;
#[cfg(test)]
mod cloth_vbd_tests;
#[cfg(test)]
mod cloth_wind_tests;
#[cfg(test)]
mod constraint_drive_tests;
#[cfg(test)]
mod constraint_tests;
#[cfg(test)]
mod element_emit_tests;
#[cfg(test)]
mod expr_tests;
#[cfg(test)]
mod fire_air_tests;
#[cfg(test)]
mod fire_burn_tests;
#[cfg(test)]
mod fire_expansion_tests;
#[cfg(test)]
mod flame_life_tests;
#[cfg(test)]
mod flame_speed_tests;
#[cfg(test)]
mod flip_apic_tests;
#[cfg(test)]
mod flip_couple_tests;
#[cfg(test)]
mod flip_density_tests;
#[cfg(test)]
mod flip_density_value_tests;
#[cfg(test)]
mod flip_force_value_tests;
#[cfg(all(test, feature = "gpu"))]
mod flip_gpu_tests;
#[cfg(test)]
mod flip_interface_tests;
#[cfg(test)]
mod flip_island_tests;
#[cfg(test)]
mod flip_quality_tests;
#[cfg(test)]
mod flip_rest_tests;
#[cfg(test)]
mod flip_shallow_tests;
#[cfg(test)]
mod flip_sleep_tests;
#[cfg(test)]
mod flip_solid_cache_tests;
#[cfg(test)]
mod flip_source_tests;
#[cfg(test)]
mod flip_take_tests;
#[cfg(test)]
mod flip_tank_tests;
#[cfg(test)]
mod flip_tests;
#[cfg(test)]
mod flip_thin_tests;
#[cfg(test)]
mod flip_values_tests;
#[cfg(test)]
mod flip_viscosity_tests;
#[cfg(test)]
mod flow_force_tests;
#[cfg(test)]
mod force_value_tests;
#[cfg(test)]
mod forces_tests;
#[cfg(test)]
mod frame_step_tests;
#[cfg(test)]
mod hits_tests;
#[cfg(test)]
mod joint_axes_tests;
#[cfg(test)]
mod joint_couple_tests;
#[cfg(test)]
mod liquid_field_tests;
#[cfg(test)]
mod mesh_container_tests;
#[cfg(test)]
mod mesh_skin_tests;
#[cfg(test)]
mod mpm_contact_tests;
#[cfg(test)]
mod mpm_couple_tests;
#[cfg(all(test, feature = "gpu"))]
mod mpm_gpu_tests;
#[cfg(test)]
mod mpm_group_tests;
#[cfg(test)]
mod mpm_melt_tests;
#[cfg(test)]
mod mpm_pb_tests;
#[cfg(test)]
mod mpm_rest_tests;
#[cfg(test)]
mod mpm_swell_tests;
#[cfg(test)]
mod mpm_tests;
#[cfg(test)]
mod open_domain_tests;
#[cfg(test)]
mod opsim_stream_tests;
#[cfg(test)]
mod opsim_tests;
#[cfg(test)]
mod output_tests;
#[cfg(test)]
mod particle_cloth_tests;
#[cfg(test)]
mod particle_cohesion_tests;
#[cfg(test)]
mod particle_couple_tests;
#[cfg(test)]
mod particle_drag_tests;
#[cfg(all(test, feature = "gpu"))]
mod particle_gpu_tests;
#[cfg(test)]
mod particle_tests;
#[cfg(test)]
mod particle_wall_tests;
#[cfg(test)]
mod radius_cohesion_tests;
#[cfg(test)]
mod reshape_tests;
#[cfg(test)]
mod rope_tests;
#[cfg(test)]
mod rule_fields_tests;
#[cfg(test)]
mod rule_substep_tests;
#[cfg(test)]
mod rules_tests;
#[cfg(test)]
mod sand_water_tests;
#[cfg(test)]
mod scene_probes;
#[cfg(test)]
mod setup_tests;
#[cfg(test)]
mod simulation_tests;
#[cfg(test)]
mod smoke_amount_tests;
#[cfg(all(test, feature = "gpu"))]
mod smoke_gpu_tests;
#[cfg(test)]
mod smoke_island_tests;
#[cfg(test)]
mod smoke_live_tests;
#[cfg(test)]
mod smoke_matter_tests;
#[cfg(test)]
mod smoke_reflection_tests;
#[cfg(test)]
mod smoke_tests;
#[cfg(test)]
mod smoke_tile_tests;
#[cfg(test)]
mod solid_couple_tests;
#[cfg(test)]
mod solid_fill_tests;
#[cfg(test)]
mod solid_tests;
#[cfg(test)]
mod spacing_tests;
#[cfg(test)]
mod speed_probe;
#[cfg(test)]
mod stage1_tests;
#[cfg(test)]
mod start_contact_tests;
#[cfg(test)]
mod step_cap_tests;
#[cfg(test)]
mod strand_tests;
#[cfg(test)]
mod test_scenes;
#[cfg(test)]
mod track_tests;
#[cfg(test)]
mod values_tests;
#[cfg(test)]
mod whitewater_push_tests;
#[cfg(test)]
mod whitewater_rules_tests;
#[cfg(test)]
mod whitewater_sim_tests;
#[cfg(test)]
mod whitewater_tests;
#[cfg(test)]
mod whitewater_wall_tests;
