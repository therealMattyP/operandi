//! The `geometry` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub(crate) mod bad_edges;
pub mod component_modes;
pub(crate) mod face_reason;
pub mod fxhash;
pub mod heat_geodesic;
pub mod kit_raycast;
pub mod mesh;
pub mod mesh_attributes;
pub mod mesh_carry;
pub mod mesh_pack;
pub mod mesh_report;
pub mod mesh_slot;
pub mod near_miss;
pub mod normal_rows;
pub mod packed_mesh;
pub mod polygon_kind;
pub mod polygon_maths;
pub mod quad_fill;
pub(crate) mod quad_fill_outline;
pub(crate) mod quad_fill_tile;
pub(crate) mod quad_fill_triangles;
pub mod shared;
pub(crate) mod slice_cut;
pub mod tag;
pub mod topology;
pub mod topology_cache;
