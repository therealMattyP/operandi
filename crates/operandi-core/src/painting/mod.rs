//! The `painting` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub mod mesh_paint;
pub mod paint;
pub mod paint_geometry_brush;
pub mod paint_inks;
pub mod paint_lasso;
pub mod paint_sculpt;
pub mod paint_starters;
pub mod paint_stroke;
pub mod paint_tips;
