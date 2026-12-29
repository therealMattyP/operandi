## What's new

- **A light sheet dropped on a soft body stays on it.** Two cloths that meet now share each contact by their weights after every slice: point and triangle move apart and lose their closing speed together, with friction. Before, each cloth met the other as a wall and the push came back a slice late, so a light sheet on a resting soft ball buzzed and slid off within a second.
- **A heavy box still lies in a light hammock** with the shared contact (#2530): the push between cloths stays, with the pushing cloth's mass, and the shared contact settles what is left after each slice.

## Build log

- New test `a_light_sheet_dropped_on_a_soft_ball_stays_on_it`: sheet 0.3 kg/m² (VBD) dropped from 45 cm on a Keep Shape ball (4 kg/m²). Before: the sheet slid off by frame 21 (with the old push hand-over) or crushed the ball (with none). After: its middle stays above 0.28 m through frame 72, no point gets into the ball, the ball keeps 99 % of its volume.
- All earlier cloth↔cloth tests (hammock, five thrown balls, two balls bounce, Meet Cloths switch, order, resume) pass unchanged.
- Merged with #2482 and #2562. #2562's `a_heavy_box_lies_in_a_light_hammock` failed with the shared contact alone (the box fell through at frame 45): the box stood on the hammock as on a wall, so its weight never got there, and several box points moved the same hammock corners the whole way each, summed. Now the push with mass stays in `meet_cloths`, and `Shares::apply` averages the moves per point (velocity changes still add up). All 146 cloth tests pass.
