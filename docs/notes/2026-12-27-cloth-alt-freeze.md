## What's new

- Hold **Alt** (**Option** on a Mac) and **Freeze Simulation** on the Cloth tab turns into **Duplicate and Freeze**: a new mesh item with the simulated shape, while the cloth keeps simulating.

## Build log

- Alt on the Cloth tab's freeze button (UIC-27, asked for by a tester; on top of #2647, whose separate Duplicate and Freeze button it replaces; the menu entry stays). `items/physics_cloth_ui.rs` `cloth_freeze_button`, with the shared `option_shown` / `option_click`. Test: `option_turns_freeze_simulation_into_duplicate_and_freeze`. Also two tests for #2647 against the measured Copy rules (CPD-03, CPD-10): Cut, and a switched-off cloth, in `tests/physics_cloth_copy.rs`. Not hand-checked.
