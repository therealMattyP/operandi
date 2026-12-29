## Build log

- The bridge's 43 test files build as one program (`operandi-mcp/tests/all.rs`),
  as core's do, instead of one 340 MB program each. `headless_render_kit`
  stays on its own (it sets an environment variable). No test changed.
  `every_test_file_is_listed` fails if a new file isn't added.
