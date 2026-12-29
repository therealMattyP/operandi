## What's new

- **Action layers**: change an action without touching its keys. Add an
  additive or override layer from **Layers** under the timeline, then mute,
  solo, lock, mask or bake it. Layers in **LXO scenes** come in too.

## Build log

- Action layers (spec AL-01..24, AF-04, branch action-layers):
  `operandi.actionLayer.*`, `crates/operandi-core/src/anim/actors/layers.rs`,
  `layer_edits.rs` and `layer_commands.rs`, saved with the action
  (`action_layers.feature`). `anim/curve_mix.rs` is what plays around the
  layer being edited. The panel is
  `crates/operandi-app/src/anim/action_layers_bar.rs`. Clicked through on
  Linux, not on a Mac.
- Ours on purpose: an edit that wouldn't show (muted, beside a soloed layer,
  under an override, outside the mask, or of a channel the action doesn't
  hold) is refused with the reason. A value typed in an override layer under
  other layers is what shows (AL-17). Offset moves the layers' keys too. Bake
  keeps an unkeyed channel unkeyed, and leaves the baked items out of
  override layers with a mask.
- LightWave copies and Auto Rig action presets get the result of the layers,
  a key per frame, because they have no layers.
- Open: how the timeline and Graph Editor should show a layer's values
  (AA-Q4). Until it is measured they show the layer's own keys.
