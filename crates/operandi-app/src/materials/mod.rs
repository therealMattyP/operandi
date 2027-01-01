//! The `materials` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub(crate) mod display_shading;
pub(crate) mod editor_color_ui;
pub(crate) mod gradient_ui;
pub(crate) mod image_sequence_ui;
pub(crate) mod images_panel;
#[cfg(test)]
pub(crate) mod images_panel_tests;
#[cfg(test)]
mod kit_shading_tests;
pub(crate) mod layer_tags_ui;
#[cfg(test)]
pub(crate) mod material_editing_tests;
pub(crate) mod material_layout;
pub(crate) mod material_rename_dialog;
#[cfg(test)]
pub(crate) mod multi_layer_edit_tests;
pub(crate) mod polygon_material_dialog;
#[cfg(test)]
pub(crate) mod polygon_material_tests;
pub(crate) mod shader_tree_frame;
#[cfg(test)]
pub(crate) mod shader_tree_speed_tests;
pub(crate) mod shading_panel;
#[cfg(test)]
pub(crate) mod shading_panel_tests;
