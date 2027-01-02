//! The `selections` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub mod borrowed_selection;
pub mod click_select;
pub mod element_state;
pub(crate) mod grow_pattern;
pub mod instance_select;
pub mod mesh_picks;
pub(crate) mod mode_button;
pub(crate) mod mode_eligibility;
#[cfg(test)]
mod mode_undo_tests;
pub mod multi_active;
pub mod non_adjacent_selection;
pub mod non_adjacent_vertices;
pub(crate) mod select_between_click;
pub mod select_conditional;
pub mod select_element;
pub mod select_tools;
pub mod selection;
pub(crate) mod selection_continuation;
pub mod selection_inference;
pub(crate) mod selection_loop_extend;
pub(crate) mod selection_neighbour_loop;
pub(crate) mod selection_polygon_loop;
pub mod selection_sets;
pub(crate) mod selection_symmetry;
mod selection_walk;
pub mod shared_list;
pub mod shared_set;
pub mod tag_selection;
pub mod uv_copy_selection;
