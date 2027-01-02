//! The `rigging` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub(crate) mod acs3_resolution_field;
pub(crate) mod acs3_rig_clay_ui;
pub(crate) mod acs3_space_field;
pub(crate) mod auto_rig_files_ui;
pub(crate) mod bind_dialog_ui;
pub(crate) mod bind_map_dialog_ui;
pub(crate) mod character_rig_ui;
#[cfg(test)]
mod compact_name_tests;
#[cfg(test)]
pub(crate) mod graph_edit_history_tests;
pub(crate) mod influence_dialog_ui;
mod material_add;
mod material_arrange;
pub(crate) mod material_canvas;
#[cfg(test)]
mod material_columns_tests;
mod material_group_panel;
mod material_groups;
mod material_inputs;
mod material_picture;
mod material_state;
mod material_values;
mod material_wires;
pub(crate) mod muscle_live_ui;
pub(crate) mod node_icons;
#[cfg(test)]
pub(crate) mod node_icons_tests;
pub(crate) mod node_port_menu;
pub(crate) mod pose_tool_ui;
pub(crate) mod preset_canvas;
#[cfg(test)]
pub(crate) mod preset_canvas_tests;
mod preset_notes;
mod preset_values;
pub(crate) mod rig_node_props;
#[cfg(test)]
mod rig_node_props_tests;
#[cfg(test)]
pub(crate) mod rig_tab_tests;
#[cfg(test)]
pub(crate) mod rig_ui_tests;
pub(crate) mod rig_user_channels_ui;
pub(crate) mod schematic_add;
mod schematic_arrange;
#[cfg(test)]
pub(crate) mod schematic_arrange_tests;
pub(crate) mod schematic_bar_groups;
pub(crate) mod schematic_canvas;
#[cfg(test)]
pub(crate) mod schematic_canvas_tests;
pub(crate) mod schematic_channel_pick;
#[cfg(test)]
pub(crate) mod schematic_channel_pick_tests;
pub(crate) mod schematic_delete;
#[cfg(test)]
pub(crate) mod schematic_delete_tests;
pub(crate) mod schematic_display;
#[cfg(test)]
pub(crate) mod schematic_display_tests;
#[cfg(test)]
pub(crate) mod schematic_elbows_tests;
pub(crate) mod schematic_elbows_ui;
pub(crate) mod schematic_group_cuts;
pub(crate) mod schematic_group_drag;
pub(crate) mod schematic_group_level;
pub(crate) mod schematic_group_props;
pub(crate) mod schematic_group_wire;
pub(crate) mod schematic_groups;
#[cfg(test)]
pub(crate) mod schematic_groups_tests;
#[cfg(test)]
pub(crate) mod schematic_helpers_tests;
pub(crate) mod schematic_item_drop;
#[cfg(test)]
pub(crate) mod schematic_item_drop_tests;
#[cfg(test)]
pub(crate) mod schematic_kit_wire_tests;
#[cfg(test)]
pub(crate) mod schematic_lost_drag_tests;
pub(crate) mod schematic_menu_list;
pub(crate) mod schematic_menu_wire;
pub(crate) mod schematic_minimap;
#[cfg(test)]
pub(crate) mod schematic_minimap_tests;
pub(crate) mod schematic_ng_ports;
#[cfg(test)]
pub(crate) mod schematic_notes_tests;
pub(crate) mod schematic_notes_ui;
pub(crate) mod schematic_pin_ui;
#[cfg(test)]
pub(crate) mod schematic_pin_ui_tests;
#[cfg(test)]
pub(crate) mod schematic_port_hover_tests;
pub(crate) mod schematic_replace_wire;
#[cfg(test)]
pub(crate) mod schematic_replace_wire_tests;
pub(crate) mod schematic_select;
#[cfg(test)]
pub(crate) mod schematic_select_tests;
pub(crate) mod schematic_tool_aside;
pub(crate) mod schematic_ui;
#[cfg(test)]
pub(crate) mod schematic_unmap_tests;
#[cfg(test)]
pub(crate) mod schematic_values_tests;
pub(crate) mod schematic_values_ui;
pub(crate) mod schematic_wire_refusal;
#[cfg(test)]
mod schematic_wire_refusal_tests;
#[cfg(test)]
pub(crate) mod skeleton_tool_tests;
pub(crate) mod skeleton_tool_ui;
mod split_ports;
#[cfg(test)]
mod split_ports_tests;
mod stack_add;
mod stack_bar;
pub(crate) mod stack_canvas;
#[cfg(test)]
pub(crate) mod stack_canvas_tests;
mod stack_chain_add;
mod stack_columns;
#[cfg(test)]
mod stack_columns_tests;
mod stack_elbows;
#[cfg(test)]
mod stack_elbows_tests;
mod stack_end_port;
#[cfg(test)]
mod stack_end_port_tests;
mod stack_feed;
mod stack_frame_events;
mod stack_frame_flow;
mod stack_frame_push;
mod stack_frames;
#[cfg(test)]
mod stack_frames_tests;
mod stack_menu;
mod stack_ports;
#[cfg(test)]
mod stack_ports_tests;
mod stack_value_wires;
mod value_cells;
#[cfg(test)]
mod value_cells_tests;
