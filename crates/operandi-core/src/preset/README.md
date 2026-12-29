# `preset/`: presets, the content library and material conversion (core)

The windowless half of the preset browser: saving a piece of a scene as
its own preset file and loading it back, reading what a content folder
holds, Library packs, online libraries (catalogues and download plans,
no networking), thumbnail preview scenes, and converting texture-set
folders and `.lxp` presets into Operandi materials.

The owner file is `../preset.rs` (stage 0: save and load a preset). The
browser UI is in the app's [`presets/`](../../../operandi-app/src/presets/README.md).

## Start here

- `../preset.rs`: saving and loading presets.
- `library.rs`: what a content folder holds (kinds, thumbnails, tags).
- `pack.rs`: the Operandi Library pack, recognised by its `manifest.json`.
- `online.rs`: online libraries' catalogues, cache layout and download
  plans. The app does the actual downloading.
- `texture_set.rs`, `convert.rs`: texture-set folders → materials.
- `lxp.rs`: `.lxp` material presets → Operandi material presets.
- `ball.rs`, `matcap.rs`: preview scenes for thumbnails and matcaps.
- `basics.rs`, `starter_meshes.rs`: content that ships inside Operandi.
- `placement.rs`, `animation.rs`, `modo.rs`: where an imported preset
  lands, carrying animation along, and what can be learned from a file
  without reading it.
- `import_scene.rs`: File > Import. A whole scene joins this one through
  `Editor::scene_joined`; every link its items hold is renumbered
  (`../scene_items/new_ids.rs`).

## Testing

Each big file has a `tests.rs` in its own subfolder (`library/`, `pack/`,
`online/`, `convert/`, `lxp/`, `starter_meshes/`), plus `tests.rs` for
stage 0. Run `cargo test --locked --workspace -- preset::`. Core
integration tests: `tests/profile_library.rs`, `lxp_local_presets.rs`.

## Gotchas

- No network code here; keep it that way so it stays testable offline.
- Never ship third-party sample content. Starter content is built in
  code (`starter_meshes.rs`, `basics.rs`).
