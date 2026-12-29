## What's new

- Changing a material body's **Type** (or choosing another Make command)
  now gives Resolution and Domain Margin the new type's starting values
  when they were still at the old type's, so a 10 cm sand cube turned into
  Liquid gets liquid's 1 cm instead of sand's 5 mm. Values you set stay.

## Build log

- Physics GUI QA finding (2026-12-25).
  `physics/physics_continua_commands.rs` `start_size_for_type`, used by
  Make on an existing body and by `set attr:type`. Test:
  `a_new_type_takes_its_own_start_where_nothing_was_set`. Not hand-checked
  in the app.
