//! The `slicing` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub mod add_loop_split;
pub mod axis_slice;
pub mod boolean;
pub mod dicer;
pub mod drill;
pub mod multi_slice;
pub mod path_slice;
pub(crate) mod polygon_slice_apply;
pub mod slice;
pub(crate) mod support_edges;
