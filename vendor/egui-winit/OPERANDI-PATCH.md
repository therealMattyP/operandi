# Operandi's patched egui-winit

This is egui-winit 0.33.3 from crates.io (by Emil Ernerfeldt and the egui
contributors, MIT OR Apache-2.0), with the changes in `operandi.patch`.

**Why:** egui has a single key for each digit, so egui-winit folds keypad 1
and main-row 1 into the same `Key::Num1` and throws away winit's
`KeyCode::Numpad1` / `KeyLocation::Numpad`. Operandi binds them to
different things (keypad = views, main row = selection modes).

**What the patch does** (`on_keyboard_input` plus a new `operandi_keys`
module at the end of `src/lib.rs`):

- Every digit, decimal-point and slash key event is recorded with whether
  its scan code is the keypad's (the slash since 2026-12-02: keypad / sets
  the Wireframe Overlay, main-row / is Turn). The app drains it each frame with
  `egui_winit::operandi_keys::take_numbers()`.
- Keypad Enter presses are counted (`take_keypad_enters()`).
- Keypad digits stay digits with NumLock off (where the layout would make
  them End, arrows, Delete and so on).
- Cmd+V (Ctrl+V elsewhere) always sends `Event::Paste`, with empty text
  when the system clipboard holds no text (`paste_text`). Upstream dropped
  the key then, so Paste Selection never ran for copied polygons unless
  some text happened to be on the clipboard (2026-11-10). Text fields
  ignore an empty paste.

- Custom pointer images (#1144, 2026-12-11, `operandi_cursor`): the app
  hands over its navigation pointers once (`set_images`) and asks for one
  each frame (`request`); eframe makes them from the event loop
  (`prepare`), and `set_cursor_icon` shows the one asked for instead of
  egui's icon. egui's `CursorIcon` has no custom images. Since 2026-12-28 a
  request names its window, so a floating window's frame doesn't use it up,
  and may stand in for one egui icon only (`only_for`), so any other icon
  asked for in the same frame wins (the selection mode pointers).

- Option-typed symbols (2026-12-12): on layouts where `[` `]` `{` `}` `\` `|`
  need Option (Swiss-German Option+5/6), the key event drops Option when
  the typed symbol isn't on its own physical key (`typed_with_option`), so
  Invert `[` and Connected `]` fire. The layout's own keys at the US `[` `]`
  spots (oe/ae) already worked through the physical-key fallback.
  Not in `operandi.patch` yet; re-apply by hand on upgrade.

- The keypad's `*` (2026-12-22): egui has no key for it and dropped it, so
  it is reported as `Key::F35`, which the app names "NumpadMultiply"
  (`input::KEYPAD_MULTIPLY`). Not in `operandi.patch`; re-apply by hand.
- The keypad's `=` (2026-12-22) types the main row's "=", so it is reported
  as `Key::F34`, which the app names "NumpadEquals" (`input::KEYPAD_EQUALS`).
  Not in `operandi.patch`; re-apply by hand.
- The keypad's + and - (2026-12-22) are recorded like the slash, numbered
  13 and 12 with the main row's = and -. Not in `operandi.patch`; re-apply
  by hand.

- When each pointer move arrived (2027-01-01, `operandi_pointer_times`):
  `on_cursor_moved` records the time, a button press clears the list, and
  the app asks with `take(pos)`. egui's `PointerMoved` has no time, and the
  sculpt Spin brush turns by it. Not in `operandi.patch`; re-apply by hand.

**Upgrading eframe/egui:** copy the new egui-winit release here, re-apply
`operandi.patch` (`patch -p0 src/lib.rs < operandi.patch` from this
folder, or by hand), and check `cargo test -p egui-winit`. Drop this copy
if egui ever reports the key location itself.

**Stuck I-beam on macOS (2026-11-21):** `set_cursor_icon` now calls
`operandi_cursor::unstick_ibeam()` on frames where egui wants the arrow and
the arrow is already what we last set. If macOS is still showing the
I-beam (AppKit sometimes fails to apply winit's cursor rect after moving off
a text field), it sets the arrow directly. Adds a macOS-only
`objc2-app-kit 0.2.2` dependency with the `NSCursor` feature, the same
version winit uses. Test: `cargo test -p egui-winit operandi_cursor`.

**Release outside the window (2026-11-21):** upstream drops a mouse button
event when it has no pointer position, which it forgets on `CursorLeft`. A
drag that left the window and was released before any further move then
never reported its release, so egui (and the app) thought the button was
still down. The state keeps `last_pointer_pos_in_points` and a release
falls back to it. Presses still need a current position.
