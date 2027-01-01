//! The `kits` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub(crate) mod kit_changes;
#[cfg(all(test, feature = "python"))]
pub(crate) mod kit_changes_tests;
pub(crate) mod kit_channel_row_ui;
pub(crate) mod kit_command_dialog;
#[cfg(all(test, feature = "python"))]
pub(crate) mod kit_command_dialog_tests;
pub(crate) mod kit_command_run;
#[cfg(test)]
pub(crate) mod kit_command_run_tests;
pub(crate) mod kit_command_state;
#[cfg(all(test, feature = "python"))]
pub(crate) mod kit_command_state_tests;
pub(crate) mod kit_commands;
#[cfg(test)]
pub(crate) mod kit_commands_tests;
#[cfg(test)]
pub(crate) mod kit_compat_tests;
pub(crate) mod kit_forms;
pub(crate) mod kit_get_ui;
#[cfg(test)]
pub(crate) mod kit_get_ui_tests;
pub(crate) mod kit_icons;
#[cfg(test)]
pub(crate) mod kit_interface_tests;
pub(crate) mod kit_item_draw;
pub(crate) mod kit_keys;
#[cfg(test)]
pub(crate) mod kit_layer_add_tests;
pub(crate) mod kit_library_preferences;
pub(crate) mod kit_manager;
#[cfg(test)]
pub(crate) mod kit_manager_tests;
pub(crate) mod kit_material_ui;
pub(crate) mod kit_panel_memory;
#[cfg(test)]
pub(crate) mod kit_panel_memory_tests;
pub(crate) mod kit_panel_window;
pub(crate) mod kit_picture;
#[cfg(test)]
pub(crate) mod kit_places_tests;
pub(crate) mod kit_property_ui;
#[cfg(test)]
pub(crate) mod kit_reference_tests;
#[cfg(test)]
pub(crate) mod kit_script_fixes_tests;
pub(crate) mod kit_setting_page;
#[cfg(test)]
pub(crate) mod kit_setting_page_tests;
pub(crate) mod kit_shared_frame;
pub(crate) mod kit_stack;
#[cfg(test)]
pub(crate) mod kit_stack_menu_tests;
pub(crate) mod kit_state_changes;
pub(crate) mod kit_tool_commands;
#[cfg(all(test, feature = "python"))]
pub(crate) mod kit_tutorial_tests;
pub(crate) mod kit_ui;
pub(crate) mod kit_updates;
pub(crate) mod kit_view;
pub(crate) mod kit_widget;
pub(crate) mod kit_worker;
