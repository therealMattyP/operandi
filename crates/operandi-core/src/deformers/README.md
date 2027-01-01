# `deformers/`: falloffs, Deform tab tools and Tweak (core)

Point-moving tools and the weight fields that shape them: the falloffs
(Linear, Radial, Soft Selection, Screen, Noise, Path ...), the Deform tab
presets (Soft Move, Shear, Twist, Taper ...), Bend, the Deform "finish"
tools (Jitter, Quantize, Align, Relax), smoothing, Poly Haul and Tweak.

The item-level deformers that live in the Mesh Stack (Bend, Lattice,
Cage ...) are in [`meshops/`](../meshops/README.md); this folder is the
interactive-tool side.

## Start here

- `falloff.rs`: the one active weight field. Every falloff answers "how
  much does this point move", and transforms, Bevel and others scale by it.
  The other `falloff_*.rs` files each add a family of falloff kinds;
  one from a kit is `Falloff::Kit` (`kits/kit_falloffs.rs`).
- `deform.rs`: the Deform tab presets (transform + falloff).
- `bend.rs`: Bend (`xfrm.bend`).
- `bend_box.rs`: DForm (`operandi.bendBox`, a pilot); `bend_rings.rs`: size and
  twist along it; `deform_box.rs`: the box it works in.
- `deform_finish.rs`: Jitter, Quantize, Radial and Linear Align, Relax.
  `radial_align_surface.rs`: Radial Align's Keep Curve.
- `tweak.rs`: Tweak (key T), grab an element under the pointer without
  selecting it. `tweak_maps.rs`: what it does to normal and morph maps.
- `poly_haul.rs`, `poly_haul_modes.rs`: Poly Haul and its modes.
- `smooth_step.rs`: what one iteration of Smooth does to each point;
  `smooth_preserve.rs`: its Preserve Volume.
- `laplacian_smooth.rs`, `heat_weight.rs`: Curvature Flow smoothing and
  Heat Weight maps (both Operandi's own additions).

## How it fits

A falloff is a shared tool layer. The tool card
([`tools/tool_card.rs`](../tools/README.md)) says which tools use it, and
the editor's context (`editor/context.rs`) hands the active falloff to the
live tool. The app's [`deformers/`](../../../operandi-app/src/deformers/README.md)
draws the Deform tab and falloff handles.

## Testing

- `tests/falloff*.rs` (one per batch), `bend*.rs`, `deform_presets.rs`,
  `deform_finish.rs`, `tweak_oracles.rs`, `poly_haul_*`,
  `smooth_curvature_flow.rs`.
- `scripts/check-fast.sh falloff`.

## Gotchas

- Tool falloff settings are runtime context. A stack with Shape Curve is also saved so its keys can be reopened. Their undo snapshots live
  in `editor/falloff_history.rs`. Mesh Stack falloffs are stored with the
  scene and use ordinary scene history.

- Screen-space falloffs (Screen, Lasso, Airbrush) depend on the view, so
  their weights need the camera from the app.
- Falloff spec IDs are FO-xx; grep them to find code and tests together.
