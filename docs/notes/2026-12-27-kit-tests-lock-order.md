## Build log

- The kit tests can't freeze each other any more. `kit_changes_tests.rs` took
  the Python lock and then the kit tables, `kit_command_state_tests.rs` the
  other way round, so two of them running at once could wait forever (it
  stopped the bug loop for two days, batch 2026-12-25_1115). Both now use
  `kit_table_and_python_turns` in `kit_tutorial_tests.rs`. Tests only.
