## Build log

- Three app tests replaced the kits of the whole test process without taking
  their turn, so `two_kit_colour_drags_have_separate_undo_steps` lost its kit
  halfway. That stopped three fixes of bug loop batch 2026-12-27_1215. They
  now hold `render_kit_tests::TABLE`:
  `every_registry_command_is_understood_by_the_parser` (it runs
  `operandi.kit.reload` too),
  `a_multi_line_status_is_a_row_per_line` and
  `a_kits_tool_brings_its_picture_to_every_button`. They were found by running
  every app test by itself with a trap in `reload_kits_restarting`; the trap
  stays, as `render_kit_tests::check_turn`.
