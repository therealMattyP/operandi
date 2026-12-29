## Build log

- The kit tutorial and command dialog tests turn kits on, which runs
  Python, but took only the kit table's turn, not Python's (branch
  script-tests-wait-turn). Side by side with a script test, either side
  could fail with "A script is already running". They take both now, through
  `kit_table_and_python_turns`; the turn for the tables alone is gone from
  `kit_tutorial_tests.rs`. Tests only.
