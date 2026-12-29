# Default Texture Map name

The preference is Operandi's own way to name the map; a tester uses it for the
same "always the default map" they know from Modo (#2831). Our own choices:

- **DTM-Q01 (built 2026-12-29).** A mesh that has "Texture" but not the name
  set in Preferences: Curve Extrude, Radial Sweep, filled curves and Project
  make the map with the set name, as new shapes do. Edge Extend keeps writing
  the mesh's first map.
- **DTM-Q02 (built 2026-12-29).** Mesh Stack steps ignore the preference when
  they run (PRIM-OP-Q03). A new step starts with the set name only when its
  mesh has that map and no "Texture"; otherwise it starts with "Texture", the
  name the shape steps make.
- **DTM-Q03 (open).** Imported files, starter meshes and presets still name
  their map "Texture".
