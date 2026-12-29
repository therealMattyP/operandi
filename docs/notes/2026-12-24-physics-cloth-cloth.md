## What's new

- **Two cloths push each other.** With **Push Bodies** on both, a sheet dropped on a hammock lies on it and weighs it down, and a flag can't pass through a curtain.

## Build log

- Cloth ↔ cloth coupling (branch physics-cloth-cloth). Each cloth meets the others where the frame before left them, held still: a point whose move crosses one of their triangles stops on its side, one closer than twice its Thickness goes out to that, with friction, and keeps no speed from being put out (`cloth_cloth.rs`, `ClothWalls::keep_apart`). The momentum goes to the other cloth's points, which take it the next frame laden as with sand; it waits in the solver values `pushedX/Y/Z`, so resume is exact. Points that end on the wrong side of another cloth go back. A push from below carries no weight in the laden mass (`cloth_grains.rs`). Tests: `cloth_cloth_tests.rs` (3). Not yet: ropes, the push a frame late, a GUI pass.
