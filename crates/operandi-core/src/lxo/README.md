# `lxo/`: LXO scene import and export (core)

Reads and writes the `.lxo` scene format and reads `.lxp` material
presets, written from public format descriptions and behaviour specs.
Import covers modelling content (meshes, polygons, maps, tags), plus
animation, rigs, cameras, lights, user channels, schematic pages, and
surface materials and texture layers from newer scenes.
Export writes the minimal "LXE" profile Operandi reads back.

## Start here

- `mod.rs`: the import entry point, the `Error` type (a category plus a
  byte offset) and the safety `Limits` (`MAX_LXO_BYTES`, point and corner
  caps) with the `Control` that charges work against them. Chunks, records
  and text have no count limit: a big scene is bounded by the memory it
  needs, so charge for whatever a new record makes the reader store.
- `decode.rs`: chunk and value decoding (the raw bytes).
- `phase1.rs`: modelling content (meshes, points, polygons, maps).
- `convert.rs`: turns decoded chunks into an Operandi `Scene` and
  validates it.
- `anim_import.rs`, `envelope.rs`, `actions.rs`: keys, envelopes, action
  layers.
- `actor_import.rs`: actors, their actions, drivers and onion skinning
  (spec actors-actions, AF-01..13).
- `mesh_stack_import.rs`: Mesh Operations as Mesh Stack steps (spec
  lxo-mesh-operations, LMO-xx) in the order of the file's list, with the
  Morph Influences (`morph_influence_import.rs`), Push and Bend
  (`mesh_op_deformer_import.rs`) in their place between them.
  `mesh_op_selection_import.rs` reads a step's selection rows,
  `mesh_op_falloff_import.rs` its falloffs, `mesh_op_list_import.rs` lists of
  numbers (Loop Slice's own places), and `mesh_op_words.rs` has how
  the file writes their choices. Open: docs/questions/lxo-mesh-operations.md.
- `channel_set_import.rs`: channel sets (spec lxo-channel-sets) and key sets.
- `dynamics_import.rs`: Modo's dynamics setup (rigid bodies, the
  solver, Hinge/Point/Spring constraints, forces) as Operandi physics
  items and body blocks; what has no equivalent is listed in the report.
- `sim_cache_import.rs`: a dynamics simulation Modo saved with the scene
  (`BAKE` chunks) played back as position and rotation keys on the
  bodies, thinned by Bake to Keys (needs the `physics` feature). Soft-body
  point caches are reported, not read yet.
- `render_pass_import.rs`: render pass groups into the Render Passes
  (#1012, provisional RP-Q14). Planned before the scene conversion
  consumes the items, added after; material values are found by
  rebuilding the material with the pass's values.
- `acs3_rig_read.rs` reads ACS3 rigs (modules, guide places, panels);
  `acs3_import.rs` maps them module by module onto Auto Rig and drops
  the rig's own items before the scene conversion (spec lxo-acs3-rigs).
  Both scene readers call it. The legacy branch in `mod.rs` also takes
  format 4.1 character presets (`LXPR`) and uses their saved mesh-to-rig
  associations to rebuild skins and rigid attachments.
- `rig_import.rs`, `user_channels.rs`, `cameras_lights.rs`,
  `schematic_import.rs`: the rest of the scene.
- `export.rs` (+ `export/tests.rs`) and `lxe.rs`: export and its read-back
  profile.
- `materials_own.rs` (+ `export/materials_tests.rs`): basic materials in
  the files we write, out and in (spec LXO-MATERIAL-WRITE, LXM-xx). Other
  programs' materials go through `shading_import.rs`.
- `vmap_write.rs` / `vmap_read.rs` (+ `export/vmap_tests.rs`): every vertex
  map kind other than UVs, selection sets and subdivision weights, out and
  in (spec lxo-vmaps, LXV-xx). All three readers gather their map chunks
  and polygon `PICK` tags and call `vmap_read::apply`. `vmap_storage.rs`
  is where absolute morphs live on a mesh.
- `shading_import.rs`: static surface layers under Render, built from the
  scene's item links. It shares channel conversion with material presets.
  `build` also returns which layer each Modo item became, for render
  passes. A layer that can't come in is counted by type and reason with
  `Report::omit`; never drop one silently.
- `texture_import.rs`: the texture layers in that tree, with their pictures
  (looked for beside the scene, then where `IASS` says they were) and
  Texture Locators. The layers go through `preset/lxp.rs`'s `make_layer`,
  shared with presets. `place` adds locators and pictures once the scene
  exists. Settings whose stored form isn't measured are in its `*_UNREAD`
  tables and get counted (docs/questions/lxo-texture-layers.md).
- `environment_import.rs`: environments with their material and the layers
  above it, through the same converter (spec lxo-environments, LEV-xx;
  docs/questions/lxo-environments.md). Their pictures are placed by
  `render/sky_placement.rs`.
- `preset_items.rs`: `.lxp` presets for the material converter.
- `metadata.rs`, `q001.rs`, `wire.rs`: small fixed byte profiles.

## Testing

- `tests/lxo*.rs` (about 15 files: old formats, legacy scenes, budgets,
  animation, resource safety) and `lxp_local_presets.rs`.
- `cargo test --locked --workspace -- lxo` runs them.
- Some tests read a local corpus of real files and are skipped without it.

## Gotchas

- **Untrusted input.** Every size read from a file is checked against
  `Limits` before anything is allocated (`Control::charge`). Keep that
  pattern for any new chunk; a damaged file must give an error, never a
  panic or a huge allocation.
- Imported meshes go through keyhole splitting like every importer.
- Clean room: this code comes from format descriptions and specs, never
  from looking inside another program. See
  [CLEAN_ROOM.md](../../../../docs/CLEAN_ROOM.md).
