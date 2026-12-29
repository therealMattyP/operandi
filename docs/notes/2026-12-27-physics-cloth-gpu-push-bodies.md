## What's new

- **Cloth with Push Bodies on steps on the graphics card again.** With Compute on Graphics Card, a VBD cloth that collided went to the CPU whenever Push Bodies was on, which it is by default, though it touched only colliders. Now it steps on the card unless a body it could push is in reach, or liquid, sand or another cloth meets it that frame.

## Build log

- `fits_card` (`cloth_world_gpu.rs`) no longer rules out `push_bodies && collide`; the check in `ClothWorld::step` already sends a frame to the CPU when something there needs it.
- Test: `push_bodies_with_only_colliders_in_reach_steps_on_the_card` (`cloth_gpu_tests.rs`), failing without the fix.
