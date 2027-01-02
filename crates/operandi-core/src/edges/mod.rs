//! The `edges` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub(crate) mod bad_edge_work;
pub mod bridge;
pub(crate) mod bridge_commands;
pub(crate) mod bridge_editor;
pub(crate) mod bridge_pairing;
pub(crate) mod bridge_runs;
pub mod chamfer;
pub mod diagonal_redirect;
pub mod edge_bevel;
mod edge_bevel_corner_surface;
mod edge_bevel_flat;
pub(crate) mod edge_bevel_folds;
mod edge_bevel_hold;
pub(crate) mod edge_bevel_junctions;
pub(crate) mod edge_bevel_shading;
pub(crate) mod edge_chamfer_mitering;
pub(crate) mod edge_chamfer_profile;
pub(crate) mod edge_chamfer_rim;
pub(crate) mod edge_chamfer_stop;
pub mod edge_commands;
pub mod edge_crease;
pub mod edge_extend;
pub mod edge_extrude;
pub mod edge_insert;
pub mod edge_relax;
pub(crate) mod edge_relax_chain;
pub(crate) mod edge_relax_loop;
pub(crate) mod edge_relax_propagate;
pub mod edge_slide;
pub(crate) mod edge_slide_duplicate;
pub mod edge_split;
pub(crate) mod edge_strip_side;
pub mod edge_zip;
pub(crate) mod fill_grid;
pub(crate) mod unbevel;
