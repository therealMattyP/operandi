## What's new

- **Edge Bevel** has **Even Width**, on from the start: every strip is as
  wide as the value you type, also on sharp corners, where it used to get
  narrower. Square shapes come out the same. The Mesh Stack step has it too;
  steps in older scenes stay as they were.

## Build log

- Edge Bevel Even Width (the maintainer, 2027-01-02), the first part of
  Edge Chamfer to move into Edge Bevel. Edge Chamfer's Parallel rule for the
  side points (`edges/edge_bevel_junctions.rs` `sides_cross`), and at
  corners of three or more strips its place for the rounds. Deliberately
  not the reference's behaviour (EB-FOLD-03), which is what Off gives.
- `EdgeBevelOptions::default()` stays Off, as measured; the tool's starting
  values and remembered values from before it turn it on. The step is off
  when the scene doesn't say (`edge_bevel_step_even_width.feature`) and new
  steps start with it on. By script: `tool.attr edge.bevel evenWidth`.
  Tests: `tests/edge_bevel_even_width.rs`,
  `edge_bevel_even_width_script_attribute`. Not hand-checked.
- `tool_run` takes `chamfer: {even_width}` for `edge.bevel`. The oracle replay
  turns it off for the measured Edge Bevel cases: they were recorded without it,
  and at corners of 60 and 120 degrees the two differ (EBC-O-E3-03-sides3, -sides6).
