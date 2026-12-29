## What's new

- An Instancer's copies, particle shapes included, now show the material that
  is masked to the item they copy. They were grey in the viewport while
  renders coloured them.

## Build log

- The viewport looked up a copy's materials under the copy's own id, which no
  item mask names. It now uses the copied item's (`shade_id` in
  `graphics/gpu_scene.rs`), as the Cycles export does. Ordinary Mesh
  Instances still have item masks of their own. Shared lists: `Key::alike`
  leaves the item out, and `same_looks` still decides whether two items may
  share. Test: `copies_show_the_material_masked_to_the_item_they_copy`.
