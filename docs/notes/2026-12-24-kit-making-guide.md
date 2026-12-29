## What's new

- The User Guide teaches kit making from the start: six tutorials (the
  first needs no programming), a page of recipes, and a page for every
  part of a kit, including Python, mesh operations and views, which had
  none. Five new example kits go with the tutorials.

## Build log

- Kit making guide (the maintainer, 2026-12-24, branch kit-making-guide).
  New pages: `first-kit`, `python-panel`, `mesh-operation-tutorial`,
  `background-tutorial`, `item-tutorial`, `recipes`, `python`,
  `mesh-operations`, `views`, `scene-data` (its snapshot sections moved
  from `commands`). `README` is now a chooser, `manifest` lists every
  API 1 to 3 table. Fixed: the `[[menu]]` samples in `items` and
  `materials` didn't load, and several pages said there is no Kits
  window or no API 4 loader; links to a folder's README page were dead
  in the built guide (`tools/guide_redirects.py`). Example kits: `key_light`, `line_up`,
  `mesh_toys`, `save_reminder`, `spawn_points`. Tests: `kit_guide.rs`
  (core: every whole `kit.toml` in the guide loads, tutorials match their
  kits) and `kit_tutorial_tests.rs` (app: each kit used as its tutorial
  says, Python running). Each app test turns its
  kit off at the end, also when it fails: a kit's timer outlives its test
  and set the status line in others.
