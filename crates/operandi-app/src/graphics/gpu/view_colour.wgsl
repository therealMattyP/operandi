// Viewport colour management (view_colour.rs): the Advanced fill's last
// step before dithering. `look.colour.x`: 0 sRGB (as drawn), 1 Linear,
// 2 OCIO through the baked table.
@group(2) @binding({binding}) var<storage, read> colour_lut: array<vec4<f32>>;
const VIEW_LUT_SIZE: u32 = {size};
fn view_srgb_decode(e: vec3<f32>) -> vec3<f32> {
  return select(pow((e + 0.055) / 1.055, vec3<f32>(2.4)), e / 12.92, e <= vec3<f32>(0.04045));
}
fn view_lut_at(i: vec3<u32>) -> vec3<f32> {
  return colour_lut[(i.z * VIEW_LUT_SIZE + i.y) * VIEW_LUT_SIZE + i.x].rgb;
}
// Trilinear lookup. The table is indexed by the sRGB-encoded value, so
// its grid is finer in the darks, where the display transforms bend most.
fn view_lut(e: vec3<f32>) -> vec3<f32> {
  let p = e * f32(VIEW_LUT_SIZE - 1u);
  let i = min(vec3<u32>(floor(p)), vec3<u32>(VIEW_LUT_SIZE - 2u));
  let f = p - vec3<f32>(i);
  let c00 = mix(view_lut_at(i), view_lut_at(i + vec3<u32>(1u, 0u, 0u)), f.x);
  let c10 = mix(view_lut_at(i + vec3<u32>(0u, 1u, 0u)), view_lut_at(i + vec3<u32>(1u, 1u, 0u)), f.x);
  let c01 = mix(view_lut_at(i + vec3<u32>(0u, 0u, 1u)), view_lut_at(i + vec3<u32>(1u, 0u, 1u)), f.x);
  let c11 = mix(view_lut_at(i + vec3<u32>(0u, 1u, 1u)), view_lut_at(i + vec3<u32>(1u, 1u, 1u)), f.x);
  return mix(mix(c00, c10, f.y), mix(c01, c11, f.y), f.z);
}
fn view_colour(rgb: vec3<f32>) -> vec3<f32> {
  let mode = look.colour.x;
  if (mode < 0.5) { return rgb; }
  let e = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
  if (mode < 1.5) { return view_srgb_decode(e); }
  // No table (not made yet, or dropped for memory): draw as sRGB.
  if (arrayLength(&colour_lut) < VIEW_LUT_SIZE * VIEW_LUT_SIZE * VIEW_LUT_SIZE) { return rgb; }
  return clamp(view_lut(e), vec3<f32>(0.0), vec3<f32>(1.0));
}
