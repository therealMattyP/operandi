//! The `nodes` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub mod graph_add_list;
mod graph_components;
mod graph_keys;
pub mod graph_layer_check;
pub mod graph_layer_commands;
pub mod graph_layer_edit;
mod graph_layer_groups;
mod graph_layer_wires;
pub mod graph_model;
mod graph_types;
pub mod graph_view;
#[cfg(test)]
mod kept_readings_tests;
pub mod kit_links;
pub mod make_unique;
pub mod material_graph;
pub mod material_graph_query;
pub mod material_parts;
pub mod material_values;
pub mod mtlx_graph;
pub mod mtlx_graph_query;
mod new_graph;
pub mod node_graph;
pub mod node_graph_reader;
pub mod node_material;
pub mod node_view;
pub mod node_view_board;
pub mod node_view_commands;
pub mod node_view_settings;
pub mod value_nodes;
