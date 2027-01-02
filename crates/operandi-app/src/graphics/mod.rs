//! The `graphics` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

#[cfg(test)]
pub(crate) mod advanced_view_tests;
pub(crate) mod arc_handles;
#[cfg(test)]
pub(crate) mod arc_handles_tests;
pub(crate) mod backdrop_gpu;
pub(crate) mod budget_depth;
pub(crate) mod budget_visibility;
pub(crate) mod build_behind;
pub(crate) mod checker_picture;
#[cfg(test)]
pub(crate) mod close_zoom_grid_tests;
#[cfg(test)]
pub(crate) mod close_zoom_shading_tests;
#[cfg(test)]
pub(crate) mod copy_material_tests;
#[cfg(test)]
pub(crate) mod drag_patch_tests;
pub(crate) mod draw_calls;
#[cfg(test)]
pub(crate) mod draw_depth_tests;
#[cfg(test)]
pub(crate) mod drawing_equivalence_tests;
pub(crate) mod environment_gpu;
#[cfg(test)]
pub(crate) mod falloff_frames_tests;
pub(crate) mod fill_cone;
pub(crate) mod fill_index;
#[cfg(test)]
pub(crate) mod fill_lean_tests;
pub(crate) mod fill_slim;
#[cfg(test)]
pub(crate) mod fill_slim_tests;
pub(crate) mod frame_key;
#[cfg(test)]
pub(crate) mod frame_reuse_tests;
pub(crate) mod frame_stats;
pub(crate) mod free_memory;
#[cfg(test)]
pub(crate) mod gl_count_tests;
pub(crate) mod gpu;
pub(crate) mod gpu_arena;
pub(crate) mod gpu_backend;
pub(crate) mod gpu_chunks;
pub(crate) mod gpu_memory;
pub(crate) mod gpu_requirements;
pub(crate) mod gpu_reset;
pub(crate) mod gpu_scene;
pub(crate) mod grid;
#[cfg(test)]
pub(crate) mod grid_depth_tests;
#[cfg(test)]
pub(crate) mod heavy_mesh_frames_tests;
pub(crate) mod instance_draw;
#[cfg(test)]
pub(crate) mod instance_draw_tests;
#[cfg(test)]
pub(crate) mod instancer_frames_tests;
pub(crate) mod item_kinds_gpu;
pub(crate) mod item_outline_gpu;
pub(crate) mod kit_raymarch_gpu;
pub(crate) mod leave_now;
#[cfg(test)]
pub(crate) mod list_release_tests;
#[cfg(test)]
pub(crate) mod many_pictures_tests;
pub(crate) mod matcap;
pub(crate) mod matcap_render;
pub(crate) mod material_gpu;
#[cfg(test)]
pub(crate) mod material_gpu_tests;
pub(crate) mod memory_readout;
pub(crate) mod morph_cage_gpu;
#[cfg(test)]
pub(crate) mod moving_patches_tests;
pub(crate) mod onion_gpu;
pub(crate) mod outline;
#[cfg(test)]
mod packed_dots_tests;
#[cfg(test)]
pub(crate) mod particle_draw_tests;
pub(crate) mod particle_gpu;
pub(crate) mod picture_stacks;
pub(crate) mod process_memory;
pub(crate) mod reuse_light;
#[cfg(test)]
pub(crate) mod reuse_light_tests;
#[cfg(test)]
mod selection_dots_tests;
pub(crate) mod session_draw;
#[cfg(test)]
pub(crate) mod session_draw_tests;
pub(crate) mod session_handles;
#[cfg(test)]
pub(crate) mod session_handles_tests;
#[cfg(test)]
pub(crate) mod shared_geometry_tests;
#[cfg(test)]
pub(crate) mod small_patches_tests;
pub(crate) mod splat_cache;
#[cfg(test)]
pub(crate) mod splat_draw_tests;
pub(crate) mod splat_gpu;
#[cfg(test)]
pub(crate) mod static_mesh_view_tests;
pub(crate) mod storm_gpu;
pub(crate) mod subd_gpu;
#[cfg(test)]
pub(crate) mod subd_gpu_tests;
pub(crate) mod viewport_ies;
#[cfg(test)]
pub(crate) mod viewport_ies_tests;
pub(crate) mod viewport_lighting;
pub(crate) mod viewport_shadows;
pub(crate) mod volume_cache;
pub(crate) mod volume_deform_cache;
#[cfg(test)]
pub(crate) mod volume_draw_tests;
pub(crate) mod volume_gpu;
pub(crate) mod volume_light;
pub(crate) mod volume_scene_grid;
pub(crate) mod volume_scene_lights;
#[cfg(test)]
mod volume_scene_lights_tests;
pub(crate) mod wire_crowd;
#[cfg(test)]
pub(crate) mod wire_fade_tests;
#[cfg(test)]
mod wire_marks_tests;
pub(crate) mod wire_pull;
