//! The `edges` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

#[cfg(test)]
pub(crate) mod boolean_seam_tests;
pub(crate) mod bridge_panel;
#[cfg(test)]
pub(crate) mod edge_loop_delete_tests;
pub(crate) mod edge_panel;
pub(crate) mod edge_subdivide_ui;
#[cfg(test)]
mod edge_subdivide_ui_tests;
#[cfg(test)]
pub(crate) mod edge_tab_tests;
#[cfg(test)]
mod edge_weight_display_tests;
#[cfg(test)]
mod edge_weight_shift_w_tests;
pub(crate) mod edges_to_curves_ui;
#[cfg(test)]
mod offset_cut_tests;
pub(crate) mod quads_ui;
pub(crate) mod vertex_panel;
#[cfg(test)]
pub(crate) mod vertex_panel_tests;
