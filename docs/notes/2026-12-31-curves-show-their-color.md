## What's new

- **Curves** that aren't selected are teal instead of black, and always draw in the color **Preferences > Display > Colors > Curves** shows.
- The points on a falloff's **Curve** graph are white like its line, not black on dark gray.
- The active pass's name in **Render Passes**, and the "drop to move in" frame in the **Schematic**, show in the accent color instead of black.

## Build log

- The Curves swatch showed the Wireframe color, but an unpicked curve drew the black Shaded or Inactive Wireframe (Jason, 2026-12-31). `viewport/view_projected.rs` `plain_curve_color` now ends at the swatch's own color. Curves no longer follows another swatch: the default is the icon set's curve teal in every scheme (Jason, 2027-01-01), saved ones without a Curves color included. At the very top of Gradient Sky's gradient it has about 2:1 contrast. `pref.value color.<key> ?` reports the color in use for swatches that follow another. Tests: `a_curve_draws_the_colour_its_swatch_shows`, `curves_read_on_every_schemes_background`.
- Three marks used the text-on-accent color (black) straight on a dark panel (Greg, 2026-12-31): the falloff graph's points (`window_layout/falloff_curve_ui.rs` `paint`, now the line's color, as the Graph Editor's keys are white), the active pass's name (`render_passes_ui.rs`) and the Schematic's drop frame (`schematic_group_drag.rs`). Test: `the_graphs_points_read_on_the_field_in_every_scheme`.
