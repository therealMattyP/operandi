## What's new

- The **Create** tab is now called **Main**. It is shorter and follows your selection. Related tools share a button (hold it down for the rest), and the lower part shows the tools for **Vertices**, **Edges**, **Polygons** or **Items**, with all of that mode's commands behind one button.
- With the tool bar **Collapsed**, you can have a tab's tools side by side, as in **Open**: pick **Same as Open** under **Tool Bar Buttons** in the **Form Editor**.
- The tool set buttons at the top left stay in full when the tool bar is **Compact** or **Collapsed**.
- The names on the tool tabs have more room around them.
- A tool's shortcut always sits in the bottom-right corner of its button.

## Build log

- Create tab, version 3 of the 2026-12-31 mockups (the maintainer, 2026-12-31; branch create-tab-tidy): `assets/forms/toolbox.create.json`. Merge, Align and Mesh Paint left it; they are on the Items, Deform and Duplicate forms. Its mode tools and commands are copies of those tabs' own; `create_tab_tests.rs` fails when they drift apart. **Center** and **Pivot** modes show only the top part.
- A row can hold a menu button (`toolbox_form.rs` `nested_cell`), and a hold cell shows its first tool's held-key alternates (UIC-27; Sphere Item, Unit Sphere).
- TMB-11: `BarButtons::Rows` ("Same as Open") is a new look for Collapsed only. It was the default for a few hours; the maintainer went back to one tool per row the same day.
- Renamed from Create to Main (the maintainer, 2026-12-31). The form id `toolbox.create`, `Category::Create` and the guide page's address stay; `operandi.toolbox.tab create`, saved tab orders and layouts still find it, and a user's own copy of the form takes the new name when read.
- UIC-197 changed (the maintainer, 2026-12-31): `tool_set_segment.rs` counts Compact and Collapsed as Open's shipped width. Tab names: `vertical_tool_tabs` shares the spare room up to 10 points a tab, where it packed them to 4.
- Not built: Rest on Ground, whose behavior isn't specified.
