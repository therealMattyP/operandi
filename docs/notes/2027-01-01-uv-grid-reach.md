## What's new

- The **UV view's grid** now runs from -1 to 2 instead of only covering the 0 to 1 square, with finer lines, darker tile borders and a number every 0.2. Turn on **Fill Grid** at the top of the view to run it across the whole view.

## Build log

- #3152: the grid follows the measured rules UVG-01 to UVG-33. `uv_view/uv_grid.rs`, tests `uv_grid_tests.rs`. Ours, not measured: lines closer than 2 points are left out (UVG-14), only whole numbers show when 0.2 steps would crowd (UVG-30), Fill Grid always reaches every edge (UVG-05), and tile numbers also show beyond the grid. Not built: editing the grid's start and end, and the numbers along the view's edges (UVG-31).
