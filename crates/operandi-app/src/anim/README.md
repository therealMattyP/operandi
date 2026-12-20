# `anim/`: animation UI (app)

The app's side of animation: the timeline strip, key routing (which keys
are animation keys), the channel panel and channel rows, the Channel
Links window, the Clips chooser and Playblast output. The data and edits
are in core's [`anim/`](../../../operandi-core/src/anim/README.md).

## Start here

- `timeline.rs`: the timeline strip (ruler, current time, key ticks,
  markers, playback).
- `anim_ui.rs`: Input Map actions, the status light, playback in the
  frame loop.
- `anim_keys.rs`: the one place that decides whether a key press is an
  animation key here.
- `channel_panel_ui.rs`, `channel_row.rs`: the channel panel and its
  value field.
- `channels_list_ui.rs`: the Channels panel (spec CHL-xx), every channel
  of the selected items on the shared tree list. Its row building is in
  `channels_list_rows.rs`, flat value text in `channels_list_values.rs`,
  the Haul column in `channels_list_haul.rs` and the painted (placeholder)
  header icons and S marks in `channels_list_icons.rs`.
- `channels_list_menu.rs`: the Channels panel's right-click menu (CHL-80..95);
  its user channel entries come from `channels_list_user.rs` (lane C:
  the add row, Create / Edit / Change Type dialogs, Delete Channel).
- `channel_value_editors.rs`: the Channels panel's Value cells per type
  (number, True/False, choice, text, item link, divider), greying of
  locked and driven rows, and `channels_list_run` (a frame's edits as one
  undo step). Locks come from `operandi.channel.lock` (core `channel_lock.rs`).
- `channel_links_ui.rs`: Channel Links (driven and driver).
- `channel_haul_ui.rs`: the Channel Haul tool's start command, Tool
  Properties rows and C key; `channels_list_haul.rs` is the Haul column
  (assignments live in the scene: core `haul_assign.rs`).
  `channel_haul_view.rs` routes a 3D view's presses, moves and release to
  the core drag while the tool is on (hooks in `viewport/pointer_input.rs`)
  and draws the overlay.
- `clip_picker.rs`, `playblast_output.rs`, `anim_switch.rs`.
- `playblast_alpha.rs`: transparent Playblast reads the posed 3D view's
  GPU target. The recorded view must draw each pose before readback.

## Testing

`anim_ui_tests.rs`, `channel_panel_tests.rs`, `channels_list_ui_tests.rs`, `channels_list_v11_tests.rs`, `channels_list_menu_tests.rs`,
`channel_value_editors_tests.rs`,
`animated_scene_frames_tests.rs` (scrubbing a heavy imported shot). Run
`scripts/check-fast.sh anim_ui`.

## Gotchas

- Animation UI always shows (no Experimental switch since 2026-11-24);
  `OPERANDI_ANIMATION=0` turns it off for development only.
- Scrubbing must stay fast on heavy scenes; the frames test guards it.
