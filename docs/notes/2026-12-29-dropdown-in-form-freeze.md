## What's new

- **New Map…** in the Vertex Maps list no longer disappears when you open its
  **Type** list or click in its color picker, and **Edit Values > Math** no longer closes on its lists.
- Fixed the freeze that followed: buttons, tabs and menus ignored every
  click until you force-quit the app.

## Build log

- Reported by Jason 2026-12-29 (branch dropdown-in-form-freeze). Two causes,
  both in `controls/dropdown.rs`. The toolkit keeps one popup open per
  window, so a drop-down's list opening in a form that is itself a popup
  closed the form (`FormList` now gives the form its place back). The
  drop-down then vanished while pressed, and its "don't count this release
  as a click" rule stayed on for every later release (`Armed` now ends with
  its own release). Tests: `a_drop_down_in_a_form_opens_and_picks_without_closing_the_form`,
  `a_drop_down_that_vanishes_mid_press_leaves_later_clicks_alone`.
  Clicks in the color picker closed its form the same way
  (`keep_form_open`, `a_click_in_the_picker_keeps_the_fields_form_open`).
  Clicked through in the real app on Linux; not hand-checked on Windows or Mac.
