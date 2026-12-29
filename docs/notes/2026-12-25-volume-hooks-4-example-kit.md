## What's new

- New example kit **Procedural Volume** (`examples/kits/procedural_volume`):
  a noise cloud in a sphere with a panel for resolution (64/128/256),
  radius, noise scale and time offset. It recomputes on every change and
  shows the result in a VDB Volume item.

## Build log

- Example kit for the volume hooks (API 2, MIT; branch
  volume-hooks-4-example-kit). Uses numpy when the kit's Python can import
  it, plain Python otherwise (about 580 ms at 64³). Listed in
  `docs/KITS.md` and `kit_compatibility.rs`; headless test in
  `tests_volume.rs`. Timed in a QA build: 65 ms per slider step at 64³,
  300 ms at 128³, 1.9 s at 256³, almost all in computing the cloud.
