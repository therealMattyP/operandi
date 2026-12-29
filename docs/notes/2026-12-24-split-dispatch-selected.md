## Build log

- Split only: the list of tools whose preview replaces topology moved out of
  `Editor::dispatch_selected` (identity_editor.rs, 272 lines, now 247) into
  `Tool::replaces_topology` (editor/tool.rs). The same 22 tools; no
  behaviour change. Kits' own tools (branch kit-tools) add themselves there.
