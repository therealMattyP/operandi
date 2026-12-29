## Build log

- Split, no behaviour change: `subdivision/patches.rs` `PatchState::new`
  (its geometry part is now `place`) and `Topo::new` (`find_edges`,
  `crease_sharpness`, `corners_by_point`), which leaves the function-size
  allowlist. Old and new builds gave identical nets on 48 random cages
  (holes, triangles, creases, levels 1 to 3).
