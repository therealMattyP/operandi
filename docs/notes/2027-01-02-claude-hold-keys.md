## What's new

- **Tap and hold are separate shortcuts** in **System > Input Map…**. Holding
  **Q** to pause the tool is now **Suspend Tool**, and holding **Space** for the
  toolbox is **Show Dynamic Toolbox**. Put **Drop** on **Space** if you like:
  both holds stay where they are.
- Any tool can be on a held key: click **+** on its row and choose **While
  held**. Tap **W** for **Move**, hold **W** for **Rotate**, and the tool you had
  comes back when you let go.

## Build log

- Asked for by the maintainer, 2027-01-02 (UIC-66 updated). A hold is the
  chord "Hold+Q" in the map (`input_devices/hold_keys.rs`), so clashes, saving
  and layouts treat it as a key of its own. `tap_hold.rs` replaces
  `space_hold.rs`; `drop_hold.rs` and `key_toggles.rs` still end the holds.
- Old key maps (edition below 13) keep what they did: the pause follows Drop's
  key, and the toolbox hold goes where Space runs something else
  (`hold_keys::carry_over`). After "Use Space for Modes" hold Q is back.
- Covers issue #3164: Suspend Tool takes extra keys such as Shift+Z.
- Limits: a layout's own tap on Space or Q now waits for the release while the
  global hold is on that key. No Cmd holds on a Mac (no key-up there).
- Tests: `hold_keys_tests.rs`, `tap_hold_tests.rs`, `drop_hold_tests.rs`. Not
  hand-checked on a Mac.
