//! The `commands` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub(crate) mod center_pivot_commands;
#[cfg(test)]
pub(crate) mod center_pivot_toolbox_tests;
pub(crate) mod command;
#[cfg(test)]
pub(crate) mod command_contract_tests;
pub(crate) mod command_handlers;
pub(crate) mod command_history;
#[cfg(test)]
pub(crate) mod command_history_tests;
pub(crate) mod command_history_ui;
#[cfg(test)]
pub(crate) mod command_line_tests;
#[cfg(test)]
pub(crate) mod command_names_tests;
#[cfg(test)]
pub(crate) mod command_registry_gaps;
#[cfg(test)]
pub(crate) mod command_registry_tests;
pub(crate) mod default_key_commands;
#[cfg(test)]
pub(crate) mod doors_tests;
pub(crate) mod falloff_reset_command;
#[cfg(test)]
pub(crate) mod field_sweep_tests;
#[cfg(test)]
pub(crate) mod guide_commands_tests;
#[cfg(test)]
pub(crate) mod guide_menus_tests;
#[cfg(test)]
pub(crate) mod guide_python_tests;
#[cfg(test)]
pub(crate) mod guide_shortcuts_tests;
#[cfg(test)]
pub(crate) mod hidden_opens_probe_tests;
pub(crate) mod i2_route;
pub(crate) mod identity_audit;
pub(crate) mod instance_commands;
#[cfg(test)]
pub(crate) mod items_toolbox_tests;
pub(crate) mod macro_panel;
pub(crate) mod macro_recorder;
pub(crate) mod macro_run;
#[cfg(test)]
mod macro_run_tests;
pub(crate) mod macro_selection;
#[cfg(test)]
pub(crate) mod macro_selection_tests;
pub(crate) mod macro_store;
pub(crate) mod macro_ui;
#[cfg(test)]
pub(crate) mod materials_toolbox_tests;
pub(crate) mod mcp;
pub(crate) mod mcp_capture_frame;
mod mcp_help;
#[cfg(test)]
mod mcp_help_tests;
pub(crate) mod mcp_pointer;
#[cfg(test)]
pub(crate) mod mcp_pointer_tests;
pub(crate) mod mcp_setup;
#[cfg(test)]
pub(crate) mod monkey_found_bugs_tests;
#[cfg(test)]
pub(crate) mod monkey_replay_tests;
#[cfg(test)]
pub(crate) mod monkey_tests;
pub(crate) mod new_item_primitives;
#[cfg(test)]
pub(crate) mod new_item_primitives_tests;
pub(crate) mod project_query;
pub(crate) mod python_ui;
#[cfg(test)]
pub(crate) mod python_ui_tests;
#[cfg(feature = "qa")]
pub(crate) mod qa;
#[cfg(test)]
mod refusal_tests;
pub(crate) mod script_ask;
#[cfg(all(test, feature = "python"))]
mod script_ask_tests;
#[cfg(test)]
pub(crate) mod selection_with_tool_tests;
pub(crate) mod smoothing_group_commands;
pub(crate) mod transform_axes_commands;
#[cfg(test)]
pub(crate) mod ui_inventory;
pub(crate) mod undo_dropped_notice;
#[cfg(test)]
pub(crate) mod uv_with_tool_tests;
pub(crate) mod view_camera;
pub(crate) mod window_query;
#[cfg(test)]
mod window_query_tests;
mod window_state;
#[cfg(test)]
mod window_state_tests;
#[cfg(test)]
pub(crate) mod wiring_sweep_tests;
pub(crate) mod work_plane_commands;
pub(crate) mod wormandi;
