## What's new

- **Ctrl+`** no longer opens the **Dynamic Toolbox**: hold **Space** instead.
  If you want a key that opens it and leaves it open, set one in **Edit >
  Input Map…**.

## Build log

- UIC-66: `form_editor::dynamic::OPEN_LINE` has no factory key; the command
  and its Input Map row stay. Ctrl+` is free. Also corrects the Layouts
  pie's key (Ctrl+Alt+`) where the guide and command help still said Ctrl+`.
  Test: `the_shipped_dynamic_toolbox_opens_only_on_a_key_the_user_gives_it`.
