## What's new

- **Light Linking** reaches a **Replicator**'s copies: they are lit, or left
  out, along with the mesh they are made from.

## Build log

- A Replicator's copy takes its prototype's light set (#3246, branch
  replicator-light-linking), a Shader's own light linking included.
  `operandi-cycles` `scene_meshes_of`, `link_sets`. Copies no longer use up
  light sets of their own (Cycles has 64). Test:
  `copies_are_linked_to_lights_as_their_prototype`.
