//! The `slicing` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub mod add_loop_split;
pub mod axis_slice;
pub mod boolean;
pub(crate) mod boolean_pieces;
pub(crate) mod boolean_sides;
pub(crate) mod boolean_smoothing;
pub(crate) mod boolean_targets;
pub(crate) mod boolean_uvs;
pub mod box_cut;
pub mod dicer;
pub mod drill;
pub(crate) mod drill_front;
pub mod multi_slice;
pub mod path_slice;
pub mod point_loop;
pub(crate) mod polygon_slice_apply;
pub mod section_fill;
mod selected_cone_cut;
pub mod slice;
pub mod slice_solid;
pub(crate) mod support_edges;
