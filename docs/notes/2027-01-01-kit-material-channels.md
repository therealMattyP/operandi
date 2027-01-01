## What's new

- Scripts can set and read a kit material's **Roughness** and other fields that share a name with one of Operandi's own material settings.

## Build log

- `item.channel` on a kit material asks the kit before the Material that
  stands in for it (#3185, branch kit-material-channels):
  `anim/channels.rs` `kit_layer_command`, and `kit_layer_value_text` for
  reading. A field the layer was saved without reads as the kit's default;
  with the kit missing, a shared name is read-only like the others (KIT-1).
  Test: `item_channel_prefers_a_kit_field_to_the_stand_ins_setting`. Not
  hand-checked.
