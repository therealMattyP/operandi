## What's new

- **A kit's tool that can't work with a value no longer turns its kit
  off.** When a kit's modeling tool or Mesh Stack step answers with an
  error ("Raise goes no higher than 5 m"), the sentence shows, the mesh
  keeps its last good result, and the tool works again with the next value.
  Before, the kit stopped and had to be turned on again.

## Build log

- A kit function's error in a whole-mesh call (a `[[tool]]` or a
  `[[meshop]]` with `effect = "mesh"`) was sent as `Message::Failed`, which
  makes `Worker::poll` stop the kit's process. It is now
  `Message::Refused`: the call gets the reason as its answer
  (`Event::Refused`, `callbacks.rs` `finish`) and the process runs on.
  Other callbacks (moved points, drivers, item drawings) are as before.
- Found while building compiled kit tools (branch kit-native-evaluators);
  it affects Python kits since kit tools landed (#2407).
- Test: `a_kits_tool_that_refuses_a_value_stays_on_with_the_app_program`
  (app `kits/kit_worker/jobs_tests.rs`; runs with `scripts/kit-compat.sh`).
  Fails without the fix with "Raise needs the kit Jobs on".
