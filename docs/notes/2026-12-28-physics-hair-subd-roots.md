## What's new

- **Grow Strands** roots hair on the smooth surface of Subdivs and Catmull-Clark polygons. It used to root it on their cage, so on a coarse cage the hair floated beside the surface.

## Build log

- `meshops/meshop_strand_ground.rs`: the surface strands grow from is the one the views draw (`display_surface_edges`), with the chosen polygons' pieces and the Density and Length Maps carried onto it as renders carry weight maps (`carry_corner_values`). Plain polygons are unchanged. This closes the gap named in the hair render note.
- The op reads the item's subdivision levels and boundary rules through `scene_reads`, so it runs again when one changes.
- It uses the viewport levels for renders too, so strands don't move between the two. With a finer render level the roots sit slightly off the rendered surface.
- Tests: `strands_root_on_the_smooth_surface_not_on_its_cage` (both kinds, three levels), `maps_and_the_selection_reach_the_smooth_surface`. Rendered 6000 strands on a Catmull-Clark cube with Cycles on a CPU. Not checked by hand in the app.
