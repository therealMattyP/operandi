//! The `deformers` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub mod bend;
pub mod bend_box;
mod bend_curve;
pub mod bend_rings;
pub mod deform;
pub mod deform_box;
pub mod deform_finish;
pub mod falloff;
pub mod falloff_curve;
pub mod falloff_noise_type;
pub mod falloff_path;
pub mod falloff_pattern;
pub mod falloff_random;
pub mod falloff_reach;
mod falloff_reset;
pub mod falloff_screen;
pub mod heat_weight;
pub mod laplacian_smooth;
pub mod poly_haul;
mod poly_haul_falloff;
pub mod poly_haul_modes;
pub(crate) mod poly_haul_pick;
mod radial_align_surface;
pub(crate) mod smooth_preserve;
pub(crate) mod smooth_step;
pub mod tweak;
pub mod tweak_maps;
