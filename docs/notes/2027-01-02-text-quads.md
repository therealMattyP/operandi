## What's new

- **Text** and **Rich Text** have **Quads**: letters made only of
  four-sided polygons, as few as it can, joined so each letter bevels and
  smooths as one piece. Solid letters get matching sides. It's off to
  begin with, so your existing text looks the same.

## Build log

- Quads on Text, its Mesh Stack step and Rich Text (#3108, the maintainer's
  go, 2027-01-02, branch text-quads). Our own extra, not a measured rule.
  The engine, `geometry/quad_fill.rs`, fills any flat outlines with holes
  and knows nothing about text, so closed curves could use it later:
  triangles, then the cheapest set of small all-quad tiles over them, then
  new outline points where triangles are left, and only then a split of
  every polygon (about four times as many). Tests: `tests/text_quads.rs`
  and the ones in `quad_fill.rs`.
- All keyboard characters in Ubuntu Light, DejaVu Sans (and Bold) and Lora
  fill without the last resort, at 5 to 20% more quads than the fewest
  their outline points allow. About 3% of DejaVu's other signs need it.
- A glyph takes 5 to 70 ms once, then comes from a cache.
- An outline that sticks out of another (the cedilla of Ç in some fonts) is
  filled as a shape of its own with Quads on. With Quads off it is still
  taken for a hole, as before.
