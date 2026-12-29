# `items/`: Items list, Properties, Mesh Stack panel (app)

The Items list and everything shown in Properties for an item: the shared
Display and Assembly tabs, item transforms, groups, the Mesh Stack tab
(with falloffs), Replicators, MeshBlend, Python Mesh Op, Rich Text editor,
Gaussian Splats, VDB Volumes, Cable Sim bake rows, vertex maps, vertex
normals, Statistics, and the Create panel's Edit, Merge, Align and Measure
groups.

## Start here

- `items_tree.rs`: the Items list on the shared tree list (every open
  scene is a root row).
- `item_list_ui.rs`: the list header (Add Item, Select popover);
  `add_item_key.rs`: Shift+N's Add Item browser at the pointer.
  `../render/item_icons.rs` matches Add Item icons to scene rows.
- `item_common_ui.rs`, `item_extras_ui.rs`, `item_transform_ui.rs`: the
  shared item tabs.
- `mesh_stack_ui.rs`, `mesh_stack_falloff_ui.rs`,
  `mesh_stack_kit_falloff_ui.rs`: the Mesh Stack tab. Op
  rows are drawn from each op's `OpDef` fields in core, so most ops need
  no code here.
- `generator_ui.rs`, `push_apart_ui.rs`, `replicator_ui.rs`: point
  sources, Instancer Properties and the editor commands they record.
- `meshblend_ui.rs`, `python_meshop_ui.rs`,
  `rich_text_editor_ui.rs`, `cable_sim_ui.rs`, `cage_ui.rs`, `effector_ui.rs`, `section_cut_ui.rs`,
  `splat_ui.rs`,
  `volume_ui.rs`: per-kind Properties.
- `statistics_ui.rs`, `vertex_maps_ui.rs`, `vertex_normal_ui.rs`,
  `groups_ui.rs`, `create_utility.rs` (drawn by `utility_draw.rs`).

## Testing

`scene_panel_tests.rs`, `mesh_stack_tests.rs`, `item_list_*_tests.rs`,
`panel_speed_tests.rs` (10,000 items must stay quick),
`replica_safety_tests.rs`, `statistics_ui_tests.rs`, and others named
`*_tests.rs`.

## Gotchas

- Panels must stay quick with very big scenes; `panel_speed_tests.rs`
  guards the Items list.
- Lists go through the shared tree list (UIC-130..154); don't draw a list
  by hand.
- `idle_packer.rs` packs meshes nobody is editing into their flat form
  after the scene has been quiet for 2 s (one at a time, on a worker
  thread; it installs only if the mesh didn't change meanwhile). It is
  off unless `OPERANDI_IDLE_PACK=1` until huge-scene numbers are in.
  A mesh that keeps being reopened is left open after 2 tries.
