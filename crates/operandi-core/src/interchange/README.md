# `interchange/`: import and export formats (core)

General-purpose file formats: OBJ, STL, PLY, glTF/GLB, FBX, Alembic, 3MF,
LWO and LWS, VideoScape GEO, plus SVG, STEP and IGES export. Each is
written from the format's public description (or uses a permissively
licensed reader such as ufbx).

LXO lives in its own area, [`lxo/`](../lxo/README.md). USD is in the
separate [`operandi-usd`](../../../operandi-usd/README.md) crate.

## Start here

- `mod.rs`: the format lists (`ExportFormat`, `IMPORT_EXTENSIONS`),
  `import`, `finish_mesh` (the checks every imported mesh gets) and the
  hooks where USD and kit importers plug in. Real code, not only `mod`
  lines.
- `export_selected.rs`: Export Selected Layers: cuts a copy of the scene
  down to the picked items, then calls `export` like any other export.
- One file per format: `obj.rs` (writing) + `obj_read.rs` (reading, on
  every core: the text is cut into pieces read in parallel;
  `obj_read/flat.rs` reads Import as Static Mesh into flat lists and
  builds packed meshes directly), `stl.rs`, `ply.rs`, `gltf_*.rs`,
  `fbx.rs` / `fbx_write.rs`, `abc.rs`, `threemf.rs` + `zip.rs`,
  `lwo.rs` / `lwo_write.rs`, `lws.rs`, `geo.rs`, `svg.rs`.
- `smooth_shape.rs`: smoothed meshes in formats of plain polygons: the
  smooth shape or the cage, and the note that says which was lost.
- `morph_io.rs`: morph maps through FBX (blend shapes) and glTF (morph
  targets), both ways (spec SPEC-FBX-GLTF-MORPHS), with Morph Influence
  strength as DeformPercent / weights. `gltf_scene/mesh.rs` and
  `gltf_write/mesh.rs` hold the glTF mesh read and write;
  `gltf_scene/morph_weights.rs` turns weights and their animation into
  Morph Influences. Tests: `morph_io_tests.rs`, `morph_strength_tests.rs`.
- `lwo/lwo3.rs` reads nested FORM SURF records. Follow NNME references from
  the Surface input, since unused nodes can precede the active material.
  `lwo/lwo3/channels.rs` maps static values to OpenPBR. Material group tags
  `LWO3.SURF.v1.<part>` hold the original SURF body after its type ID in
  zero-based numeric order, each part base64-encoded separately. Treat the
  bytes as untrusted. Only `lwo/lwo3/preserve.rs` can return the original
  NODS after checking all nodes. `lwo/lwo3/edit.rs` changes the active
  inputs on a copy and checks the result against the combined shader by
  importing it again. `lwo_write/image.rs` writes a numbered CLIP and an
  independent unnumbered clip inside Image. Its canonical encoding limits
  reuse to validated static UV stills. Ordinary file exports can keep
  a direct relative reference when the destination folder and an active,
  existing scene picture prove its identity. The shader comparison uses
  the full scene paths without probing archive entries. When importing
  an LWO3 still with a directory, preserve missing paths. Only the
  exact object-relative or content-relative path may resolve it. A
  missing absolute path stays missing. Stream exports
  have no destination folder. Numbered clip overrides that differ
  from inline profiles survive separately as LWO3.CLIP.v1.<part> tags.
  The first valid numbered profile wins. Conflicts, unknown transforms and
  duplicate settings are reported on import. On export a conflicting
  RGB override leaves an agreed alpha override intact and conversely.
  Opaque profile data stays in
  the original object.
  `lwo_write/rotation.rs` adds transformed UV sets on the export copy.
  `lwo/lwo3/procedural.rs` checks static node layouts and dependencies.
  `lwo/lwo3/utility.rs` evaluates static Scalar, Color, Add and default
  Mixer connections in dependency order. Unsupported branches use the
  stored input. When one of the newly supported drivers contributed,
  `LWO3.PREVIEW` records `utilities-v1` beside the source tags. An absent
  marker selects the older stored-value baseline on export. A named
  floating-point colour with an explicit sRGB profile uses
  `floating-colour-v1`, which also includes the utility behaviour.
  Older native files can have this override with no colour correction in
  the preview. Their uncorrected layer is compared using its original
  interpretation, keeping the override on export. Full-opacity Image
  Color uses `image-background-v1`, which covers both earlier conversions.
  The later `image-coverage-v1` also records packed component coverage.
  IBGC shows through picture alpha on Color and through the separately
  profiled coverage on Red, Green and Blue, including outside Reset.
  A packed component uses the profile on CLRA, with linear assumed when
  absent. The layer opacity multiplies that coverage. The Alpha output
  remains separate. Source graphs use
  the same RGBA sample for a component and its coverage. A fresh
  conversion can share Color and data samples when their picture,
  settings and active background values agree.
  The stored material constants remain separate in the archive. For older
  previews, `preserve.rs` compares the current backdrop with the old
  material value before substituting IBGC on the export copy. Unclipped
  packed channels in older previews had no editable background, so their
  original IBGC stays on the source. A materials receive replaces this
  marker along with the archive. Never infer a
  material edit by comparing a legacy preview to the new converter.
  `lwo3_source_materialx(scene, name)` reads the archived
  network and returns a MaterialX document and notes. Connected gloss
  and length inputs retain their shared drivers. Clamp and invert convert
  gloss to roughness, and multiplication converts metres to centimetres
  only on the length branch. Its `images.rs`
  translates supported named UV stills, packed channels, opacity,
  normals and bump. RGB and picture coverage share a colour4 sample.
  A separate sRGB alpha output uses the same post-sampling gamma 2.2
  approximation as the scalar layer. Resolve relative paths from the
  original object.
  No image is opened by the translator. Use `materialx::export` for
  the edited tree.
  `lw_material::bake` evaluates one actual mesh material on a named
  UV tile. `bake_tile` clips a multi-tile layout to one explicit UDIM
  while keeping original shading coordinates. The normal channel stores
  the folded tangent map RGB without bump height. Each bake writes a
  new 16-bit PNG, optionally pads UV islands
  and accepts a cancellation callback. `lw_material/images.rs`
  validates CPU dependencies and keeps image reads under the
  requested input folder. `raster.rs` handles per-face shading and
  refuses overlapping texel centres. `graph.rs` translates active
  Node Materials through the viewport evaluator and refuses missing
  graph inputs. For a direct MaterialX still, the source image index
  restores its named map and both address modes at bake time. Matching
  by node label alone could select a picture from another nodegraph.
  `lw_files.rs` is `operandi.lwFile`: scene copy, rig copy, source
  MaterialX and bake. Each action writes a new file and leaves the open
  document as it was.
  `lwo_write/source.rs` converts fully covering stored MaterialX graphs.
  `lwo_write/modern/utility.rs` emits supported utility connections only
  after checking them against the evaluated native inputs. Unsupported
  graph layers report the fallback and cannot restore an old network.
  `lwo/lwo3/routing.rs` rewires the active
  material and collects paths even for unused nodes. Bump temporarily
  uses the preset builder’s height slot, then becomes a Bump layer before
  installation. Explicit format lwo3 otherwise uses
  `lwo_write/modern.rs` for static node surfaces and per-corner normals.
  A static surface also writes Clearcoat (with Clearcoat Gloss), Sheen,
  Subsurface and Anisotropic when they are set, as the inverse of
  `lwo/lwo3/channels.rs`; opacity and the inputs Principled BSDF lacks
  are named in the export notes.
  Extension-only .lwo and LWS companions still use LWO2.
- CAD export: `cad.rs` (shared exact surfaces), `step.rs`, `iges.rs`.

## Adding a format

Add `<format>.rs` here, its `mod` line in `mod.rs` (sorted), its entry in
the format list, a test file next to it (`<format>_tests.rs`) or a case in
`tests.rs`, and a line in [FILE_FORMATS.md](../../../../docs/FILE_FORMATS.md).

## Testing

`tests.rs`, `gltf_scene_tests.rs`, `gltf_write_tests.rs`, `lwo_tests.rs`,
`lws_tests.rs`, `cad_tests.rs`, `morph_io_tests.rs`, `obj_read_tests.rs` (the parallel OBJ
reader against the old line-by-line one), `obj_static_tests.rs` (the
direct Static Mesh route against the old one; all unit tests in this
folder):
`cargo test --locked --workspace -- interchange::`.

## Gotchas

- `lwo_write.rs` names, in one export note per item, the mesh data LWO
  has no slot for (vertex subdivision weights, polygon and edge selection
  sets, other vertex maps; edge weights in LWO2 and negative ones in
  LWO3). Per-polygon weights go out as `VMAD` `WGHT` and come back in.
- `lwo_edge_weight.rs`: LWO3 edge weights, stored as LightWave stores them
  (a per-polygon map "Edge Weight") and converted by a table measured in
  Layout. Both the writer and the reader use it.
- Every imported mesh should go through `finish_mesh` in `mod.rs`. It
  splits keyhole polygons (Operandi meshes never hold them), records
  degenerate polygons and odd edges as notes, and validates the mesh.
- A damaged file must be an error, not a crash. `damaged_file.rs`
  `guarded` turns a reader's panic into one, for every caller of `import`.
  It can't catch a crash in C++, so Alembic is read in a helper process
  ([`operandi-alembic`](../../../operandi-alembic/README.md)).
- FBX import is converted to Y-up metres by ufbx; other formats convert
  units themselves.
- Alembic keeps mesh points and normals in local space. Its transform
  nodes become items, with non-inheriting branches at the scene root.
- Never copy code from other apps' exporters unless the licence fits and
  is recorded in [DEPENDENCIES.md](../../../../docs/DEPENDENCIES.md).

### LightWave links live in the LWO Link kit

Keeping a mesh linked to an LWO3 file, syncing checkpoints, channel
owners, shot review and the recorded-skeleton import are the LWO Link
kit's own Python (the operandi-lightwave-bridge repository), not core.
Core only reads and writes the files. `lws/object_path.rs` resolves a
scene's object loads and refuses unsafe or ambiguous names.

### LWSC 8 skeletons

`lws/rig.rs` parses each complete chain before adding joints. Original local setup is held in the nine native channel rest values, including channels with empty curves. `LWS.BONE.v1` keeps source controls and rest lengths. `lws/rig/weights.rs` binds only complete supported groups. `lws/morph.rs` adds relative offsets from corresponding raw LWO points before the skin. No layer pivot subtraction belongs in those offsets. Object amount envelopes use native mesh operation Strength channels. The measured single-map Morph Mixer in `lws/morph/named.rs` also uses Strength, with a relative MORF offset applied after Skin. Only its scoped KeyedMorph envelope is editable. Reject incomplete source point correspondence and unsupported weight-map forms before binding. The selected rig writer in `lws/copy/rig.rs` checks the source revision and object identities the same way scene copies do. The rig action has separate edit permissions.

`lws/rig/controllers.rs` installs native Two-Bone IK or a direction constraint only for complete, supported controller groups. It checks the actual source options, independent target space and full cubic handles for the heading plane. Read solved joint transforms from the evaluated scene. The document joints keep their FK values. Setup uses a zero rest blend or influence. Driven groups stay protected in rigCopy even after baking. Return a supported goal edit through sceneCopy.
