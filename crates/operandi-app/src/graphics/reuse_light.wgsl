// Carries a live picture's light over to a new camera (reuse_light.rs).
//
// "Distance" is along the camera's view axis, in scene units; 0 marks a
// pixel the old picture can't fill. Light is linear; its alpha counts the
// pictures that went into it, up to `limits.x`.

struct Params {
  // The old camera's space to the new one's: rows, and the offset in w.
  row_x: vec4<f32>,
  row_y: vec4<f32>,
  row_z: vec4<f32>,
  // Half the view's width and height at distance 1: old camera, then new.
  lens: vec4<f32>,
  // The vertex grid laid over the old picture: columns, rows, texels apart.
  grid: vec4<u32>,
  // The view's size, the most a still picture's old pixel is worth, how
  // much the fresh one is worth (both in samples).
  view: vec4<f32>,
  // The most pictures a pixel counts (a clean one); 1 when there is recent
  // light (warp: when the old picture is the clean one); view
  // pixels per texel of the fresh picture.
  limits: vec4<f32>,
};
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var smooth_sampler: sampler;
// The old picture (warp), or the carried-over clean one.
@group(0) @binding(2) var old_light: texture_2d<f32>;
@group(0) @binding(3) var old_distance: texture_2d<f32>;
// The fresh picture, or the recent light.
@group(0) @binding(4) var new_light: texture_2d<f32>;
@group(0) @binding(5) var new_distance: texture_2d<f32>;

// Where nothing was hit: far enough that moving the camera only turns it.
const FAR: f32 = 1e7;
const NEAR: f32 = 1e-4;
// How far a warped surface may be off the old picture's own distance:
// more is the stretched skin between an edge and what lies behind it.
const SKIN: f32 = 0.03;
// Two distances of the same surface, seen at different pixel sizes.
const SAME: f32 = 0.1;
// Brighter light shows as white anyway; kept lower, one lucky bright
// sample can't outweigh its neighbours for long.
const BRIGHTEST: f32 = 1.5;
// An old pixel stretched over more new ones than this, any way, only
// smears.
const LEAST: f32 = 0.15;

struct Picture {
  @location(0) light: vec4<f32>,
  @location(1) distance: f32,
};
struct Full { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex fn full_view(@builtin(vertex_index) i: u32) -> Full {
  let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  return Full(vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0), vec2<f32>(xy.x, 1.0 - xy.y));
}

fn texel(uv: vec2<f32>, size: vec2<u32>) -> vec2<i32> {
  return vec2<i32>(clamp(uv * vec2<f32>(size), vec2<f32>(0.0), vec2<f32>(size) - 1.0));
}
fn distance_at(t: texture_2d<f32>, uv: vec2<f32>) -> f32 {
  return min(textureLoad(t, texel(uv, textureDimensions(t)), 0).r, FAR);
}
fn luminance(c: vec3<f32>) -> f32 {
  return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}
fn capped(c: vec3<f32>) -> vec3<f32> {
  return clamp(c, vec3<f32>(0.0), vec3<f32>(BRIGHTEST));
}

// ---- Warp: the old picture as a surface, seen from the new camera.

fn old_ray(uv: vec2<f32>) -> vec3<f32> {
  return vec3<f32>((uv.x * 2.0 - 1.0) * p.lens.x, (1.0 - uv.y * 2.0) * p.lens.y, 1.0);
}
struct Skin { @builtin(position) pos: vec4<f32>, @location(0) at: vec3<f32> };

@vertex fn warp_corner(@builtin(vertex_index) i: u32) -> Skin {
  let size = vec2<f32>(textureDimensions(old_distance));
  let cell = vec2<u32>(i % p.grid.x, i / p.grid.x);
  var uv = (vec2<f32>(cell * p.grid.z) + 0.5) / size;
  // The outer corners reach the picture's edges.
  uv = select(uv, vec2<f32>(0.0), cell == vec2<u32>(0u));
  uv = select(uv, vec2<f32>(1.0), cell == p.grid.xy - 1u);
  let d = distance_at(old_distance, uv);
  let at = vec4<f32>(old_ray(uv) * d, 1.0);
  let q = vec3<f32>(dot(p.row_x, at), dot(p.row_y, at), dot(p.row_z, at));
  // Depth is NEAR / distance: the nearest surface has the largest.
  return Skin(vec4<f32>(q.xy / p.lens.zw, NEAR, q.z), vec3<f32>(uv, 1.0) * d);
}
// The old light at `uv`, `d` away. Smooth edges have some of the nearer
// surface in the pixel beside it. Moved along with what lies behind, that
// would stay as a thin outline of where the edge was: take the light from
// a little further off.
fn light_behind_edges(uv: vec2<f32>, d: f32) -> vec4<f32> {
  let light = textureSampleLevel(old_light, smooth_sampler, uv, 0.0);
  if (p.limits.y < 0.5) { return light; }
  let step = 1.0 / vec2<f32>(textureDimensions(old_distance));
  var beside = false;
  var sum = vec4<f32>(0.0);
  var n = 0.0;
  for (var y = -1; y <= 1; y++) {
    for (var x = -1; x <= 1; x++) {
      let way = vec2<f32>(f32(x), f32(y)) * step;
      beside = beside || distance_at(old_distance, uv + way * 1.6) < d * (1.0 - SAME);
      let off = uv + way * 3.0;
      if (abs(distance_at(old_distance, off) - d) > SAME * d) { continue; }
      if (distance_at(old_distance, uv + way * 4.6) < d * (1.0 - SAME)) { continue; }
      sum += textureSampleLevel(old_light, smooth_sampler, off, 0.0);
      n += 1.0;
    }
  }
  if (!beside || n == 0.0) { return light; }
  return sum / n;
}
@fragment fn warp(in: Skin) -> Picture {
  // Linear on the surface: dividing gives the old picture's exact spot.
  let uv = in.at.xy / in.at.z;
  let d = distance_at(old_distance, uv);
  if (abs(d - in.at.z) > SKIN * min(d, in.at.z)) { discard; }
  // How many old pixels a new one gets, the way they are stretched most (a
  // side seen edge-on before).
  let size = vec2<f32>(textureDimensions(old_distance));
  let across = dpdx(in.at.xy / in.at.z) * size;
  let down = dpdy(in.at.xy / in.at.z) * size;
  let area = abs(across.x * down.y - across.y * down.x);
  let detail = area / max(max(length(across), length(down)), 1e-6);
  if (detail < LEAST) { discard; }
  let z = dot(p.row_z, vec4<f32>(old_ray(uv) * d, 1.0));
  if (z <= 0.0) { discard; }
  let light = light_behind_edges(uv, d);
  return Picture(vec4<f32>(light.rgb, light.a * clamp(detail, 0.0, 1.0)), z);
}

// ---- Recent light: each coarse, noisy picture adds a little.

@fragment fn gather(in: Full) -> Picture {
  let old = textureLoad(old_light, vec2<i32>(in.pos.xy), 0);
  let d = textureLoad(old_distance, vec2<i32>(in.pos.xy), 0).r;
  // Fresh blocks start at the view's corner; the last ones may pass its
  // edge, so go by pixels rather than by the picture's share.
  let at = in.uv * p.view.xy / p.limits.zw;
  let last = vec2<i32>(textureDimensions(new_light)) - 1;
  let centre = clamp(vec2<i32>(at), vec2<i32>(0), last);
  let here = min(textureLoad(new_distance, centre, 0).r, FAR);
  let nearest = capped(textureLoad(new_light, centre, 0).rgb);
  if (d <= 0.0) { return Picture(vec4<f32>(nearest, 1.0), here); }
  var sum = vec4<f32>(0.0);
  for (var y = -1; y <= 1; y++) {
    for (var x = -1; x <= 1; x++) {
      let t = clamp(centre + vec2<i32>(x, y), vec2<i32>(0), last);
      let z = min(textureLoad(new_distance, t, 0).r, FAR);
      if (abs(z - d) > SAME * min(z, d)) { continue; }
      let away = at - (vec2<f32>(t) + 0.5);
      let weight = exp(-1.5 * dot(away, away));
      sum += vec4<f32>(capped(textureLoad(new_light, t, 0).rgb) * weight, weight);
    }
  }
  if (sum.w <= 0.0) {
    // Only the camera moved, so what was seen is still there. It may be
    // thinner than a fresh block (a wire); or now hidden by something.
    if (here < d) { return Picture(vec4<f32>(nearest, 1.0), here); }
    return Picture(old, d);
  }
  // Never less than a few, or a stretched spot stays a block's noise.
  let count = clamp(old.a + 1.0, 2.0, p.limits.x);
  return Picture(vec4<f32>(mix(old.rgb, sum.rgb / sum.w, 1.0 / count), count), d);
}

// ---- Does the new light disagree with the old by more than its noise?

// 0 (no) to 1 (yes), from 5 x 5 spots `spread` view pixels apart.
fn changed(uv: vec2<f32>, d: f32, spread: vec2<f32>) -> f32 {
  var sum = 0.0;
  var square = 0.0;
  var level = 0.0;
  var n = 0.0;
  for (var y = -2; y <= 2; y++) {
    for (var x = -2; x <= 2; x++) {
      let spot = uv + vec2<f32>(f32(x), f32(y)) * spread / p.view.xy;
      if (any(spot < vec2<f32>(0.0)) || any(spot >= vec2<f32>(1.0))) { continue; }
      let a = distance_at(old_distance, spot);
      let b = distance_at(new_distance, spot);
      if (a <= 0.0 || abs(a - d) > SAME * d || abs(b - a) > SAME * min(a, b)) { continue; }
      let old = luminance(capped(textureSampleLevel(old_light, smooth_sampler, spot, 0.0).rgb));
      let off = luminance(capped(textureSampleLevel(new_light, smooth_sampler, spot, 0.0).rgb)) - old;
      sum += off;
      square += off * off;
      level += old;
      n += 1.0;
    }
  }
  if (n < 4.0) { return 0.0; }
  let mean = sum / n;
  let noise = sqrt(max(square / n - mean * mean, 0.0) / n);
  let least = 0.03 * level / n + 0.004;
  return smoothstep(1.5, 3.5, abs(mean) / (noise + least));
}

// ---- The moving picture: sharp old detail, lit by the recent light.

// Spots looked at for a change, in blocks of the fresh picture.
const SPREAD: f32 = 0.5;
// How many pictures' worth the recent light counts for in a still one.
const FILLER: f32 = 2.0;
@fragment fn compose(in: Full) -> Picture {
  let clean = textureLoad(old_light, vec2<i32>(in.pos.xy), 0);
  let d = textureLoad(old_distance, vec2<i32>(in.pos.xy), 0).r;
  if (p.limits.y < 0.5) { return Picture(clean, d); }
  let recent = textureSampleLevel(new_light, smooth_sampler, in.uv, 0.0);
  let here = distance_at(new_distance, in.uv);
  // Blurry next to the clean picture: a still picture soon does better.
  let filler = Picture(vec4<f32>(recent.rgb, min(recent.a, FILLER)), here);
  if (d <= 0.0) { return filler; }
  if (here < d * (1.0 - SAME)) {
    // Something nearer the old picture didn't know of, unless it is only
    // the coarser recent light's edge.
    let step = 1.0 / vec2<f32>(textureDimensions(new_distance));
    var agrees = false;
    for (var y = -1; y <= 1; y++) {
      for (var x = -1; x <= 1; x++) {
        let z = distance_at(new_distance, in.uv + vec2<f32>(f32(x), f32(y)) * step);
        agrees = agrees || abs(z - d) <= SAME * d;
      }
    }
    if (!agrees) { return filler; }
  }
  let sure = changed(in.uv, d, p.limits.zw * SPREAD);
  return Picture(mix(clean, filler.light, sure), d);
}

// ---- The still picture: fresh light takes over.

const STILL_SPREAD: f32 = 3.0;
// Where one surface ends before another, the old picture's edge is a hard
// one: worth only this many samples.
const EDGE_WORTH: f32 = 1.0;
@fragment fn settle(in: Full) -> Picture {
  let fresh = textureLoad(new_light, vec2<i32>(in.pos.xy), 0);
  let z = min(textureLoad(new_distance, vec2<i32>(in.pos.xy), 0).r, FAR);
  let old = textureLoad(old_light, vec2<i32>(in.pos.xy), 0);
  let d = textureLoad(old_distance, vec2<i32>(in.pos.xy), 0).r;
  let whole = vec4<f32>(fresh.rgb, p.limits.x);
  if (p.view.w >= p.view.z || d <= 0.0) { return Picture(whole, z); }
  // Old light no fresh pixel nearby has (a reflection that moved on) is
  // held to the nearest that one has. Noise makes this lenient, denoised
  // pictures strict.
  var low = fresh.rgb;
  var high = fresh.rgb;
  var edge = false;
  let last = vec2<i32>(textureDimensions(new_light)) - 1;
  for (var y = -1; y <= 1; y++) {
    for (var x = -1; x <= 1; x++) {
      let t = clamp(vec2<i32>(in.pos.xy) + vec2<i32>(x, y), vec2<i32>(0), last);
      let near = textureLoad(new_light, t, 0).rgb;
      let far = min(textureLoad(new_distance, t, 0).r, FAR);
      edge = edge || abs(far - z) > SAME * min(far, z);
      low = min(low, near);
      high = max(high, near);
    }
  }
  let slack = 0.02 * high + 0.002;
  let held = clamp(old.rgb, low - slack, high + slack);
  // Each counts for what it is worth, until the fresh one is enough.
  let sure = changed(in.uv, d, vec2<f32>(STILL_SPREAD));
  let known = min(old.a / p.limits.x, 1.0);
  var worth = p.view.z * pow(known, 4.0);
  if (edge) { worth = min(worth, EDGE_WORTH); }
  let keep = worth / (worth + p.view.w) * (1.0 - p.view.w / p.view.z) * (1.0 - sure);
  return Picture(vec4<f32>(mix(fresh.rgb, held, keep), p.limits.x), z);
}

// ---- The view: display colours, as the other live pictures come.

fn encoded(c: vec3<f32>) -> vec3<f32> {
  let v = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
  let curve = 1.055 * pow(max(v, vec3<f32>(1e-9)), vec3<f32>(1.0 / 2.4)) - 0.055;
  return select(curve, v * 12.92, v <= vec3<f32>(0.0031308));
}
@fragment fn show(in: Full) -> @location(0) vec4<f32> {
  let at = texel(in.uv, textureDimensions(new_light));
  // Moved on since the picture came, where that is known.
  if (p.limits.y > 0.5 && textureLoad(old_distance, at, 0).r > 0.0) {
    return vec4<f32>(encoded(textureLoad(old_light, at, 0).rgb), 1.0);
  }
  return vec4<f32>(encoded(textureLoad(new_light, at, 0).rgb), 1.0);
}
