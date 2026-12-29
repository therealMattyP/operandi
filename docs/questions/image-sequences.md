# Image sequences: what the spec leaves open

Rules: `crates/operandi-core/src/render/image_sequence.rs`, spec
image-sequences-2026-12-24 (IMS).

- **IMS-Q01 (open).** Which file wins when `seq.1.png` and `seq.01.png` are
  both there? Until it's measured, the one written with more digits.
- **IMS-Q02 (open).** With Frame Hold Type Off, what shows for numbers before
  the first file that exists? Until it's measured, nothing, as for any other
  missing number (IMS-18).
- **IMS-Q03 (open).** What does Interlace do? It is left out.
- **IMS-Q04 (open).** How does LXO store Frame Hold Type Off and User, and a
  Frame Hold list with several entries? Reading sequences from LXO files
  isn't built: LXO import brings in no image layers at all yet.
