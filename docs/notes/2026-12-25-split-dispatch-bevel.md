## Build log

- Split only: `Editor::dispatch_bevel` (bevel_editor.rs, 202 lines) also ran
  the tool falloff's six commands. They are now `editor/falloff_commands.rs`
  (`dispatch_falloff`, one function per command); `dispatch_bevel` keeps
  Bevel's. No behaviour change; it comes off the function-size allowlist.
