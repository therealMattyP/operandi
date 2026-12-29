# Taz's kits, second batch: GUI check (branch taz-kits-2)

Use the QA build with its own data folder. Nothing here has been checked in
the running app yet; the core is covered by tests (`part_action_center`,
`smooth_curvature_flow`, `subdivide_loop`).

## Part Action Center

1. Make three cubes of different sizes standing on the grid, side by side,
   in one mesh. Select all their polygons.
2. Click **Action Center** under the viewport: below **Local** there is a
   **Part** submenu with **Box position** (Center, Bottom, Top, Back,
   Front, Left, Right) and **Source** (Selection Island, Part Tag, All
   Selected). Hover each: tooltips say what it does.
3. Choose **Bottom**. The button reads "Action Center: Part" and the menu
   entry "Part: Bottom". Press **R** (Scale) and drag the Y handle up:
   every cube grows taller from its own floor, none lifts off the grid. The
   handle sits on the cube selected last.
4. Choose **Top**, scale again: each cube grows downward from its top.
   **Left** / **Right** / **Back** / **Front** do the same per side.
5. Rotate (**E**) with **Bottom**: each cube turns about the middle of its
   own bottom.
6. Give two cubes the same part (Auto Part, or Polygon > Set Part), the
   third another. **Source > Part Tag**: the two same-part cubes share one
   box. **All Selected**: one box round all three.
7. With nothing selected, Part > Center on a mesh of separate pieces:
   each piece scales about its own middle.
8. Cmd+Z after each drop puts everything back; the Part choice stays.
9. Turn Symmetry X on and scale with Part > Bottom: mirrored pieces stay
   mirrored.

## Smooth: Curvature Flow

1. Make a sphere, add noise (Jitter). Select all, Deform tab > **Smooth**.
2. Tool Properties start with **Method**: Average. Switch to **Curvature
   Flow**: the preview changes at once; the tooltip explains the method.
3. Type **Strength** 20: the noise is gone, the sphere keeps its size,
   nothing explodes. Drag left/right in the view: Strength follows.
4. Select only a patch: the edge of the patch stays joined to the rest.
5. Add a Linear falloff: the effect fades along it.
6. Drop, Undo, Redo: the result matches the preview.

## Subdivide: Loop

1. Make a sphere, **Triple** it. Shift+D: **Subdivision Method** lists
   **Loop** last. Choose it, OK: every triangle becomes four, the shape
   rounds, still all triangles.
2. Select a few triangles only and Loop them: the neighbours get an extra
   point on the shared edge and stay joined.
3. Try it on a quad cube: nothing changes, the status bar says Loop needs
   triangles and to use Triple first.
4. Command line: `poly.subdivide loop` does the same.

## Lasso Within Selection

1. Select a band of polygons round a sphere.
2. **Select > Lasso Style > Within Selection** (ticked in the menu; also
   in the view's lasso menu as a checkbox).
3. Right-drag a lasso over half the band: only the selected polygons
   inside stay selected, including those on the far side; nothing outside
   the old selection is added. Status: "Lasso Within Selection kept N…".
4. The same in Wireframe: same result.
5. Shift-lasso and Ctrl-lasso still add and remove as usual.
6. Untick it: lassos are ordinary again.
