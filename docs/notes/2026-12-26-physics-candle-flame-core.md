## What's new

- **Flame Core** on VDB Volumes and simulated fire: the hottest part of a fire can glow in a colour of its own, for a candle's blue base or a gas burner's inner cone. Set **Flame Core** and **Core Color** in the Fire section; it shows in the viewport and in Cycles renders.

## Build log

- `Volume::core` / `core_color` (`scene_items/volume.rs`), channels `vdbFlameCore`, `vdbCoreColor`, panel rows, scene feature `flame_core`. Viewport: `core` vec4 at the end of the volume uniform, smoothstep mix after the blackbody mix (`volume_gpu.rs`). Cycles: `OcVolume.fire_core_color`, `fire_core`, ABI 52, Map Range (smoothstep) and Mix Color in `volume_fire`. PHYS-Q80.
- Tests: `vdb_flame_core.rs` (channels, range check, saved version); `a_flame_core_turns_the_hottest_fire_its_colour` (viewport); a blue core case in the Cycles volume render test. The Cycles part is not built or run here (needs the Cycles library); the Mac merge check builds it.
