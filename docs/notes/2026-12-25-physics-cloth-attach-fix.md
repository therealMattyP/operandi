## What's new

- **Leaves on a lettuce core no longer fly off.** Cloths attached to a Dynamic body now fall and move with it. Two things threw them off. A cloth attached to a body another cloth had just moved jumped onto it at the start of the next frame and pulled the body round. Leaves rooted inside the core were pushed out of it and out of each other, and the attachment dragged the core after them. A cloth now doesn't collide with a body it is attached to, and cloths attached to the same body don't collide with each other. A lettuce with many leaves also lands and stays down now: each leaf moved the core as if it hung there alone, so together they threw it 70 m up. Each cloth now moves a shared body by its share.

## Build log

- New tests `leaves_tied_to_one_falling_core_fall_with_it` (2.4 m/s off the core at frame 4 before, 0.06 m/s now) and `leaves_touching_their_core_dont_push_it_away` (7 m/s at frame 2 before, under 0.1 m/s now; the run ran out of memory before) and `a_lettuce_lands_and_settles` (ten leaves; the core flew up after landing before, now it stays at 3 cm).
