// The Checker's pictures (checker_pictures.rs). `look.glass.y`: 1 Numbered
// (uv_checker.rs), 2 and up a place in this buffer.
@group(2) @binding({binding}) var<storage, read> op_checker_pictures: array<u32>;
const OP_CHECKER_SIZE: i32 = {size};
const OP_CHECKER_LEVELS: i32 = {levels};
const OP_CHECKER_TEXELS: i32 = {texels};
// The colour at `uv` of the size `level` halvings down, blended between its
// four nearest pixels and repeating in every tile.
fn op_checker_level(place: i32, level: i32, uv: vec2<f32>) -> vec3<f32> {
  let n = OP_CHECKER_SIZE >> u32(level);
  // The sizes before this one: n0² + (n0/2)² + ...
  let start = place * OP_CHECKER_TEXELS + (4 * (OP_CHECKER_SIZE * OP_CHECKER_SIZE - n * n)) / 3;
  let p = vec2<f32>(uv.x - floor(uv.x), 1.0 - (uv.y - floor(uv.y))) * f32(n) - 0.5;
  let c = vec2<i32>(floor(p));
  let f = p - floor(p);
  let x = (vec2<i32>(c.x, c.x + 1) + n) % n;
  let y = (vec2<i32>(c.y, c.y + 1) + n) % n * n + start;
  let top = mix(unpack4x8unorm(op_checker_pictures[y.x + x.x]), unpack4x8unorm(op_checker_pictures[y.x + x.y]), f.x);
  let bottom = mix(unpack4x8unorm(op_checker_pictures[y.y + x.x]), unpack4x8unorm(op_checker_pictures[y.y + x.y]), f.x);
  return mix(top, bottom, f.y).rgb;
}
// The Checker's colour; `dx`, `dy`: how far the UVs move to the next pixel.
fn op_checker_shown(uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec3<f32> {
  let place = i32(look.glass.y + 0.5) - 2;
  // No picture, or no room for it on the card: Numbered.
  if (place < 0 || i32(arrayLength(&op_checker_pictures)) < (place + 1) * OP_CHECKER_TEXELS) {
    return op_checker(uv);
  }
  // Seen at a slant a pixel covers a long thin strip: between its length
  // and width, so it neither smears nor crawls.
  let step = vec2<f32>(length(dx), length(dy)) * f32(OP_CHECKER_SIZE);
  let wide = log2(max(max(step.x, step.y), 1.0));
  let narrow = log2(max(min(step.x, step.y), 1.0));
  let level = min(max((wide + narrow) * 0.5, wide - 2.0), f32(OP_CHECKER_LEVELS - 1));
  let below = i32(floor(level));
  let above = min(below + 1, OP_CHECKER_LEVELS - 1);
  return mix(op_checker_level(place, below, uv), op_checker_level(place, above, uv), fract(level));
}
