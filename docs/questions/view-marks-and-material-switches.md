# Show Pivots, Show Centers, Use Shader Tree, Use Texture

- **GS-Q44a (open).** Marks behind a mesh show paler in the reference. Ours
  draw at full strength on top, as in Pivot and Center mode.
- **GS-Q45a (open).** The exact grey with Use Shader Tree off wasn't read.
  Ours is the display styles' own neutral grey (`display_shading.rs`).
- **GS-Q45b (open).** With Use Shader Tree off, does displacement stop too?
  Ours does, since the material makes it.
