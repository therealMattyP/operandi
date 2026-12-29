## What's new

- A **Node Material** layer with a MaterialX graph now has a **Show Graph** button in Properties, the same as other graphs.

## Build log

- Properties opens the graph the way a double-click does (J9 of the editable material graphs plan). Also corrected there: the note no longer says the 3D view shows only the base colour, and the button tooltips name the Schematic. `nodes/node_material_ui.rs`. Test: `properties_show_graph_opens_a_materialx_layers_graph`. Not hand-checked.
