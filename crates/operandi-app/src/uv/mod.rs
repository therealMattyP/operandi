//! The `uv` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub(crate) mod planar_texture_ui;
pub(crate) mod uv_brush_drop;
pub(crate) mod uv_checker;
#[cfg(test)]
pub(crate) mod uv_checker_tests;
pub(crate) mod uv_checker_ui;
pub(crate) mod uv_dialogs;
#[cfg(test)]
pub(crate) mod uv_dialogs_tests;
pub(crate) mod uv_edit_ui;
#[cfg(test)]
pub(crate) mod uv_editing_tests;
pub(crate) mod uv_editor;
pub(crate) mod uv_ops_ui;
pub(crate) mod uv_tool_forms;
