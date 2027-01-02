//! The `curve_tools` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub mod contour;
pub mod curve_boolean;
pub mod curve_boolean_open;
pub mod curve_commands;
pub mod curve_convert;
pub mod curve_edge_pieces;
pub mod curve_edit;
pub mod curve_fit;
pub mod curve_ops;
pub mod curve_pieces;
pub(crate) mod curve_point_delete;
pub mod curve_tool_samples;
pub mod curve_tubes;
pub(crate) mod curve_walk;
pub mod curves;
pub mod edges_to_curves;
pub mod outward;
pub mod patch;
pub mod patch_live;
pub mod path_tools;
pub mod pen;
pub mod pen_interactive;
pub(crate) mod pen_merge;
pub(crate) mod pen_uvs;
pub mod ring_shape;
pub mod sketch;
pub mod sketch_extrude;
pub mod solid_sketch_editor;
pub mod solid_sketch_store;
pub mod solid_sketch_symmetry;
pub mod spiral;
pub mod spiral_shape;
pub mod text;
pub(crate) mod text_outlines;
pub(crate) mod text_quads;
pub mod topology_pen;
