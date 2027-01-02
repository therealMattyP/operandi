//! The `uv` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub(crate) mod corner_uv;
pub mod planar_texture;
pub mod primitive_uv;
pub(crate) mod slip_uvs;
pub mod tangent_basis;
pub mod uv_atlas;
pub mod uv_box;
pub mod uv_charts;
pub(crate) mod uv_edge_loop;
pub mod uv_edit;
pub mod uv_errors;
pub mod uv_export;
pub mod uv_map_paste;
pub mod uv_maps;
pub mod uv_ops;
pub mod uv_peel;
pub mod uv_pipe;
pub mod uv_project;
pub mod uv_relax;
pub(crate) mod uv_run;
pub mod uv_seams;
pub mod uv_straighten;
pub mod uv_symmetry;
pub mod uv_tools;
pub mod uv_triangles;
