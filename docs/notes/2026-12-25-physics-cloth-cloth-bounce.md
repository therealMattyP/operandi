## What's new

- **Soft bodies that meet bounce apart.** Two soft balls thrown at each other used to stick and sink into one another. A push from another cloth was handled like the weight of a sand heap, so a fast hit barely moved the other cloth, and a point that was already leaving the other cloth was held to it. Now the push arrives as a plain impulse and a leaving point keeps its speed.
- **Meet Cloths has its own switch.** Cloth meeting cloth used to come with **Push Bodies**. The Cloth panel now has a **Meet Cloths** check box (on for a new cloth), so two cloths can meet without pushing rigid bodies, and the other way round. A cloth from an older file meets other cloths only if its Push Bodies is on, as before.

## Build log

- New test `soft_balls_that_meet_bounce_apart`: two balls at 1.2 m/s, slightly off centre, no gravity. Before the fix they passed into each other (centre gap −1.48 m after 24 frames); now they are 1.7 m apart and moving away.
- New test `meeting_cloths_has_its_own_switch` (physics) and `physics_cloth_meeting` (core: undo, save as its own scene feature only when Meet Cloths differs from Push Bodies, older files).
- Dropped idea: splitting each hit by the two cloths' masses. Together with the other two changes it made the five-ball test fly apart at frame 10.
