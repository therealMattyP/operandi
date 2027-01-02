//! The `primitives` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub mod cone;
pub mod cone_editor;
pub(crate) mod cone_grid;
pub mod ellipsoid;
pub(crate) mod ellipsoid_editor;
pub(crate) mod new_item_primitive;
pub(crate) mod on_work_plane;
pub mod plane_item;
pub mod primitive;
pub mod primitive_common;
pub mod primitive_shapes;
pub(crate) mod primitive_target;
pub(crate) mod quad_ball;
pub(crate) mod rounded_cube;
pub(crate) mod shape_editor;
pub mod shape_falloff;
pub mod shapes;
pub(crate) mod signed_radius;
pub mod teapot;
pub mod tube_paths;
pub mod tube_profile;
pub mod unit_insert;
