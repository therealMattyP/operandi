# Q and Esc GUI checklist (drop_keys.rs)

1. Cube: drag a cube, type 2 in Size X (no Enter), press Q with the pointer on the panel: the size is applied and the tool drops. Repeat with the pointer moved onto the view first.
2. Bevel some polygons, type 1/0 in a field, press Q: the field shows its error, the tool stays.
3. Bevel, Loop Slice, Move: Esc over the view drops each, keeping the edit; the hint reads "Q / Escape: drop tool".
4. No tool on, polygons selected: Esc over the view clears them; Cmd+Z brings them back. Same in Vertices, Edges and Items.
   In Polygons with two meshes and two Shader Tree materials selected as well: the first Esc clears the polygons, the second every mesh and material. The mode stays, and one mesh stays active. Cmd+Z brings the meshes and materials back together, again the polygons.
5. The same with the pointer over the Items list, the Shader Tree and Properties, right after clicking a row there. Over the toolbox Esc keeps the selection.
6. With a tool on, type in a field, press Esc: only the typing is undone; the next Esc drops the tool, the one after that the selection.
