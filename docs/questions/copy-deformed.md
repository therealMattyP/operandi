# Cut and Copy on a deformed mesh (CPD-01..33)

- **CPD-Q01 (open).** A morph that is only picked in the Vertex Maps list
  shows in the views but no Morph Influence applies it. Does Copy take the
  morphed points? Until it's measured, Copy takes the stored points of a
  mesh without a Mesh Stack, as before (`commands/clipboard/shown_shape.rs`,
  2026-12-27).
- **CPD-Q02 (open).** A mesh moved by a constraint: does Copy keep the place
  it is shown at? Until then Copy and Paste both use the item's own
  transform, as before.
- **CPD-Q03 (open).** Cut on a mesh bound to joints (joint chains weren't
  measured). Cut stays refused there until Edit Base Mesh is on, as before.
- **CPD-Q04 (open).** A rigid body whose shape the simulation changed: Copy
  still takes its stored shape. Only cloth and soft bodies are covered.
