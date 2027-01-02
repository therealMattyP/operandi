//! The `render` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub(crate) mod backdrop_ui;
pub(crate) mod background_ui;
pub(crate) mod camera_light_handles;
pub(crate) mod camera_light_ui;
pub(crate) mod camera_motion_ui;
pub(crate) mod camera_props_ui;
pub(crate) mod curve_render_ui;
pub(crate) mod cycles_view;
pub(crate) mod cycles_view_settings;
pub(crate) mod environment_preset_ui;
pub(crate) mod environment_ui;
pub(crate) mod exr_multilayer;
pub(crate) mod frame_size_link;
pub(crate) mod item_icons;
pub(crate) mod light_preview;
pub(crate) mod light_tier2_ui;
pub(crate) mod light_tier3_ui;
mod live_progress;
pub(crate) mod locator_shape_ui;
pub(crate) mod lpe_rows;
pub(crate) mod pass_group_tree_ui;
#[cfg(test)]
pub(crate) mod pass_group_tree_ui_tests;
pub(crate) mod pass_list_ui;
#[cfg(test)]
pub(crate) mod pass_list_ui_tests;
pub(crate) mod post_effects_ui;
#[cfg(all(test, unix, feature = "python"))]
mod preview_by_command_tests;
pub(crate) mod render_by_command;
#[cfg(all(test, feature = "python"))]
pub(crate) mod render_by_command_tests;
#[cfg(test)]
pub(crate) mod render_driven_tests;
pub(crate) mod render_finish;
pub(crate) mod render_item_cycles_ui;
pub(crate) mod render_item_fast_gi_ui;
pub(crate) mod render_item_geometry_ui;
pub(crate) mod render_item_gi_ui;
pub(crate) mod render_item_ui;
#[cfg(all(test, feature = "cycles", feature = "usd"))]
pub(crate) mod usd_render_tests;
// Pen-tablet input is read only on macOS; elsewhere the code is unused.
#[cfg(test)]
pub(crate) mod background_ui_tests;
pub(crate) mod bake_dialogs;
pub(crate) mod bake_items_form;
pub(crate) mod bake_items_panel;
#[cfg(test)]
pub(crate) mod bake_items_panel_tests;
#[cfg(test)]
pub(crate) mod camera_props_tests;
#[cfg(test)]
pub(crate) mod environment_image_tests;
#[cfg(test)]
pub(crate) mod environment_preset_tests;
#[cfg(test)]
pub(crate) mod environment_ui_tests;
#[cfg(test)]
pub(crate) mod light_field_tests;
#[cfg(test)]
pub(crate) mod light_preview_tests;
#[cfg(test)]
pub(crate) mod light_properties_tests;
#[cfg(test)]
pub(crate) mod light_view_tests;
#[cfg(test)]
pub(crate) mod locator_shape_ui_tests;
#[cfg(test)]
pub(crate) mod perspective_camera_key_tests;
#[cfg(test)]
pub(crate) mod picture_capture_tests;
#[cfg(test)]
pub(crate) mod post_effects_ui_tests;
pub(crate) mod preview;
pub(crate) mod preview_kit;
#[cfg(test)]
pub(crate) mod preview_kit_tests;
mod preview_navigation;
#[cfg(test)]
mod preview_navigation_tests;
pub(crate) mod preview_ui;
pub(crate) mod render_bake_items;
#[cfg(test)]
pub(crate) mod render_bake_items_tests;
#[cfg(test)]
mod render_camera_channel_tests;
#[cfg(test)]
pub(crate) mod render_camera_highlight_tests;
pub(crate) mod render_item_command;
#[cfg(test)]
pub(crate) mod render_item_command_tests;
#[cfg(test)]
pub(crate) mod render_item_ui_tests;
#[cfg(test)]
pub(crate) mod render_kit_tests;
pub(crate) mod render_motion;
#[cfg(test)]
pub(crate) mod render_outputs_save_tests;
pub(crate) mod render_passes_ui;
#[cfg(test)]
pub(crate) mod render_passes_ui_tests;
pub(crate) mod render_rows;
#[cfg(test)]
pub(crate) mod render_rows_tests;
pub(crate) mod render_selected;
#[cfg(test)]
pub(crate) mod render_selected_tests;
pub(crate) mod render_texture_bakes;
#[cfg(test)]
pub(crate) mod render_texture_bakes_tests;
pub(crate) mod render_ui;
pub(crate) mod renderer_settings_ui;
#[cfg(test)]
pub(crate) mod renderer_settings_ui_tests;
pub(crate) mod shots_ui;
#[cfg(test)]
pub(crate) mod smoke_render_tests;
#[cfg(all(test, unix, feature = "python"))]
mod storm_by_command_tests;
pub(crate) mod storm_pose;
pub(crate) mod storm_view;
#[cfg(test)]
pub(crate) mod storm_view_tests;
#[cfg(test)]
pub(crate) mod viewport_transparency_capture_tests;
