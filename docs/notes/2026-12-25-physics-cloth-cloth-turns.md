## What's new

- **Soft balls thrown at each other no longer blow up.** Cloths with **Push Bodies** that meet each other now step the frame in slices, as cloth and sand do. Before, each cloth felt the other's push a whole frame late, so every hit gave pressurised balls more energy than it took. Three frames after they touched they passed into each other and turned inside out.

## Build log

- New test `soft_balls_thrown_at_each_other_hold` (five balls, as in the showcase scene). Without the slices a ball flies apart at frame 10; with them all keep their volume within 1 % for 72 frames in the showcase probe.
