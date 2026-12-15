//! The `nodes` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub(crate) mod graph_editor;
#[cfg(test)]
pub(crate) mod graph_editor_mouse_tests;
pub(crate) mod materialx_ui;
#[cfg(test)]
pub(crate) mod materialx_ui_tests;
pub(crate) mod node_board_canvas;
#[cfg(test)]
pub(crate) mod node_board_canvas_tests;
pub(crate) mod node_edit_ui;
#[cfg(test)]
pub(crate) mod node_edit_ui_tests;
pub(crate) mod node_graph_canvas;
#[cfg(test)]
pub(crate) mod node_graph_canvas_tests;
pub(crate) mod node_material_ui;
#[cfg(test)]
pub(crate) mod node_material_ui_tests;
#[cfg(test)]
pub(crate) mod node_view_close_tests;
pub(crate) mod node_view_open;
#[cfg(test)]
pub(crate) mod node_view_open_tests;
#[cfg(test)]
pub(crate) mod node_view_panel_tests;
pub(crate) mod schematic_editor;
#[cfg(test)]
pub(crate) mod schematic_editor_tests;
pub(crate) mod schematic_instances;
pub(crate) mod schematic_missing_level;
#[cfg(test)]
pub(crate) mod schematic_missing_level_tests;
pub(crate) mod schematic_path;
#[cfg(test)]
pub(crate) mod schematic_path_tests;
#[cfg(test)]
pub(crate) mod shader_layer_menu_tests;
