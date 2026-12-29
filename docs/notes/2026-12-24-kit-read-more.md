## Build log

- Kit platform design step 2, section 2.1, the last reads: `operandi.pref`,
  `operandi.layout` and `operandi.scene_info`. The first two are new
  queries only the app answers (`operandi.pref.query`,
  `operandi.layout.query`, `commands/window_query.rs`); the third is the
  MCP bridge's own function without the document's name, which
  `operandi.scene_file` gives.
