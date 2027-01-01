## What's new

- **Screw** builds clean quad topology with UVs, and its resolution can be set freely: **Resolution > Custom** gives **Segments**, **Flank Points** and **Head Detail**, and **Thread Model** (Helix, Rings, Plain) and **Caps** (Quads, N-Gon, Triangle Fan) work at every resolution, down to low poly parts of a few hundred polygons.
- **Screw** has 10 more heads (slotted cheese, pan, countersunk and raised countersunk; Pozidriv pan and countersunk; hex flange bolt; low head and flange button head hex socket; drywall screw), 6 more parts (thin, square, flange, nylon insert and acorn nuts, spring lock washer), the sizes M16, M20, ST2.2, ST5.5, ST6.3 and wood screws W3.0 to W6.0, and a **Thread Length** for partly threaded screws.
- **Screw** also makes carriage bolts (DIN 603, with the square neck), hex socket shoulder screws (ISO 7379) and toothed lock washers (DIN 6798 A), and its Phillips and Pozidriv recesses have sloping wings.

## Build log

- Screw overhaul (branch screws-overhaul-2, on top of screws-split-builders). New files: `meshops/screw_fill.rs` (ring quads, halving bands, disc fill with a Coons grid patch, orientation), `screw_uv.rs` (charts, unwrap, packing), `screw_thread.rs` (thread body), `screw_shells.rs` (hex heads, nut shells, washers), `screw_nuts.rs` (nut and washer parts). The op's version is 2; old screws read unchanged values but rebuild with the new topology. Tests: `tests/meshop_screw.rs` (shape within 0.5 % of the kit's volume, closed, no n-gons, UVs without overlaps, every head, end, size and part).
- Not checked in the app yet: the GUI pass, subdivided looks, the new heads' drives at close range. The Phillips and Pozidriv wings slope up linearly to their tips (`screw_heads.rs` `wing_floor`); the real recess's exact angles aren't modelled. New: `screw_lock_washers.rs`, the square neck in `screw_parts.rs` `build_neck`, shoulders by `schulter_mm` in the catalog.
