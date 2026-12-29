## What's new

- `scene.open` takes its path in braces or quotes, as `scene.saveAs` does. Before, it looked for a file with the braces or quotes in its name and showed an error.

## Build log

- scene.open's grouped path (#2780, branch scene-open-quoted). `files/file_commands.rs` `grouped_path`; a bare path still goes through `execute_line`, spaces and all. Test: `scene_open_takes_a_path_in_braces_or_quotes`. The Preset Browser's open sends the quoted form, which the test covers as a line; not hand-checked.
