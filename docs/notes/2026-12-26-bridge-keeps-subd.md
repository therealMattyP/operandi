## What's new

- **Bridge** between subdivision polygons makes subdivision polygons of the
  same kind (Subdivision or Catmull-Clark). If the polygons you join are
  normal or mixed, the bridge is made of normal polygons.

## Build log

- Jason's rule, 2026-12-26 (branch bridge-keeps-subd). The new polygons'
  kind came from a neighbour of the first section, and was always a normal
  polygon in Edge mode. `edges/bridge.rs` `bridged_kind` now reads all the
  joined polygons; the edge bridge, the Mesh Stack step and the polygon to
  curve bridge share it. Tests: `bridge_kind.rs`. Not hand-checked.
