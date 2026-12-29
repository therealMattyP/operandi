## What's new

- **VBD cloth tied to a moving body no longer blows up.** A VBD sheet with its corners attached to a falling box now falls with it. Before, both were thrown off at about 90 m/s within a second.

## Build log

- The VBD solve took the inertia of a point from its own mass, while a point attached to a Dynamic body weighs as much as point and body together (`cloth_attach::weigh` sets only the inverse mass). It now takes the inertia from the inverse mass, as XPBD does.
- New test `a_vbd_sheet_tied_to_a_falling_box_falls_with_it`: the box falls at 9.2 m/s after a second; without the fix it reaches 89 m/s.
