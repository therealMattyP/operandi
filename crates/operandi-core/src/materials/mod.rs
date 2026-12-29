//! The `materials` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub mod blender_principled;
pub mod colour_math;
pub mod cycles_noise;
pub mod cycles_voronoi;
pub mod dispersion;
pub mod dot_field;
pub mod editor_color;
pub mod gradient;
pub mod material;
pub mod material_rename;
pub mod material_values;
pub mod process_occlusion;
pub mod shader_eval;
pub mod shader_func;
pub mod shader_instances;
pub mod shader_layer_menu;
pub mod shader_library;
pub mod shader_osl;
pub mod shader_tree;
pub mod shader_tree_query;
pub mod shader_wgsl;
pub mod shading;
pub mod texture_locator;
