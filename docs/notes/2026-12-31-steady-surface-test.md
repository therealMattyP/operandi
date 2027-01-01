## Build log

- `on_the_graphics_card_a_changed_surface_sharpens_once_it_rests` (#1670) sets when the changed drawing came instead of
  racing the 120 ms coarse moment, so a busy machine can't fail it (branch claude/steady-surface-test). It failed once
  in a full Mac check. Test only.
