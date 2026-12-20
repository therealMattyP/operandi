# operandi-paint

Paintable images for 3D painting: pixel buffers at their own bit depth,
the image commands' pixel work (invert, clear, resize, flatten), blend
modes, tiles, and reading and writing image files, Photoshop documents
included (through the vendored `vendor/craft-psd`).

- `src/image.rs`, `tile.rs`, `blend.rs`, `io.rs`, `psd.rs`.
- Nothing here knows about scenes or the shader tree; core's
  [`painting/`](../operandi-core/src/painting/README.md) ties images to them.
- Always linked (painting has no feature switch since 2026-12-11).
- Tests are unit tests in each file; `scripts/check-fast.sh` runs them
  when this crate changed.
