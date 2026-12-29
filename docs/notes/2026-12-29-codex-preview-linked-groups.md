## What's new

- Adding or removing items from a light's linked group refreshes the live picture in renderers that support light linking.

## Build log

- Check group members in `render/preview.rs` when a light uses the group. Covered by `a_light_group_edit_refreshes_the_picture_only_when_linked`. Checked add, undo, redo and remove in a live viewport.
