## What's new

- Kits and scripts can read the keys and values of an action that isn't
  playing, with `operandi.action.query`.

## Build log

- `operandi.action.query` (branch action-query): `anim/actors/action_query.rs`.
  The rows come from `curve_row`, shared with `operandi.anim.query`. Tests:
  `tests/action_query.rs` compares each row with what plays. Before this a kit
  had to activate every action it read.
- With action layers it answers what plays, as `operandi.anim.query` does;
  `layer:` asks for the action alone or for one layer.
