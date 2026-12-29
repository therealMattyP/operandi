## What's new

- A **Node Material**'s textures keep their **Scale** in Cycles renders. A
  higher Scale made the pattern bigger instead of finer, so a render didn't
  match the 3D view. Gradient, Noise and Wave textures also keep their
  **Type**, and pictures their **Projection**.

## Build log

- Cycles texture nodes start with its own texture mapping sockets, which
  share the names Scale, Type and Projection with the real inputs, and
  `find_socket` in `operandi_cycles.cpp` took the first match (branch
  graph-texture-scale). Test: `a_textures_scale_and_type_reach_the_texture`.
  Changes the Cycles library, so rerun `scripts/build-cycles.sh`; the ABI
  number stays 51. Looks of scenes with these graphs change to match the 3D
  view.
