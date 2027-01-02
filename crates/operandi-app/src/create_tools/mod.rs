//! The `create_tools` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

#[cfg(test)]
pub(crate) mod cone_numeric_repeat_history_tests;
pub(crate) mod cone_panel;
#[cfg(test)]
pub(crate) mod contour_tests;
pub(crate) mod contour_ui;
pub(crate) mod curve_hands_on;
pub(crate) mod curve_tab;
#[cfg(test)]
pub(crate) mod curves_on_work_plane_tests;
#[cfg(test)]
pub(crate) mod draw_point_mode_tests;
pub(crate) mod draw_tools;
#[cfg(test)]
pub(crate) mod draw_tools_tests;
pub(crate) mod ellipsoid_panel;
pub(crate) mod guides_ui;
#[cfg(test)]
pub(crate) mod leftover_parity_options_tests;
pub(crate) mod patch_curves;
#[cfg(test)]
pub(crate) mod patch_curves_tests;
#[cfg(test)]
pub(crate) mod patch_safety_tests;
#[cfg(test)]
pub(crate) mod pen_interactive_tests;
pub(crate) mod pen_interactive_ui;
#[cfg(test)]
pub(crate) mod pen_ui_tests;
#[cfg(test)]
pub(crate) mod plane_teapot_tests;
#[cfg(test)]
pub(crate) mod primitive_apply_tests;
#[cfg(test)]
pub(crate) mod primitive_depth_drag_tests;
#[cfg(test)]
pub(crate) mod primitive_falloff_tests;
pub(crate) mod primitive_input;
#[cfg(test)]
pub(crate) mod primitive_modifier_tests;
pub(crate) mod primitive_panel;
#[cfg(test)]
pub(crate) mod primitive_parity_options_tests;
#[cfg(test)]
pub(crate) mod primitive_ui_tests;
pub(crate) mod radius_feedback;
#[cfg(test)]
pub(crate) mod radius_feedback_tests;
pub(crate) mod shape_panel;
pub(crate) mod shape_plane;
#[cfg(test)]
pub(crate) mod shape_plane_tests;
pub(crate) mod solid_sketch_ui;
#[cfg(test)]
pub(crate) mod solid_sketch_ui_tests;
pub(crate) mod spiral_drag;
pub(crate) mod spiral_step_panel;
pub(crate) mod spiral_tool;
#[cfg(test)]
mod spiral_tool_tests;
pub(crate) mod work_plane_tool;
#[cfg(test)]
pub(crate) mod work_plane_tool_tests;
