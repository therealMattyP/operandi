## What's new

- **Cloth and sand push each other.** With **Push Bodies** on a cloth and on sand, snow, soil or jelly, the material lands on the cloth instead of falling through, and the cloth sags under it. A cloth dragged through a heap pushes the sand ahead.

## Build log

- Cloth ↔ MPM coupling (branch physics-cloth-sand-lockstep). A material point whose move goes through a cloth triangle stops on its side, and one resting on it leans on it, with Coulomb friction (`mpm_cloth.rs`, `ClothWalls::still`/`stop_with`/`touch` in `flip_cloth.rs`). The material meets the cloth where the frame before left it, held still; points that end on the wrong side go back (`MpmWorld::resettle`). The cloth takes the momentum in the same frame, each point laden by the mass the push holds up (`cloth_grains.rs`); without it a 13 kg heap on a 0.4 kg sheet blew through. Such a cloth stays off the graphics card. Tests: `cloth_sand_tests.rs` (5). Not yet: an XPBD cloth under a heap far heavier than the sheet keeps shaking (VBD rests), a fast clump lands too softly, ropes, the MPM GPU path with cloth, a GUI pass.
