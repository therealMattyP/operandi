## What's new

- **Show Image** in the UV Editor's header shows or hides the texture image
  behind the UVs, also when no paint tool is on.
- A closed group in the Items list lights up when something inside it is
  selected, so you can find it without opening every group.

## Build log

- #2622, from bug loop batch 2026-12-27_1800. The loop's version showed only
  images whose pixels something had already read; the header now reads the
  file (`painting_uv.rs` `uv_show_image_button`). Test:
  `show_image_shows_a_texture_file_without_a_paint_tool`. Until the button is
  used the image follows the paint tool, as before. Not hand-checked.
- #2641, same batch. The group uses `ancestor_highlight` and isn't marked as
  selected, so dragging another selected row doesn't take the group along.
  Test: `collapsed_group_highlights_selected_child`. Not hand-checked.
