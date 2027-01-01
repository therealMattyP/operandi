//! The `sculpting` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub(crate) mod multires_ui;
#[cfg(test)]
pub(crate) mod multires_ui_tests;
pub(crate) mod remesh_dialog;
pub(crate) mod sculpt_hud;
#[cfg(test)]
pub(crate) mod sculpt_hud_tests;
pub(crate) mod sculpt_ui;
#[cfg(test)]
pub(crate) mod sculpt_ui_tests;
