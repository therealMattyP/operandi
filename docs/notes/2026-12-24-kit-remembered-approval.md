## What's new

- **Kits:** a kit that runs in its own process (kit API 4) stays turned on
  after a restart. Operandi asks again only when the kit's files change.
- **Kits:** writing your own kit? **I Am Developing This Kit** in
  System > Kits… keeps it approved while you edit it.

## Build log

- Remembered approval and develop mode (kit platform design 1.5, KP-Q2):
  `KitState::approved` (kit to digest) and `developing` in `kits.toml`;
  `kit_worker/approval.rs` compares them with the installed files at start,
  off the UI thread. An install over a kit being developed ends its
  developing switch. API 1-3 kits are untouched. Tests:
  `an_approval_lasts_until_the_kits_files_change`,
  `a_kit_being_developed_...` and `switching_developing_off_...` in
  `kit_manager_tests.rs`. Not covered: importer and renderer helper programs
  run from the Kits folder, checked at start and Reload, not at each run.
  Not hand-checked.
