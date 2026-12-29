# Radial Sweep: material, part and smoothing of the new polygons

Measured 2026-12-24 with the tool: each new polygon takes the tags of the
face its profile edge belongs to; an edge several faces share takes the one
last in the polygon order; lines and curves give the defaults. This replaces
LT-28's "first selected source polygon". Curve Sweep always gives the
defaults, as built.

- **RST-Q01 (open).** Caps over several faces. The reference caps each
  selected face on its own, so two faces side by side get two caps, each with
  its face's tags. Operandi closes the outline round them with one cap, which
  takes the first face's tags. Edges picked from several faces weren't
  measured with caps; they do the same meanwhile
  (`duplicate_sweep.rs`, 2026-12-24).
- **RST-Q02 (open).** Radial Sweep as a mesh operation wasn't measured. It
  runs the tool's engine, so it follows the same rule meanwhile.
- **RST-Q03 (open).** Whether a swept edge passes on its hard edge setting.
  It doesn't here.
