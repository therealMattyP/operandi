## What's new

- **LXO scenes keep Math and Expression modifiers that are shown in a
  schematic.** They came in without what feeds them, or not at all.

## Build log

- `lxo/rig_import.rs` `input` took the first channel link into an input. A
  schematic's node points at the channels it shows with links of its own
  (`schmChan`); only `chanLinks` carry a value. Test:
  `lxo_schematic_wires`.
