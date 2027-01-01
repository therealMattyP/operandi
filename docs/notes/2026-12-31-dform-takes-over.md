## What's new

- **DForm** takes the place of **Bend**, **Taper**, **Twist** and **Bulge**
  on the **Deform** tab, and **Control+E** now starts it. The four tools
  still work from the command line, and their Mesh Stack steps and saved
  scenes are unchanged.

## Build log

- The four lose their Deform tab buttons (maintainer, 2026-12-31, branch
  dform-takes-over). The tools, commands and Mesh Stack steps stay.
  Bend's Ctrl+E goes to DForm (new_defaults edition 12; a version 1 key map
  with the old factory key moves too, a key of the user's own stays). Find
  turns up DForm for the four names (`DFORM_DOES`).
- DForm doesn't edit UVs, so the UV tab keeps Taper and Pole, and Ctrl+E
  over the UV view is still Bend. Tests:
  `dform_takes_bends_key_but_not_the_users_own`,
  `deform_tab_lists_its_rows_in_order`.
- Read every form that ships for the four tools: tabs, each group of the
  Dynamic Toolbox (also what holding Space shows), menus, pies, pop-outs,
  nested buttons and the Option, Ctrl and Shift swaps. Only the UV tab's two
  are left. The Setup tab's Bend and Twist stay: they add Mesh Stack steps
  with an effector. Test:
  `only_the_uv_tab_still_starts_the_tools_dform_replaced`.
