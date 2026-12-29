//! The `topology_tools` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

#[cfg(test)]
pub(crate) mod smooth_brush_tests;
pub(crate) mod topology_mode;
#[cfg(test)]
pub(crate) mod topology_mode_tests;
pub(crate) mod topology_pen_ui;
#[cfg(test)]
pub(crate) mod topology_pen_ui_tests;
pub(crate) mod topology_tab;
pub(crate) mod topology_tools_ui;
#[cfg(test)]
pub(crate) mod topology_tools_ui_tests;
