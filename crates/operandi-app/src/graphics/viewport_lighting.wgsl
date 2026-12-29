// One header row, six rows per light, five per shadow projection, then
// the photometric lights' IES tables (viewport_ies.rs).
@group(2) @binding(0) var<storage, read> viewport_lights: array<vec4<f32>>;
@group(2) @binding(1) var shadow_map: texture_depth_2d_array;
@group(2) @binding(2) var shadow_cmp: sampler_comparison;

fn shadow_record(layer: u32) -> u32 {
  return 1u + 6u * u32(viewport_lights[0].x) + 5u * layer;
}

fn shadow_texel(layer: u32, p: vec3<f32>, n: vec3<f32>) -> f32 {
  let i = shadow_record(layer);
  let m = mat4x4<f32>(viewport_lights[i], viewport_lights[i+1u], viewport_lights[i+2u], viewport_lights[i+3u]);
  let params = viewport_lights[i+4u];
  let distance = select(1.0, max((m * vec4<f32>(p, 1.0)).w, 0.0), params.z > 0.5);
  let clip = m * vec4<f32>(p + n * params.y * distance, 1.0);
  if (clip.w <= 0.0) { return 1.0; }
  let q = clip.xyz / clip.w;
  let uv = vec2<f32>(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5);
  if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || q.z < 0.0 || q.z > 1.0) { return 1.0; }
  // The caster pass applies raster depth bias as well as the receiver's
  // normal offset. Compare in projected depth, including local lights.
  if (look.advanced_effects.y < 0.5) {
    let size = vec2<i32>(textureDimensions(shadow_map));
    let at = clamp(vec2<i32>(uv * vec2<f32>(size)), vec2<i32>(0), size - 1);
    return select(0.0, 1.0, q.z <= textureLoad(shadow_map, at, i32(layer), 0));
  }
  var sum = 0.0;
  for (var x = -1; x <= 1; x++) {
    for (var y = -1; y <= 1; y++) {
      let offset = vec2<f32>(f32(x), f32(y)) * viewport_lights[0].y;
      sum += textureSampleCompareLevel(shadow_map, shadow_cmp, uv + offset, i32(layer), q.z);
    }
  }
  return sum / 9.0;
}

fn cube_face(d: vec3<f32>) -> u32 {
  let a = abs(d);
  if (a.x >= max(a.y, a.z)) { return select(0u, 1u, d.x < 0.0); }
  if (a.y >= a.z) { return select(2u, 3u, d.y < 0.0); }
  return select(4u, 5u, d.z < 0.0);
}

fn light_visibility(origin: vec4<f32>, maps: vec2<f32>, p: vec3<f32>, n: vec3<f32>) -> f32 {
  let first = u32(maps.x);
  let count = u32(maps.y);
  if (count == 0u) { return 1.0; }
  if (count == 1u) { return shadow_texel(first, p, n); }
  if (origin.w > 0.5) { return shadow_texel(first + cube_face(p - origin.xyz), p, n); }
  let depth = dot(p - cam.eye.xyz, cam.forward.xyz);
  for (var i = 0u; i + 1u < count; i++) {
    let layer = first + i;
    let split = viewport_lights[shadow_record(layer) + 4u].x;
    if (depth <= split) {
      let end = viewport_lights[shadow_record(layer + 1u) + 4u].x;
      let blend = smoothstep(split - max((end - split) * 0.05, 1e-6), split, depth);
      let lit = shadow_texel(layer, p, n);
      if (blend > 0.0) { return mix(lit, shadow_texel(layer + 1u, p, n), blend); }
      return lit;
    }
  }
  return shadow_texel(first + count - 1u, p, n);
}

// An IES table at row `at`: a header (vertical and horizontal counts),
// then candela over peak, four per row, horizontal angle major.
fn ies_entry(at: u32, k: u32) -> f32 {
  return viewport_lights[at + 1u + k / 4u][k % 4u];
}

// A photometric light's share toward `d` (unit, away from the light).
// Vertical angles run every degree from `down` (the light's -Z) to
// straight up. Horizontal angles as Cycles reads them (svm_node_ies):
// atan2(x, y) + 180°, so 0° lies along local -Y and 90° along local -X.
fn viewport_ies(at: u32, d: vec3<f32>, down: vec3<f32>, x: vec3<f32>) -> f32 {
  let counts = viewport_lights[at].xy;
  let nv = u32(counts.x);
  let nh = max(u32(counts.y), 1u);
  let y = cross(-down, x);
  let v = acos(clamp(dot(d, down), -1.0, 1.0)) * (f32(nv - 1u) / 3.141592654);
  let v0 = min(u32(v), nv - 2u);
  let tv = clamp(v - f32(v0), 0.0, 1.0);
  let turn = atan2(dot(d, x), dot(d, y)) / 6.283185307 + 0.5;
  let h = (turn - floor(turn)) * f32(nh);
  let h0 = min(u32(h), nh - 1u);
  let h1 = (h0 + 1u) % nh;
  let th = h - f32(h0);
  let a = mix(ies_entry(at, h0 * nv + v0), ies_entry(at, h0 * nv + v0 + 1u), tv);
  let b = mix(ies_entry(at, h1 * nv + v0), ies_entry(at, h1 * nv + v0 + 1u), tv);
  return mix(a, b, th);
}

// Direction and irradiance scale from a point on this emitter.
fn viewport_light_ray(i: u32, p: vec3<f32>, uv: vec2<f32>) -> vec4<f32> {
  let origin = viewport_lights[i];
  let facing = viewport_lights[i+1u];
  let colour = viewport_lights[i+2u];
  let u = viewport_lights[i+3u];
  let w = viewport_lights[i+4u];
  if (origin.w == 0.0) { return vec4<f32>(-facing.xyz, 1.0); }
  let area_offset = select(w.xyz * uv.y, vec3<f32>(0.0), origin.w == 4.0);
  let delta = origin.xyz + u.xyz * uv.x + area_offset - p;
  let d2 = dot(delta, delta);
  if (d2 <= 1e-8) { return vec4<f32>(0.0); }
  let l = delta * inverseSqrt(d2);
  var attenuation = pow(d2, -0.5 * facing.w);
  let cosine = -dot(l, facing.xyz);
  if (origin.w == 2.0) {
    if (cosine <= colour.w) { return vec4<f32>(0.0); }
    if (u.w > colour.w) { attenuation *= smoothstep(colour.w, u.w, cosine); }
  }
  if (origin.w <= 2.0 && w.w > 0.5) {
    attenuation *= viewport_ies(u32(w.w), -l, facing.xyz, w.xyz);
  }
  if (origin.w == 3.0) {
    let area = 4.0 * length(cross(u.xyz, w.xyz)) * select(1.0, 0.785398163, w.w > 0.5);
    attenuation *= area * max(cosine, 0.0);
  }
  if (origin.w == 4.0) {
    // A tube's projected area is its side-on rectangle times the sine
    // of the angle to its axis. The two ends are dark.
    let projected = length(cross(normalize(u.xyz + vec3<f32>(1e-12)), l));
    attenuation *= 4.0 * length(cross(u.xyz, w.xyz)) * projected;
  }
  return vec4<f32>(l, attenuation);
}

fn viewport_glass_specular(p: vec3<f32>, n: vec3<f32>, v: vec3<f32>, shine: f32, strength: f32) -> vec3<f32> {
  var specular = vec3<f32>(0.0);
  for (var j = 0u; j < u32(viewport_lights[0].x); j++) {
    let i = 1u + 6u * j;
    let ray = viewport_light_ray(i, p, vec2<f32>(0.0));
    if (ray.w <= 0.0) { continue; }
    let h = normalize(ray.xyz + v + n * 0.0001);
    let highlight = pow(max(dot(n, h), 0.0), shine) * strength;
    specular += viewport_lights[i+2u].rgb * (highlight * ray.w * viewport_lights[i+5u].y);
  }
  return specular;
}

fn viewport_light_sample(i: u32, base: vec3<f32>, s: OpSurface, lobes: OpLobes, n: vec3<f32>, v: vec3<f32>, p: vec3<f32>, uv: vec2<f32>) -> vec3<f32> {
  let ray = viewport_light_ray(i, p, uv);
  if (ray.w <= 0.0) { return vec3<f32>(0.0); }
  let weights = viewport_lights[i+5u].xy;
  let radiance = viewport_lights[i+2u].rgb * ray.w;
  if (look.advanced.x < 1.5) {
    return basic_direct(base, s, n, v, ray.xyz, weights) * radiance;
  }
  return op_principled_direct(lobes, s, n, v, ray.xyz, weights) * radiance;
}

// Sample across the emitter. Integrating the same roughness-dependent
// BRDF used by punctual lights makes the highlight respond to both the
// emitter's angular size and the material's specular roughness.
fn viewport_direct_lights(base: vec3<f32>, s: OpSurface, lobes: OpLobes, n: vec3<f32>, v: vec3<f32>, p: vec3<f32>, shadows: bool) -> vec3<f32> {
  var sum = vec3<f32>(0.0);
  for (var j = 0u; j < u32(viewport_lights[0].x); j++) {
    let i = 1u + 6u * j;
    let origin = viewport_lights[i];
    var lit = 1.0;
    if (shadows) { lit = light_visibility(origin, viewport_lights[i+5u].zw, p, n); }
    if (lit <= 0.0) { continue; }
    var contribution = vec3<f32>(0.0);
    if (origin.w == 3.0 || origin.w == 4.0) {
      let count = max(1u, u32(look.advanced_effects.z));
      for (var k = 0u; k < count; k++) {
        let x = (f32(k) + 0.5) / f32(count);
        let y = fract(f32(reverseBits(k)) * 2.3283064365386963e-10 + 0.5 / f32(count));
        var uv = 2.0 * vec2<f32>(x, y) - 1.0;
        if (origin.w == 3.0 && viewport_lights[i+4u].w > 0.5) {
          let angle = 6.283185307 * y;
          uv = sqrt(x) * vec2<f32>(cos(angle), sin(angle));
        }
        if (count == 1u) { uv = vec2<f32>(0.0); }
        contribution += viewport_light_sample(i, base, s, lobes, n, v, p, uv);
      }
      contribution /= f32(count);
    } else {
      contribution = viewport_light_sample(i, base, s, lobes, n, v, p, vec2<f32>(0.0));
    }
    sum += contribution * lit;
  }
  return sum;
}
