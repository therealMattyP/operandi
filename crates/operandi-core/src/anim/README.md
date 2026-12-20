# `anim/`: animation data (core)

The data and edits behind animation: channels, keys, key curves, exact
scene time, channel sets and the pose of the scene at a given time. No UI
here; the timeline, graph editor and channel panel live in the app's
[`anim/`](../../../operandi-app/src/anim/README.md).

## Start here

- `channels.rs`: `item.channel`, the one way to read or set a single value
  of an item or shader-tree layer by channel name. New channels are new
  table entries; the dispatcher itself never changes.
- `animation.rs`: which channels hold key curves, and evaluating the pose
  at a time.
- `anim_curve.rs`: one scalar channel over time (keys, slopes, weights).
- `time_tick.rs`: exact time. Every time is a whole number of `Tick`s and
  a frame rate is an exact fraction.
- `anim_edit.rs` and `anim_commands.rs`: the edits (set time, key, delete,
  copy and paste keys, markers) that buttons, menus and shortcuts run.
- `anim_graph.rs`: graph editor edits (key values, handles, broken slopes).
- `channel_lock.rs` (locked channels, refused in core) and
  `channel_menu_edits.rs` (Remove Value, Select Input/Output Items, Paste's
  kind rule): the Channels panel's row menu edits.
- `channel_sets.rs`, `channel_state.rs`, `layer_channels.rs`,
  `transform_channel.rs`, `anim_camera_channels.rs`: smaller pieces named
  after what they do.

## How it fits

A key edit is a normal editor command, so it is undoable and saves with
the scene. Posing writes animated values into item fields at the current
time; it never writes the rest value. The rig code in
[`rigging/`](../rigging/README.md) builds on these channels.

## Testing

- `tests/animation_time_keys.rs`, `animation_timeline.rs`,
  `animation_graph.rs`, `channel_copy_paste.rs`, `layer_channel_keys.rs`.
- Run one: `cargo test --locked --workspace -- animation_time_keys::`, or
  `scripts/check-fast.sh animation`.

## Gotchas

- Never store time as a float. Use `Tick`s so frames line up exactly at
  any frame rate.
- Posing never writes the rest value (Reset and rig setup read it).
- Copied keys are app state, not undo records.
- Spec IDs: TK-xx (time and keys), TL-xx (timeline), GE-xx (graph editor),
  CP-xx (channel panel). Grep the ID to find the code and its test.

- `haul_assign.rs`: Haul column assignments (`Animation::hauls`, native v121),
  `operandi.channel.haulAssign` / `haulClear`, clean-up on delete, rename and
  duplicate, and `haul_targets` (what Channel Haul would change now). The tool's
  task slot is `tools/channel_haul_session.rs`; the drag transaction is
  `channel_haul_drag.rs`, held in `AnimSession::channel_haul_drag` (preview
  with no history; release hands back ONE `operandi.channel.setValues` line;
  any command, time change or document swap cancels a held drag first).
- `channel_set_values.rs`: `operandi.channel.setValues`, many number channels
  as one undo step, through the single-edit checks (`refusal`); also the
  checked no-history write a drag previews with.

## See also

[DATA_MODEL.md](../../../../docs/DATA_MODEL.md) "Channels and animation".
