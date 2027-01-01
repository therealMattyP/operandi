## What's new

- **Bend++** is now called **DForm**. It is the same tool, and your
  shortcuts, scripts and saved scenes keep working. Find still turns it up
  when you type `bend`.

## Build log

- Bend++ is DForm (maintainer's pick, 2026-12-31, branch dform-rename): the
  tool, its Mesh Stack step, tooltips, tips and guide page (`deform/dform.md`,
  with a redirect from the old address). Kept, because saved scenes and
  scripts use them: `operandi.bendBox`, `deform.bendBox.item` and its
  channels, `Tool::BendBox`; also the icon `bend-plus-plus`.
  The old name still works: a registry alias for commands and saved buttons,
  `keymap_file.rs` `rename_tools` for key maps, and Find also searches
  commands by their other names. Tests: `the_old_name_still_works`,
  `an_older_name_finds_a_renamed_tool`.
