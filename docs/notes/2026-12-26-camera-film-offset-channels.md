## What's new

- A camera's **Film Offset** can be keyed, and set by scripts and kit tools
  (`filmOffsetX`, `filmOffsetY`), like its focal length.

## Build log

- Two camera channels, `filmOffsetX` and `filmOffsetY` (metres on the film,
  as the Camera panel's Film Offset), in `anim/anim_camera_channels.rs`, over
  the existing `CameraEdit::FilmOffsetX/Y`. So `item.channel`, keys, kit
  tools' `channel` plan entries and `set_channel()` reach them. Wanted by a
  matchmove kit's tool, which moves a camera's principal point live while
  lines are dragged.
- Keys on a camera's `offsetX` / `offsetY` in an `.lxo` import to them
  (`lxo/cameras_lights.rs` `channel`), as the static values already did.
- Names provisional, like the other camera channels (TK-Q07).
- Test: `camera_film_offset_is_a_keyable_channel`. Not hand-checked in the
  app; USD and LightWave export don't write the new keys yet.
