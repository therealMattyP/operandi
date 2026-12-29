## What's new

- **Select Next Mode** (step through Vertices, Edges and Polygons) is now on
  **Ctrl+Shift+Space** (**Control+Shift+Space** on a Mac). The old
  **Alt+Shift+Space** also opened the window menu on Windows. Keys you set
  yourself stay as they are.
- **Windows:** **Alt+Space** opens the **Windows** pie (the **Animate** pie in
  the **Animate** layout) without the window menu popping up too. Right-click
  the title bar for that menu.

## Build log

- #2597, UIC-66: new factory key in `input_devices/input.rs`, edition 10 in
  `new_defaults.rs`; a version 1 Input Map with the old factory key takes the
  new one. Test: `select_next_mode_moves_off_the_windows_menu_key`. Someone who
  chose **Use Space for Modes** keeps Mini Properties on Alt+Shift+Space.
- #2597: `input_devices/window_menu_key.rs` keeps Alt+Space and
  Alt+Shift+Space from opening the window menu, in every Operandi window. On
  Linux the desktop itself takes Alt+Space (KDE's KRunner), which an app can't
  stop. Test: `only_alt_space_is_kept_from_windows`. Checked on Windows 11 with
  simulated key presses in a small test window using the same hook, not in
  Operandi itself.
