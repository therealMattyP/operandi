//! The `items` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub(crate) mod cable_sim_ui;
pub(crate) mod cage_ui;
pub(crate) mod create_utility;
#[cfg(test)]
pub(crate) mod create_utility_tests;
pub(crate) mod deformer_influence_ui;
pub(crate) mod duplicate_item_rows;
pub(crate) mod effector_ui;
#[cfg(test)]
pub(crate) mod effector_ui_tests;
pub(crate) mod generator_ui;
#[cfg(test)]
pub(crate) mod group_eye_tests;
pub(crate) mod groups_ui;
pub(crate) mod item_common_ui;
pub(crate) mod item_extras_ui;
#[cfg(test)]
pub(crate) mod item_list_header_tests;
pub(crate) mod item_list_ui;
pub(crate) mod item_transform_ui;
pub(crate) mod items_rows_cache;
pub(crate) mod items_tree;
pub(crate) mod kit_item_ui;
mod kit_package_ui;
#[cfg(test)]
pub(crate) mod label_offset_arrows_tests;
pub(crate) mod mesh_op_channel_rows;
#[cfg(test)]
pub(crate) mod mesh_op_channel_rows_tests;
#[cfg(test)]
pub(crate) mod mesh_stack_falloff_groups_tests;
pub(crate) mod mesh_stack_falloff_groups_ui;
#[cfg(test)]
pub(crate) mod mesh_stack_falloff_tests;
pub(crate) mod mesh_stack_falloff_ui;
#[cfg(test)]
pub(crate) mod mesh_stack_group_rows_tests;
pub(crate) mod mesh_stack_group_rows_ui;
#[cfg(test)]
pub(crate) mod mesh_stack_helpers_tests;
pub(crate) mod mesh_stack_helpers_ui;
pub(crate) mod mesh_stack_rename_ui;
#[cfg(test)]
pub(crate) mod mesh_stack_selection_groups_tests;
pub(crate) mod mesh_stack_selection_groups_ui;
#[cfg(test)]
pub(crate) mod mesh_stack_selection_tests;
pub(crate) mod mesh_stack_selection_ui;
#[cfg(test)]
pub(crate) mod mesh_stack_tests;
pub(crate) mod mesh_stack_ui;
#[cfg(test)]
pub(crate) mod mesh_stack_weight_map_falloff_tests;
pub(crate) mod mesh_stack_weight_map_falloff_ui;
pub(crate) mod meshblend_strip_pick;
#[cfg(test)]
pub(crate) mod meshblend_strip_pick_tests;
pub(crate) mod meshblend_strip_start;
pub(crate) mod meshblend_ui;
pub(crate) mod meshop_stash_ui;
pub(crate) mod physics_cloth_ui;
#[cfg(all(test, feature = "physics"))]
pub(crate) mod physics_cloth_ui_tests;
pub(crate) mod physics_constraint_ui;
#[cfg(all(test, feature = "physics"))]
pub(crate) mod physics_constraint_ui_tests;
pub(crate) mod physics_continua_ui;
#[cfg(all(test, feature = "physics"))]
pub(crate) mod physics_continua_ui_tests;
pub(crate) mod physics_force_ui;
pub(crate) mod physics_particle_ui;
#[cfg(all(test, feature = "physics"))]
pub(crate) mod physics_particle_ui_tests;
pub(crate) mod physics_smoke_ui;
#[cfg(all(test, feature = "physics"))]
pub(crate) mod physics_smoke_ui_tests;
pub(crate) mod physics_surface_prebuild;
pub(crate) mod physics_surface_ui;
#[cfg(all(test, feature = "physics"))]
pub(crate) mod physics_surface_ui_tests;
pub(crate) mod physics_ui;
#[cfg(all(test, feature = "physics"))]
pub(crate) mod physics_ui_tests;
pub(crate) mod push_apart_ui;
pub(crate) mod python_meshop_ui;
pub(crate) mod replica_rows;
#[cfg(test)]
pub(crate) mod replica_safety_tests;
pub(crate) mod replicator_ui;
#[cfg(test)]
pub(crate) mod rich_text_editor_tests;
pub(crate) mod rich_text_editor_ui;
#[cfg(test)]
pub(crate) mod scene_panel_tests;
pub(crate) mod splat_ui;
pub(crate) mod static_mesh_ui;
pub(crate) mod statistics_ui;
#[cfg(test)]
pub(crate) mod statistics_ui_tests;
pub(crate) mod transform_target;
#[cfg(test)]
pub(crate) mod transform_target_tests;
pub(crate) mod vertex_maps_ui;
#[cfg(test)]
pub(crate) mod vertex_maps_ui_tests;
pub(crate) mod vertex_normal_ui;
pub(crate) mod volume_ui;
