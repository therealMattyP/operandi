//! The `presets` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub(crate) mod add_browser;
pub(crate) mod online_library;
#[cfg(test)]
pub(crate) mod online_library_tests;
pub(crate) mod online_library_ui;
pub(crate) mod preset_browser;
pub(crate) mod preset_browser_ui;
#[cfg(test)]
pub(crate) mod preset_drop_tests;
pub(crate) mod preset_thumbs;
pub(crate) mod preset_ui;
#[cfg(test)]
pub(crate) mod preset_ui_tests;
pub(crate) mod profile_browser;
pub(crate) mod profile_library;
pub(crate) mod project_presets;
pub(crate) mod tool_presets_form;
pub(crate) mod tool_presets_panel;
#[cfg(test)]
pub(crate) mod tool_presets_panel_tests;
#[cfg(test)]
pub(crate) mod tool_presets_tests;
pub(crate) mod value_presets;
