## What's new

- **Mesh Stack:** a link, a rig node or keys can now turn a step on and
  off. Pick **enabled** from the step's **+ IN** on the Mesh Stack graph, or
  key it in **Channels**. While something drives it, its eye is dimmed and
  shows whether the step is on now.

## Build log

- A step's switch is the channel `op<id>.enabled` of its mesh
  (`meshops/step_switch.rs`, read and written in `meshop_channels.rs`). It
  is stepped. A Python Mesh Op's own channel called `enabled` keeps the
  name. `deformer.enable` is refused while something drives the switch.
  New `.feature`: `step_switch_channel`, only when the switch is keyed,
  wired, a port, locked or in a render pass group.
- A driven switch is on above 0 (RNB-30); a rig node's number below 0 is on
  too (RNB-31, `step_switch::rig_value`). One rule for every operation.
- Tests: `tests/step_switch.rs`, and
  `a_driven_switch_shows_what_runs_and_its_eye_is_refused` in the app.
- Not built: links from an LXO file into a step (they're listed, not made); a skin's eye in the Items list still shows its own
  switch when it's driven (clicking it is refused with the reason). Open:
  MSW-Q02, Q03. Not hand-checked.
