//! Subdivision polygons drawn as patches on the graphics card
//! (docs/SUBD_GPU_DESIGN.md). The CPU keeps the patches' controls
//! (`subdivision::patches::PatchNet`); a vertex shader samples each patch
//! on its L × L grid every frame and hands the resident fill shader
//! (`fs_fill`) what a stored corner would give it, and the wire shader
//! strokes the cage edges along the patches' sides. About 12 bytes per
//! drawn triangle instead of the stored path's ~1 KB.
use crate::gpu_scene::PatchDraw;
use egui_wgpu::wgpu::{self, util::DeviceExt};
use operandi_core::subdivision::patches::PatchNet;
use std::sync::Arc;

/// The patch shaders, appended to the plain resident shader (gpu.rs
/// `WORLD_SHADER`): its `FillOut`, `Out`, `placed`, `project`, `edge_out`,
/// `highlight_*` and `twice` are reused.
// The patch shader reads `PATCH_LOOK` u32s per cage polygon.
const _: () = assert!(crate::gpu_scene::PATCH_LOOK == 6);
pub const PATCH_SHADER: &str = r#"
// subd_gpu.rs PatchInfo: the placement the patches are drawn at (item
// space → the space the resident geometry is built in) and its normal
// matrix; params = (level L, patches per instance, patches, first centre
// control); wire = the plain wire colour; more = (cage edges, flags: 1
// flipped, 2 a wire that never fades (`PatchNet::steady_wire`), first normal, cage edges per instance). "First normal" is 0 for curved
// patches; a Catmull-Clark surface's controls are its own points
// (subdivision::patches `polygonal`), drawn as they are, and each one's
// normal follows the controls in `p_controls`, from there.
struct PatchInfo { model: mat4x4<f32>, normal: mat4x4<f32>, params: vec4<u32>, wire: vec4<f32>, more: vec4<u32> };
@group(3) @binding(1) var<storage, read> p_controls: array<f32>;
@group(3) @binding(2) var<storage, read> p_ids: array<u32>;
@group(3) @binding(3) var<storage, read> p_owner: array<u32>;
@group(3) @binding(4) var<storage, read> p_looks: array<u32>;
@group(3) @binding(5) var<storage, read> p_wire: array<u32>;
@group(3) @binding(6) var<uniform> p_info: PatchInfo;
// The clusters left after culling (cull_fill / cull_wire), one per instance.
@group(3) @binding(7) var<storage, read> p_fill_shown: array<u32>;
@group(3) @binding(8) var<storage, read> p_wire_shown: array<u32>;
// Per wire record, the surface's normal on each side of its edge
// (subdivision::patches::PatchNet::wire_sides).
@group(3) @binding(9) var<storage, read> p_sides: array<u32>;
// Material programs: each patch's 3 × 3 UV grid. Each cage polygon's
// patches (start, end) follow the patches' owners in `p_owner`
// (`net_bytes`; one buffer fewer keeps the vertex stage under Metal's 16,
// gpu.rs `patch_scene_layout`).
@group(3) @binding(10) var<storage, read> p_uvs: array<vec2<f32>>;
fn p_block(f: u32, k: u32) -> u32 { return p_owner[p_info.params.z + 2u * f + k]; }
fn p_ctrl(i: u32) -> vec3<f32> {
  let k = 3u * i;
  return vec3<f32>(p_controls[k], p_controls[k + 1u], p_controls[k + 2u]);
}
fn p_bern(t: f32) -> vec3<f32> { let s = 1.0 - t; return vec3<f32>(s * s, 2.0 * t * s, t * t); }
fn p_dbern(t: f32) -> vec3<f32> { return vec3<f32>(-2.0 * (1.0 - t), 2.0 - 4.0 * t, 2.0 * t); }
fn p_unpack(c: u32) -> vec4<f32> { return unpack4x8unorm(c); }
// Control c[a][b] of patch `p`'s 3 × 3 grid, for sample g = 3a + b (a
// Catmull-Clark surface, whose samples are its controls): the patch's
// corners (0, 0) (2, 0) (2, 2) (0, 2), then its sides' (1, 0) (2, 1)
// (1, 2) (0, 1), and its own middle.
fn p_grid_control(p: u32, g: u32) -> u32 {
  if (g == 4u) { return p_info.params.w + p; }
  var slot = array<u32, 9>(0u, 7u, 3u, 4u, 0u, 6u, 1u, 5u, 2u);
  return p_ids[p * 8u + slot[g]];
}
// Sample (i, j) of a patch: vertex = patch-in-instance × (L+1)² + i (L+1) + j.
@vertex fn vs_patch_fill(@builtin(vertex_index) vi: u32, @builtin(instance_index) inst: u32) -> FillOut {
  var out: FillOut;
  let l = p_info.params.x;
  let side = l + 1u;
  let per = side * side;
  let p = p_fill_shown[inst] * p_info.params.y + vi / per;
  let culled = vec4<f32>(0.0, 0.0, 2.0, 1.0);
  if (p >= p_info.params.z) { out.position = culled; return out; }
  let look = p_owner[p] * 6u;
  let flags = p_looks[look + 2u];
  if ((flags & 1u) != 0u) { out.position = culled; return out; }
  let g = vi % per;
  let u = f32(g / side) / f32(l);
  let v = f32(g % side) / f32(l);
  // Controls c[a][b]: a along side 0 (corner 0 → 1), b toward corner 3.
  let b = p * 8u;
  var local: vec3<f32>;
  var n = vec3<f32>(0.0);
  if (p_info.more.z != 0u) {
    // A Catmull-Clark surface: the sample is control c[a][b] itself.
    let id = p_grid_control(p, g);
    local = p_ctrl(id);
    if ((flags & 2u) == 0u) {
      n = (p_info.normal * vec4<f32>(p_ctrl(p_info.more.z + id), 0.0)).xyz;
      if (length(n) > 0.0) { n = normalize(n); }
    }
  } else {
    let c00 = p_ctrl(p_ids[b]);
    let c20 = p_ctrl(p_ids[b + 1u]);
    let c22 = p_ctrl(p_ids[b + 2u]);
    let c02 = p_ctrl(p_ids[b + 3u]);
    let c10 = p_ctrl(p_ids[b + 4u]);
    let c21 = p_ctrl(p_ids[b + 5u]);
    let c12 = p_ctrl(p_ids[b + 6u]);
    let c01 = p_ctrl(p_ids[b + 7u]);
    let c11 = p_ctrl(p_info.params.w + p);
    let bu = p_bern(u); let bv = p_bern(v);
    let r0 = c00 * bv.x + c01 * bv.y + c02 * bv.z;
    let r1 = c10 * bv.x + c11 * bv.y + c12 * bv.z;
    let r2 = c20 * bv.x + c21 * bv.y + c22 * bv.z;
    local = r0 * bu.x + r1 * bu.y + r2 * bu.z;
    if ((flags & 2u) == 0u) {
      let du = p_dbern(u); let dv = p_dbern(v);
      let tu = r0 * du.x + r1 * du.y + r2 * du.z;
      let s0 = c00 * bu.x + c10 * bu.y + c20 * bu.z;
      let s1 = c01 * bu.x + c11 * bu.y + c21 * bu.z;
      let s2 = c02 * bu.x + c12 * bu.y + c22 * bu.z;
      let tv = s0 * dv.x + s1 * dv.y + s2 * dv.z;
      n = (p_info.normal * vec4<f32>(cross(tu, tv), 0.0)).xyz;
      if (length(n) > 0.0) { n = normalize(n); }
    }
  }
  out.normal = (place.n * vec4<f32>(n, 0.0)).xyz;
  out.color = p_unpack(p_looks[look]);
  out.map = p_unpack(p_looks[look + 1u]);
  out.uv = vec2<f32>(0.0);
  out.program = p_looks[look + 3u];
  // HT-5/HT-6 tints (gpu_scene.rs `Tint`): flat per cage polygon here.
  out.tint_w = p_unpack(p_looks[look + 4u]);
  out.tint_d = p_unpack(p_looks[look + 5u]);
  if (out.program != 0u) {
    // The patch's 3 × 3 UV grid (gpu_scene.rs `PatchDraw::uvs`), sampled
    // like the positions: a Catmull-Clark surface's sample is grid point
    // g itself, a Subdivision one's the Bézier sum (SUV-01, SDV-15).
    let base = p * 9u;
    if (p_info.more.z != 0u) {
      out.uv = p_uvs[base + g];
    } else {
      let bu = p_bern(u); let bv = p_bern(v);
      let r0 = p_uvs[base] * bv.x + p_uvs[base + 1u] * bv.y + p_uvs[base + 2u] * bv.z;
      let r1 = p_uvs[base + 3u] * bv.x + p_uvs[base + 4u] * bv.y + p_uvs[base + 5u] * bv.z;
      let r2 = p_uvs[base + 6u] * bv.x + p_uvs[base + 7u] * bv.y + p_uvs[base + 8u] * bv.z;
      out.uv = r0 * bu.x + r1 * bu.y + r2 * bu.z;
    }
  }
  // VM-Q11 on the subdivided surface: the Advanced style's live
  // displacement moves each sample along its surface normal, exactly as
  // the resident shader's `displaced` moves a stored corner (same space,
  // same rules: faceted samples, which have no normal, stay put).
  let built = displaced((p_info.model * vec4<f32>(local, 1.0)).xyz, n, out.color, out.uv, out.program);
  let w = placed(built);
  out.position = project(w);
  out.world = w;
  out.rel = eye_relative(w);
  out.local = (place.local * vec4<f32>(built, 1.0)).xyz;
  if (place.sel.x > 0.5) { out.color = mix(out.color, place.sel_fill, place.sel.w); out.map = vec4<f32>(out.map.rgb, 0.0); out.program = 0u; }
  return out;
}
fn p_curve(a: vec3<f32>, m: vec3<f32>, b: vec3<f32>, t: f32) -> vec3<f32> {
  let k = p_bern(t);
  return a * k.x + m * k.y + b * k.z;
}
// A packed side normal into the space the resident geometry is built in
// (zero stays zero: no polygon on that side).
fn p_side(packed: u32) -> vec4<f32> {
  let s = unpack4x8snorm(packed);
  var n = (p_info.normal * vec4<f32>(s.xyz, 0.0)).xyz;
  if (length(n) > 0.0) { n = normalize(n); }
  return vec4<f32>(n, s.w);
}
fn p_slope(a: vec3<f32>, m: vec3<f32>, b: vec3<f32>, t: f32) -> vec3<f32> {
  return (m - a) * (1.0 - t) + (b - m) * t;
}
// A cage edge's wire as one strip of 2L segments: point q of 2L+1 (two
// stroke corners each, one per side), the low half for q ≤ L. The stroke
// widens across the curve's direction on screen, as `edge_out` widens a
// straight stroke; it sits 0.2% nearer than its surface, the same way.
@vertex fn vs_patch_edge(@builtin(vertex_index) vi: u32, @builtin(instance_index) inst: u32) -> Out {
  var out: Out;
  let l = p_info.params.x;
  let per = 2u * (2u * l + 1u);
  let curve = p_wire_shown[inst] * p_info.more.w + vi / per;
  let culled = vec4<f32>(0.0, 0.0, 2.0, 1.0);
  if (curve >= p_info.more.x) { out.position = culled; return out; }
  let g = vi % per;
  let q = g / 2u;
  let side = select(-1.0, 1.0, (g & 1u) == 1u);
  let w = curve * 6u;
  let lo = p_ctrl(p_wire[w]);
  let h0 = p_ctrl(p_wire[w + 1u]);
  let mid = p_ctrl(p_wire[w + 2u]);
  let h1 = p_ctrl(p_wire[w + 3u]);
  let hi = p_ctrl(p_wire[w + 4u]);
  var p: vec3<f32>;
  var d: vec3<f32>;
  if (p_info.more.z != 0u) {
    // A Catmull-Clark surface: straight through the five points.
    if (q == 0u) { p = lo; d = h0 - lo; }
    else if (q == 1u) { p = h0; d = mid - lo; }
    else if (q == 2u) { p = mid; d = h1 - h0; }
    else if (q == 3u) { p = h1; d = hi - mid; }
    else { p = hi; d = hi - h1; }
  } else if (q < l) {
    let t = f32(q) / f32(l);
    p = p_curve(lo, h0, mid, t); d = p_slope(lo, h0, mid, t);
  } else if (q == l) {
    p = mid; d = (mid - h0) + (h1 - mid);
  } else {
    let t = f32(q - l) / f32(l);
    p = p_curve(mid, h1, hi, t); d = p_slope(mid, h1, hi, t);
  }
  let k = highlight_k(vec3<f32>(0.0, side, 0.0));
  var c = highlight_c(p_info.wire);
  out.color = c;
  if (k.z == 0.0) {
    if (look.mode.w > 1.5) { out.color = vec4<f32>(look.wire.rgb, c.a); }
    else if (look.plain.w > 0.5 && all(abs(c.rgb - look.plain.rgb) < vec3<f32>(0.006))) {
      out.color = vec4<f32>(look.inactive.rgb, c.a);
    }
    out.color.a = out.color.a * look.mode.z;
  }
  out.color.a = twice(out.color.a, f32(p_wire[w + 5u]));
  // Fade Wireframe on Small Polygons (gpu.rs edge_out_fading): by the
  // cage edge's length on screen (the stored path never fades a traced
  // cage edge, whose pieces are far shorter than it), keeping outline,
  // open and sharp edges (`kept`, from the normals on each side).
  if (place.sel.z > 0.5 && look.wire_fade.x > 0.5 && (p_info.more.y & 2u) == 0u) {
    let wlo = (p_info.model * vec4<f32>(lo, 1.0)).xyz;
    let whi = (p_info.model * vec4<f32>(hi, 1.0)).xyz;
    let s1 = p_side(p_sides[2u * curve]);
    let s2 = p_side(p_sides[2u * curve + 1u]);
    if (!kept(wlo, whi, s1, s2)) {
      let ea = project(placed(wlo));
      let eb = project(placed(whi));
      if (ea.w > 0.0 && eb.w > 0.0) {
        let len = length((eb.xy / eb.w - ea.xy / ea.w) * cam.view.xy * 0.5);
        let f = clamp((len - look.wire_fade.y) / (look.wire_fade.z - look.wire_fade.y), 0.0, 1.0);
        if (f <= 0.0) { out.position = culled; return out; }
        out.color.a = out.color.a * f;
      }
    }
  }
  let wp = placed((p_info.model * vec4<f32>(p, 1.0)).xyz);
  let wd = (place.m * (p_info.model * vec4<f32>(d, 0.0))).xyz;
  let cp = project(wp);
  if (cam.params.z > 0.5 && cp.w < cam.params.w) { out.position = culled; return out; }
  // The direction on screen: a short step along the curve, projected.
  let span = max(length(wd), 1e-20);
  let cq = project(wp + wd * (0.001 * max(cp.w, 1e-6) / span));
  let half = cam.view.xy * 0.5;
  let pa = cp.xy / cp.w * half;
  let pb = cq.xy / cq.w * half;
  var dir = pb - pa;
  if (length(dir) < 1e-12) { dir = vec2<f32>(1.0, 0.0); }
  dir = normalize(dir);
  let normal = vec2<f32>(-dir.y, dir.x);
  let width = select(cam.view.z, k.z, k.z > 0.0);
  out.stroke = wire_distance(width, side);
  let offset = normal * out.stroke.x / half;
  var clip = vec4<f32>(cp.xy + offset * cp.w, cp.z, cp.w);
  out.position = pulled(clip, 0.002, EDGE_PULL);
  return out;
}
"#;

/// The patches seen from the key light, into Advanced's shadow map (gpu.rs
/// `shadow_pass`), as `vs_patch_fill` places them. Group 0 is the light;
/// group 1 is the very patch group the views draw with (a layout doesn't
/// mind its index). Every cluster is drawn, in order: what the eye's
/// culling left isn't what the light sees.
pub const PATCH_SHADOW_SHADER: &str = r#"
struct Shadow { light: mat4x4<f32> };
@group(0) @binding(0) var<uniform> sh: Shadow;
struct Placement { m: mat4x4<f32>, n: mat4x4<f32> };
@group(1) @binding(0) var<uniform> place: Placement;
struct PatchInfo { model: mat4x4<f32>, normal: mat4x4<f32>, params: vec4<u32>, wire: vec4<f32>, more: vec4<u32> };
@group(1) @binding(1) var<storage, read> p_controls: array<f32>;
@group(1) @binding(2) var<storage, read> p_ids: array<u32>;
@group(1) @binding(3) var<storage, read> p_owner: array<u32>;
@group(1) @binding(4) var<storage, read> p_looks: array<u32>;
@group(1) @binding(6) var<uniform> p_info: PatchInfo;
fn p_ctrl(i: u32) -> vec3<f32> {
  let k = 3u * i;
  return vec3<f32>(p_controls[k], p_controls[k + 1u], p_controls[k + 2u]);
}
fn p_bern(t: f32) -> vec3<f32> { let s = 1.0 - t; return vec3<f32>(s * s, 2.0 * t * s, t * t); }
// As PATCH_SHADER's.
fn p_grid_control(p: u32, g: u32) -> u32 {
  if (g == 4u) { return p_info.params.w + p; }
  var slot = array<u32, 9>(0u, 7u, 3u, 4u, 0u, 6u, 1u, 5u, 2u);
  return p_ids[p * 8u + slot[g]];
}
struct Cast { position: vec4<f32>, program: u32 };
fn p_cast(vi: u32, inst: u32) -> Cast {
  var out: Cast;
  out.position = vec4<f32>(0.0, 0.0, 2.0, 1.0);
  out.program = 0u;
  let l = p_info.params.x;
  let side = l + 1u;
  let per = side * side;
  let p = inst * p_info.params.y + vi / per;
  if (p >= p_info.params.z) { return out; }
  let look = p_owner[p] * 6u;
  if ((p_looks[look + 2u] & 1u) != 0u) { return out; }
  let g = vi % per;
  let u = f32(g / side) / f32(l);
  let v = f32(g % side) / f32(l);
  let b = p * 8u;
  var local: vec3<f32>;
  if (p_info.more.z != 0u) {
    local = p_ctrl(p_grid_control(p, g));
  } else {
    let c00 = p_ctrl(p_ids[b]);
    let c20 = p_ctrl(p_ids[b + 1u]);
    let c22 = p_ctrl(p_ids[b + 2u]);
    let c02 = p_ctrl(p_ids[b + 3u]);
    let c10 = p_ctrl(p_ids[b + 4u]);
    let c21 = p_ctrl(p_ids[b + 5u]);
    let c12 = p_ctrl(p_ids[b + 6u]);
    let c01 = p_ctrl(p_ids[b + 7u]);
    let c11 = p_ctrl(p_info.params.w + p);
    let bu = p_bern(u); let bv = p_bern(v);
    let r0 = c00 * bv.x + c01 * bv.y + c02 * bv.z;
    let r1 = c10 * bv.x + c11 * bv.y + c12 * bv.z;
    let r2 = c20 * bv.x + c21 * bv.y + c22 * bv.z;
    local = r0 * bu.x + r1 * bu.y + r2 * bu.z;
  }
  out.position = sh.light * place.m * p_info.model * vec4<f32>(local, 1.0);
  out.program = p_looks[look + 3u];
  return out;
}
@vertex fn vs_patch_shadow(@builtin(vertex_index) vi: u32, @builtin(instance_index) inst: u32) -> @builtin(position) vec4<f32> {
  return p_cast(vi, inst).position;
}
// See-through casters, as gpu.rs `fs_shadow_clear`: leave out the share of
// texels that shows through.
@group(2) @binding(0) var<storage, read> op_clear: array<vec4<f32>>;
struct ClearOut { @builtin(position) position: vec4<f32>, @location(0) @interpolate(flat) program: u32 };
@vertex fn vs_patch_shadow_clear(@builtin(vertex_index) vi: u32, @builtin(instance_index) inst: u32) -> ClearOut {
  let k = p_cast(vi, inst);
  var out: ClearOut;
  out.position = k.position;
  out.program = k.program;
  return out;
}
@fragment fn fs_patch_shadow_clear(in: ClearOut) {
  let through = op_clear[in.program].w;
  let noise = fract(52.9829189 * fract(dot(floor(in.position.xy), vec2<f32>(0.06711056, 0.00583715))));
  if (noise < through) { discard; }
}
"#;

/// Culling (run before the view's passes): every cluster of patches, and
/// of wire records, whose normals all face away from the eye is left out
/// of the draws. The cluster's sphere holds its controls and its cone every
/// normal (subdivision::patches::Cluster), so the test is exact: back
/// faces are what the fill pipeline culls anyway. The wire is culled only
/// on a closed surface seen from outside its bounds (cull.flags.y), where
/// whatever faces away is hidden behind the near side.
pub const CULL_SHADER: &str = r#"
// eye: the eye in the item's own space (w = 1), or for an orthographic
// view the view direction (w = 0). counts = (fill clusters, wire clusters,
// fill indices, wire indices); flags = (cull fill, cull wire, -, -).
struct Cull { eye: vec4<f32>, counts: vec4<u32>, flags: vec4<u32> };
struct Cluster { centre: vec4<f32>, cone: vec4<f32> };
@group(0) @binding(0) var<uniform> cull: Cull;
@group(0) @binding(1) var<storage, read> fill_clusters: array<Cluster>;
@group(0) @binding(2) var<storage, read> wire_clusters: array<Cluster>;
@group(0) @binding(3) var<storage, read_write> fill_shown: array<u32>;
@group(0) @binding(4) var<storage, read_write> wire_shown: array<u32>;
// DrawIndexedIndirect: index count, instance count, first index, base
// vertex, first instance.
@group(0) @binding(5) var<storage, read_write> fill_args: array<atomic<u32>, 5>;
@group(0) @binding(6) var<storage, read_write> wire_args: array<atomic<u32>, 5>;
// Every point of the sphere sees every normal of the cone from behind:
// the angle from the axis to the eye ray plus the cone's half angle stays
// under 90°, with room for the radius.
fn faces_away(k: Cluster) -> bool {
  let cos_t = k.cone.w;
  if (cos_t <= 0.0) { return false; }
  var d = cull.eye.xyz;
  if (cull.eye.w > 0.5) { d = k.centre.xyz - cull.eye.xyz; }
  let len = length(d);
  if (len <= 0.0) { return false; }
  let cos_a = dot(k.cone.xyz, d) / len;
  if (cos_a <= 0.0) { return false; }
  let sin_a = sqrt(max(0.0, 1.0 - cos_a * cos_a));
  let sin_t = sqrt(max(0.0, 1.0 - cos_t * cos_t));
  let cos_sum = cos_a * cos_t - sin_a * sin_t;
  if (cos_sum <= 0.0) { return false; }
  if (cull.eye.w > 0.5) { return len * cos_sum > k.centre.w; }
  return true;
}
fn index_of(id: vec3<u32>, groups: vec3<u32>) -> u32 { return id.x + id.y * groups.x * 64u; }
@compute @workgroup_size(64) fn cull_fill(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
  let i = index_of(id, groups);
  if (i >= cull.counts.x) { return; }
  if (cull.flags.x == 0u || !faces_away(fill_clusters[i])) {
    fill_shown[atomicAdd(&fill_args[1], 1u)] = i;
  }
}
@compute @workgroup_size(64) fn cull_wire(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
  let i = index_of(id, groups);
  if (i >= cull.counts.y) { return; }
  if (cull.flags.y == 0u || !faces_away(wire_clusters[i])) {
    wire_shown[atomicAdd(&wire_args[1], 1u)] = i;
  }
}
"#;

thread_local! {
    /// Tests: draw Subdivision polygons the stored way instead of as
    /// patches, to compare pictures.
    static OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
#[cfg(test)]
pub fn set_off(off: bool) {
    OFF.with(|c| c.set(off));
}
/// Whether patches are in use (always in the app).
pub fn on() -> bool {
    !OFF.with(std::cell::Cell::get)
}

thread_local! {
    /// Tests: draw even small surfaces as patches.
    static MIN_PIECES: std::cell::Cell<u64> =
        const { std::cell::Cell::new(operandi_core::subdivision::PATCH_MIN_PIECES) };
}
#[cfg(test)]
pub fn set_min_pieces(n: u64) {
    MIN_PIECES.with(|c| c.set(n));
}
/// Smooth pieces from which a surface draws as patches.
pub fn min_pieces() -> u64 {
    MIN_PIECES.with(std::cell::Cell::get)
}

thread_local! {
    /// Tests: cull even a small item's clusters (0), as a big one's are.
    static SMALL: std::cell::Cell<u32> = const { std::cell::Cell::new(SMALL_CLUSTERS) };
}
#[cfg(test)]
pub fn set_small_clusters(n: u32) {
    SMALL.with(|c| c.set(n));
}

/// Patches drawn per instance: one cluster, about 192 grid samples, so
/// the vertex cache reuses each shared sample.
fn per_instance(level: u8) -> u32 {
    operandi_core::subdivision::patches::fill_per_cluster(level)
}

/// Cage edges drawn per instance: one wire cluster.
fn wires_per_instance(level: u8) -> u32 {
    operandi_core::subdivision::patches::wire_per_cluster(level)
}

/// Whether culling is on (tests compare pictures without it).
static CULLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
#[cfg(test)]
pub fn set_culling(on: bool) {
    CULLING.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The wire's index list for one instance: each edge's 2L segments as two
/// triangles over its strip of stroke corners.
fn wire_pattern(level: u8) -> Vec<u32> {
    let points = 2 * u32::from(level) + 1;
    let per = 2 * points;
    let mut out = Vec::new();
    for e in 0..wires_per_instance(level) {
        let base = e * per;
        for s in 0..points - 1 {
            let (a, b, c, d) = (
                base + 2 * s,
                base + 2 * s + 1,
                base + 2 * s + 2,
                base + 2 * s + 3,
            );
            out.extend([a, b, d, a, d, c]);
        }
    }
    out
}

/// The fill's index list for one instance: every patch's L × L quads as
/// two triangles each, wound and cut as the stored surface's polygon there
/// is (`Mesh::surface_triangles`: from its second corner to its fourth).
/// A bent quad cut the other way lies above or below by up to a pixel or
/// more, and Storm, whose picture's depth hides what is behind it, draws
/// the stored surface: the selection fill then showed square holes.
/// `polygonal`: a Catmull-Clark surface's patches (level 2), whose four
/// cells are the stored surface's own polygons, each starting at the
/// patch's corner.
fn index_pattern(level: u8, flip: bool, polygonal: bool) -> Vec<u32> {
    let l = u32::from(level);
    let side = l + 1;
    let per = side * side;
    let mut out = Vec::new();
    for q in 0..per_instance(level) {
        let base = q * per;
        for i in 0..l {
            for j in 0..l {
                let g = |a: u32, b: u32| base + a * side + b;
                let quad = [g(i, j), g(i + 1, j), g(i + 1, j + 1), g(i, j + 1)];
                // The stored polygon's first corner: the quad's first, or
                // the one that is the patch's corner.
                let from = match (polygonal, i, j) {
                    (false, ..) | (true, 0, 0) => 0,
                    (true, _, 0) => 1,
                    (true, 0, _) => 3,
                    (true, ..) => 2,
                };
                for t in [[3, 0, 1], [1, 2, 3]] {
                    let t = if flip { [t[0], t[2], t[1]] } else { t };
                    out.extend(t.map(|k| quad[(from + k) % 4]));
                }
            }
        }
    }
    out
}

/// The patch bind group layout (group 3 of the patch pipelines).
/// Whether the device can run the patch pipelines at all (Astra P6-006;
/// Jason 2026-11-22: the supported floor is Apple Silicon and GPUs that
/// meet wgpu's default limits, and below what patches need, subdivision
/// draws the ordinary way). The patch vertex stage binds eleven storage
/// buffers (the patch group's nine and the two material tables, for live
/// displacement) and the culling one six in compute; wgpu's defaults
/// allow eight per stage, so a device that only meets the defaults draws
/// without patches instead of failing to start.
pub fn supported(limits: &wgpu::Limits) -> bool {
    limits.max_storage_buffers_per_shader_stage >= VERTEX_STORAGE_BUFFERS
        && limits.max_bind_groups >= 4
}

/// Storage buffers the patch vertex stage binds (`supported`).
const VERTEX_STORAGE_BUFFERS: u32 = 11;

#[cfg(test)]
#[test]
fn patches_need_more_than_the_default_limits() {
    // A device at wgpu's defaults draws subdivision without patches.
    assert!(!supported(&wgpu::Limits::default()));
    let enough = wgpu::Limits {
        max_storage_buffers_per_shader_stage: 16,
        ..wgpu::Limits::default()
    };
    assert!(supported(&enough));
}

pub fn layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let uniform = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let storage = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Operandi patches"),
        entries: &[
            uniform(0),
            storage(1),
            storage(2),
            storage(3),
            storage(4),
            storage(5),
            uniform(6),
            storage(7),
            storage(8),
            storage(9),
            storage(10),
        ],
    })
}

/// The culling bind group layout (group 0 of the cull pipelines).
fn cull_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let read = wgpu::BufferBindingType::Storage { read_only: true };
    let write = wgpu::BufferBindingType::Storage { read_only: false };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Operandi patch culling"),
        entries: &[
            entry(0, wgpu::BufferBindingType::Uniform),
            entry(1, read),
            entry(2, read),
            entry(3, write),
            entry(4, write),
            entry(5, write),
            entry(6, write),
        ],
    })
}

#[cfg(test)]
thread_local! {
    pub(crate) static TEST_BUFFER_LIMIT: std::cell::Cell<u64> =
        const { std::cell::Cell::new(u64::MAX) };
}

/// Whether the device can hold `net`'s buffers (each under its binding
/// limit).
pub fn fits(device: &wgpu::Device, net: &PatchNet) -> bool {
    let limit = u64::from(device.limits().max_storage_buffer_binding_size)
        .min(device.limits().max_buffer_size);
    #[cfg(test)]
    let limit = limit.min(TEST_BUFFER_LIMIT.get());
    [
        (net.controls.len() + net.normals.len()) as u64 * 12,
        net.patches.len() as u64 * 32,
        (net.owner.len() + 2 * net.blocks.len()) as u64 * 4,
        net.wire.len() as u64 * 24,
    ]
    .iter()
    .all(|&b| b <= limit)
}

/// Clusters up to which an item's patches are drawn without the culling
/// pass, from a few shared buffers and two of its own (big-scene-perf,
/// 2026-11-29: a film set has thousands of small smooth meshes, and a
/// culling pass and twenty buffers for each cost more than they saved).
/// About 20,000 quads at level 2; the fill pipeline still culls back faces.
pub const SMALL_CLUSTERS: u32 = 4096;

/// A stretch of a buffer bound as one of the patch group's lists.
#[derive(Clone)]
struct Part {
    buffer: wgpu::Buffer,
    offset: u64,
    size: u64,
}
impl Part {
    fn whole(buffer: wgpu::Buffer) -> Self {
        Self {
            offset: 0,
            size: buffer.size(),
            buffer,
        }
    }
    fn binding(&self) -> wgpu::BindingResource<'_> {
        wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer: &self.buffer,
            offset: self.offset,
            size: std::num::NonZeroU64::new(self.size),
        })
    }
    fn write(&self, queue: &wgpu::Queue, at: u64, bytes: &[u8]) {
        queue.write_buffer(&self.buffer, self.offset + at, bytes);
    }
}

/// `lists` in one buffer, each starting where a storage binding may
/// (`align`) and at least 16 bytes long (a zero-length binding isn't
/// allowed).
fn packed(device: &wgpu::Device, label: &str, lists: &[&[u8]]) -> Vec<Part> {
    let align = u64::from(device.limits().min_storage_buffer_offset_alignment).max(4);
    let mut bytes: Vec<u8> = Vec::new();
    let mut ranges = Vec::with_capacity(lists.len());
    for list in lists {
        let start = (bytes.len() as u64).next_multiple_of(align);
        bytes.resize(start as usize, 0);
        bytes.extend_from_slice(list);
        let size = (list.len() as u64).max(16);
        bytes.resize((start + size) as usize, 0);
        ranges.push((start, size));
    }
    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: &bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    });
    ranges
        .into_iter()
        .map(|(offset, size)| Part {
            buffer: buffer.clone(),
            offset,
            size,
        })
        .collect()
}

/// What culling one item's clusters needs (`PatchGpu::cull`): the
/// clusters, the ones left this frame, the indirect draw arguments, the
/// eye uniform and their bind group.
struct Culling {
    fill_shown: wgpu::Buffer,
    wire_shown: wgpu::Buffer,
    fill_args: wgpu::Buffer,
    wire_args: wgpu::Buffer,
    cull: wgpu::Buffer,
    group: wgpu::BindGroup,
    fill_clusters: wgpu::Buffer,
    wire_clusters: wgpu::Buffer,
}

/// What a small item's net puts on the card, in one buffer: every item
/// showing that very net binds it (big-scene-perf, 2026-11-29: a film set
/// shows one mesh hundreds of times, and its patches were sent and kept
/// once per item). What an item adds, its looks, UVs and placement, stays
/// its own.
struct NetLists {
    /// The net the buffer holds.
    net: Arc<PatchNet>,
    /// Controls, patches, owners (then blocks), wire, wire sides.
    parts: [Part; 5],
}

impl NetLists {
    /// Upload `net`'s lists. Returns the bytes sent too.
    fn new(device: &wgpu::Device, net: &Arc<PatchNet>) -> (Arc<Self>, u64) {
        let lists = net_bytes(net);
        let sent = lists.iter().map(|l| l.len() as u64).sum();
        let parts = packed(
            device,
            "Operandi patches (small)",
            &lists.each_ref().map(|l| l.as_slice()),
        )
        .try_into()
        .unwrap_or_else(|_| unreachable!("five lists were packed"));
        let lists = Self {
            net: net.clone(),
            parts,
        };
        (Arc::new(lists), sent)
    }
}

/// `net`'s lists as the patch shader reads them: controls (then a
/// Catmull-Clark net's normals), patches, owners (then each cage
/// polygon's patches, start and end: `p_block`), wire, wire sides.
fn net_bytes(net: &PatchNet) -> [Vec<u8>; 5] {
    // Chunk by chunk, so no list of references to every control is made,
    // into one allocation of the right size: collecting the bytes through
    // an iterator, one at a time, was a fifth of a film set's opening
    // time. A Catmull-Clark net's normals follow its controls
    // (`info_bytes`).
    let controls = flat_of(
        net.controls
            .chunks()
            .iter()
            .chain(net.normals.chunks())
            .flat_map(|c| c.iter()),
        net.controls.len() + net.normals.len(),
        f32::to_le_bytes,
    );
    let sides = flat_of(
        net.wire_sides.iter(),
        net.wire_sides.len(),
        u32::to_le_bytes,
    );
    let ids = flat(net.patches.iter(), u32::to_le_bytes);
    // The shader finds the blocks after one owner per patch.
    debug_assert_eq!(net.owner.len(), net.patches.len());
    let mut owner = Vec::with_capacity(4 * (net.owner.len() + 2 * net.blocks.len()));
    for v in net.owner.iter() {
        owner.extend_from_slice(&v.to_le_bytes());
    }
    for r in net.blocks.iter() {
        owner.extend_from_slice(&r.start.to_le_bytes());
        owner.extend_from_slice(&r.end.to_le_bytes());
    }
    let wire = flat(net.wire.iter(), u32::to_le_bytes);
    [controls, ids, owner, wire, sides]
}

/// One item's patches on the graphics card.
pub struct PatchGpu {
    net: Arc<PatchNet>,
    /// A small item's net lists (`controls`, `ids`, `owner`, `wire` and
    /// `sides` below are its parts), shared with every item
    /// showing the same net; `None` for a culled item, which owns its.
    shared: Option<Arc<NetLists>>,
    controls: Part,
    ids: Part,
    owner: Part,
    looks: Part,
    looks_data: Vec<[u32; crate::gpu_scene::PATCH_LOOK]>,
    wire: Part,
    info: wgpu::Buffer,
    info_bytes: Vec<u8>,
    /// The index lists every item of this level shares (`PatchPipelines`).
    index: wgpu::Buffer,
    wire_index: wgpu::Buffer,
    pub wire_index_count: u32,
    flip: bool,
    pub index_count: u32,
    fill_clusters: u32,
    wire_clusters: u32,
    /// `None` for a small item (`SMALL_CLUSTERS`): every cluster draws.
    culling: Option<Culling>,
    /// The clusters to draw, one per instance: culling's, or for a small
    /// item the shared list of every number in order.
    fill_shown: wgpu::Buffer,
    wire_shown: wgpu::Buffer,
    sides: Part,
    uvs: Part,
    uvs_data: Option<Arc<Vec<[f32; crate::gpu_scene::PATCH_UV]>>>,
    /// One bind group per placement uniform the item draws through this
    /// frame (gpu.rs `Shared`: plain, whole selected fill, whole selected
    /// outline), with the buffer it was made for.
    groups: [Option<(wgpu::Buffer, wgpu::BindGroup)>; 3],
}

fn storage(device: &wgpu::Device, label: &str, bytes: &[u8]) -> wgpu::Buffer {
    // A zero-length storage binding isn't allowed.
    let bytes = if bytes.is_empty() {
        &[0u8; 16][..]
    } else {
        bytes
    };
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    })
}

fn flat<'a, T: Copy + 'a, const N: usize>(
    rows: impl IntoIterator<Item = &'a [T; N], IntoIter: ExactSizeIterator>,
    each: impl Fn(T) -> [u8; 4],
) -> Vec<u8> {
    let rows = rows.into_iter();
    let count = rows.len();
    flat_of(rows, count, each)
}

/// `flat` for rows that can't say how many they are: `count` of them.
fn flat_of<'a, T: Copy + 'a, const N: usize>(
    rows: impl IntoIterator<Item = &'a [T; N]>,
    count: usize,
    each: impl Fn(T) -> [u8; 4],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(count * N * 4);
    for row in rows {
        for &v in row {
            out.extend_from_slice(&each(v));
        }
    }
    out
}

fn info_bytes(draw: &PatchDraw, model: glam::DMat4, flip: bool) -> Vec<u8> {
    let net = &draw.net;
    let normal = glam::DMat4::from_mat3(glam::DMat3::from_mat4(model).inverse().transpose());
    let mut out = Vec::with_capacity(176);
    for f in model
        .as_mat4()
        .to_cols_array()
        .into_iter()
        .chain(normal.as_mat4().to_cols_array())
    {
        out.extend_from_slice(&f.to_le_bytes());
    }
    for u in [
        u32::from(net.level),
        per_instance(net.level),
        net.patches.len() as u32,
        net.centre_base,
    ] {
        out.extend_from_slice(&u.to_le_bytes());
    }
    for c in draw.wire.to_array() {
        out.extend_from_slice(&(f32::from(c) / 255.).to_le_bytes());
    }
    // A Catmull-Clark net's normals follow its controls (`net_bytes`).
    let first_normal = if net.polygonal() {
        net.controls.len() as u32
    } else {
        0
    };
    for u in [
        net.wire.len() as u32,
        u32::from(flip) | u32::from(net.steady_wire) << 1,
        first_normal,
        wires_per_instance(net.level),
    ] {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out
}

/// Write the chunks of `now` that aren't the very ones of `was` (what the
/// card holds) into `part`, `stride` bytes per element. Returns the bytes
/// sent.
fn send_chunks<T: Clone>(
    queue: &wgpu::Queue,
    part: &Part,
    was: &operandi_core::subdivision::patches::Chunks<T>,
    now: &operandi_core::subdivision::patches::Chunks<T>,
    stride: u64,
    bytes: impl Fn(&Vec<T>) -> Vec<u8>,
) -> u64 {
    let mut sent = 0;
    for (k, chunk) in now.chunks().iter().enumerate() {
        if was.same_chunk(now, k) {
            continue;
        }
        let b = bytes(chunk);
        let at = (k * operandi_core::subdivision::patches::CHUNK) as u64 * stride;
        part.write(queue, at, &b);
        sent += b.len() as u64;
    }
    sent
}

/// What a drag changes in a net's lists (its controls and wire sides):
/// the chunks of `now` the card, holding `was`, doesn't have. Returns the
/// bytes sent.
fn send_net_chunks(
    queue: &wgpu::Queue,
    controls: &Part,
    sides: &Part,
    was: &PatchNet,
    now: &PatchNet,
) -> u64 {
    send_chunks(queue, controls, &was.controls, &now.controls, 12, |c| {
        flat(c.iter(), f32::to_le_bytes)
    }) + send_chunks(queue, sides, &was.wire_sides, &now.wire_sides, 8, |c| {
        flat(c.iter(), u32::to_le_bytes)
    })
}

/// The storage and info buffers of one item's patches.
struct Parts<'a> {
    controls: &'a Part,
    ids: &'a Part,
    owner: &'a Part,
    looks: &'a Part,
    wire: &'a Part,
    info: &'a wgpu::Buffer,
    fill_shown: &'a wgpu::Buffer,
    wire_shown: &'a wgpu::Buffer,
    sides: &'a Part,
    uvs: &'a Part,
}

fn bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    placement: &wgpu::Buffer,
    b: Parts<'_>,
) -> wgpu::BindGroup {
    fn entry(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
        wgpu::BindGroupEntry {
            binding,
            resource: buffer.as_entire_binding(),
        }
    }
    fn part(binding: u32, part: &Part) -> wgpu::BindGroupEntry<'_> {
        wgpu::BindGroupEntry {
            binding,
            resource: part.binding(),
        }
    }
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Operandi patches"),
        layout,
        entries: &[
            entry(0, placement),
            part(1, b.controls),
            part(2, b.ids),
            part(3, b.owner),
            part(4, b.looks),
            part(5, b.wire),
            entry(6, b.info),
            entry(7, b.fill_shown),
            entry(8, b.wire_shown),
            part(9, b.sides),
            part(10, b.uvs),
        ],
    })
}

fn clusters_bytes<'a>(
    clusters: impl ExactSizeIterator<Item = &'a operandi_core::subdivision::patches::Cluster>,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(clusters.len() * 32);
    for k in clusters {
        for f in k
            .centre
            .iter()
            .chain([&k.radius])
            .chain(&k.axis)
            .chain([&k.cos])
        {
            out.extend_from_slice(&f.to_le_bytes());
        }
    }
    out
}

impl Culling {
    fn new(device: &wgpu::Device, pipelines: &PatchPipelines, net: &PatchNet) -> Self {
        let fill_clusters = storage(
            device,
            "Operandi patch clusters",
            &net.fill_clusters
                .chunks()
                .iter()
                .flat_map(|c| clusters_bytes(c.iter()))
                .collect::<Vec<u8>>(),
        );
        let wire_clusters = storage(
            device,
            "Operandi patch wire clusters",
            &net.wire_clusters
                .chunks()
                .iter()
                .flat_map(|c| clusters_bytes(c.iter()))
                .collect::<Vec<u8>>(),
        );
        let shown = |label, n: usize| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: (n.max(4) * 4) as u64,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            })
        };
        let fill_shown = shown("Operandi patches shown", net.fill_clusters.len());
        let wire_shown = shown("Operandi patch wire shown", net.wire_clusters.len());
        let args = |label| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: 20,
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::INDIRECT
                    | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let fill_args = args("Operandi patch draw");
        let wire_args = args("Operandi patch wire draw");
        let cull = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Operandi patch culling"),
            size: 48,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        fn entry(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
            wgpu::BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            }
        }
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Operandi patch culling"),
            layout: &pipelines.cull_layout,
            entries: &[
                entry(0, &cull),
                entry(1, &fill_clusters),
                entry(2, &wire_clusters),
                entry(3, &fill_shown),
                entry(4, &wire_shown),
                entry(5, &fill_args),
                entry(6, &wire_args),
            ],
        });
        Self {
            fill_shown,
            wire_shown,
            fill_args,
            wire_args,
            cull,
            group,
            fill_clusters,
            wire_clusters,
        }
    }
}

impl PatchGpu {
    /// Allocations that go away with this placement. Count a small shared
    /// control net once among its owners. Pipeline index buffers live on.
    pub(super) fn mesh_bytes(&self, count_net: impl FnOnce(usize, usize) -> bool) -> u64 {
        let info = self.info.size();
        if let Some(shared) = &self.shared {
            let key = Arc::as_ptr(shared) as usize;
            let net = if count_net(key, Arc::strong_count(shared)) {
                self.controls.buffer.size()
            } else {
                0
            };
            // Looks and UVs occupy one packed allocation on this path.
            return info + self.looks.buffer.size() + net;
        }
        let lists = self.controls.size
            + self.ids.size
            + self.owner.size
            + self.wire.size
            + self.sides.size
            + self.looks.size
            + self.uvs.size;
        let culling = self.culling.as_ref().map_or(0, |c| {
            c.fill_shown.size()
                + c.wire_shown.size()
                + c.fill_args.size()
                + c.wire_args.size()
                + c.cull.size()
                + c.fill_clusters.size()
                + c.wire_clusters.size()
        });
        info + lists + culling
    }

    /// Upload `draw`, built at `model`. Returns the bytes sent too. Bind
    /// it to its placements with `bind_placement` before drawing.
    pub fn new(
        device: &wgpu::Device,
        pipelines: &PatchPipelines,
        draw: &PatchDraw,
        model: glam::DMat4,
    ) -> (Self, u64) {
        let net = &draw.net;
        let flip = model.determinant() < 0.;
        let looks = flat(draw.looks.iter(), u32::to_le_bytes);
        let uvs = draw
            .uvs
            .as_ref()
            .map(|u| flat(u.iter(), f32::to_le_bytes))
            .unwrap_or_default();
        let (index, index_count) = pipelines.index(device, net.level, flip, net.polygonal());
        let (wire_index, wire_index_count) = pipelines.wire_index(device, net.level);
        let info = info_bytes(draw, model, flip);
        let info_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Operandi patch info"),
            contents: &info,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let fill_clusters = net.fill_clusters.len() as u32;
        let wire_clusters = net.wire_clusters.len() as u32;
        let small = fill_clusters.max(wire_clusters) <= SMALL.with(std::cell::Cell::get);
        let mut sent = looks.len() as u64;
        // A small item: what the net gives in one buffer, shared with the
        // other items showing it; what the item adds (its looks and UVs)
        // in another.
        let (shared, [controls, ids, owner, wire, sides], [looks, uvs]) = if small {
            let (lists, bytes) = pipelines.net_lists(device, net);
            sent += bytes;
            let own = packed(device, "Operandi patch looks (small)", &[&looks, &uvs])
                .try_into()
                .unwrap_or_else(|_| unreachable!("two lists were packed"));
            let parts = lists.parts.clone();
            (Some(lists), parts, own)
        } else {
            let own = |label, bytes: &[u8]| Part::whole(storage(device, label, bytes));
            let [controls, ids, owner, wire, sides] = net_bytes(net);
            sent += (controls.len() + ids.len() + owner.len() + wire.len()) as u64;
            (
                None,
                [
                    own("Operandi patch controls", &controls),
                    own("Operandi patch ids", &ids),
                    own("Operandi patch owners", &owner),
                    own("Operandi patch wire", &wire),
                    own("Operandi patch wire sides", &sides),
                ],
                [
                    own("Operandi patch looks", &looks),
                    own("Operandi patch UVs", &uvs),
                ],
            )
        };
        let culling = (!small).then(|| Culling::new(device, pipelines, net));
        let (fill_shown, wire_shown) = match &culling {
            Some(c) => (c.fill_shown.clone(), c.wire_shown.clone()),
            None => (pipelines.every.clone(), pipelines.every.clone()),
        };
        let b = Self {
            net: net.clone(),
            shared,
            controls,
            ids,
            owner,
            looks,
            looks_data: draw.looks.clone(),
            wire,
            info: info_buffer,
            info_bytes: info,
            index,
            wire_index,
            wire_index_count,
            flip,
            index_count,
            fill_clusters,
            wire_clusters,
            culling,
            fill_shown,
            wire_shown,
            sides,
            uvs,
            uvs_data: draw.uvs.clone(),
            groups: [None, None, None],
        };
        (b, sent)
    }

    /// Bring this upload up to `draw` (built at `model`) when only the
    /// looks, placement or (a drag) the controls changed: same patches,
    /// same winding. Sends only the chunks of controls, clusters and sides
    /// that differ from what the card holds. Returns the bytes sent, or
    /// `None` when it needs a new upload.
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pipelines: &PatchPipelines,
        draw: &PatchDraw,
        model: glam::DMat4,
    ) -> Option<u64> {
        let flip = model.determinant() < 0.;
        if self.net.topology != draw.net.topology || flip != self.flip {
            return None;
        }
        // UVs: the same list, or (a selection's dirty polygons) the same
        // length rewritten whole; appearing or disappearing needs new ones.
        match (&self.uvs_data, &draw.uvs) {
            (None, None) => {}
            (Some(a), Some(b)) if Arc::ptr_eq(a, b) => {}
            (Some(a), Some(b)) if a.len() == b.len() => {
                self.uvs.write(queue, 0, &flat(b.iter(), f32::to_le_bytes));
                self.uvs_data = Some(b.clone());
            }
            _ => return None,
        }
        let mut sent = 0;
        if let Some(lists) = &mut self.shared {
            // Shared lists follow the net as one (`follow`); a new buffer
            // needs binding again.
            let was = lists.parts[0].buffer.clone();
            sent += pipelines.follow(device, queue, lists, &draw.net);
            if lists.parts[0].buffer != was {
                let [controls, ids, owner, wire, sides] = lists.parts.clone();
                self.controls = controls;
                self.ids = ids;
                self.owner = owner;
                self.wire = wire;
                self.sides = sides;
                self.groups = [None, None, None];
            }
        } else {
            sent += send_net_chunks(queue, &self.controls, &self.sides, &self.net, &draw.net);
        }
        if let Some(c) = &self.culling {
            for (buffer, was, now) in [
                (
                    &c.fill_clusters,
                    &self.net.fill_clusters,
                    &draw.net.fill_clusters,
                ),
                (
                    &c.wire_clusters,
                    &self.net.wire_clusters,
                    &draw.net.wire_clusters,
                ),
            ] {
                sent += send_chunks(queue, &Part::whole(buffer.clone()), was, now, 32, |c| {
                    clusters_bytes(c.iter())
                });
            }
        }
        self.net = draw.net.clone();
        if self.looks_data != draw.looks {
            // Only the rows that changed (a selection changes a few).
            let mut f = 0;
            while f < draw.looks.len() {
                if self.looks_data[f] == draw.looks[f] {
                    f += 1;
                    continue;
                }
                let start = f;
                while f < draw.looks.len() && self.looks_data[f] != draw.looks[f] {
                    f += 1;
                }
                let bytes = flat(draw.looks[start..f].iter(), u32::to_le_bytes);
                self.looks.write(
                    queue,
                    (start * crate::gpu_scene::PATCH_LOOK * 4) as u64,
                    &bytes,
                );
                sent += bytes.len() as u64;
            }
            self.looks_data.clone_from(&draw.looks);
        }
        let info = info_bytes(draw, model, flip);
        if info != self.info_bytes {
            queue.write_buffer(&self.info, 0, &info);
            self.info_bytes = info;
        }
        Some(sent)
    }

    /// Whether this item's clusters are culled before its views draw (a
    /// small one's aren't: `SMALL_CLUSTERS`).
    pub fn culls(&self) -> bool {
        self.culling.is_some()
    }

    /// Make sure placement slot `slot` (0 plain, 1 whole selected fill,
    /// 2 whole selected outline) is bound through `buffer`.
    pub fn bind_placement(
        &mut self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        slot: usize,
        buffer: &wgpu::Buffer,
    ) {
        if self.groups[slot].as_ref().is_none_or(|(b, _)| b != buffer) {
            let group = bind(device, layout, buffer, self.parts());
            self.groups[slot] = Some((buffer.clone(), group));
        }
    }

    fn parts(&self) -> Parts<'_> {
        Parts {
            controls: &self.controls,
            ids: &self.ids,
            owner: &self.owner,
            looks: &self.looks,
            wire: &self.wire,
            info: &self.info,
            fill_shown: &self.fill_shown,
            wire_shown: &self.wire_shown,
            sides: &self.sides,
            uvs: &self.uvs,
        }
    }

    /// Cull for one view: `to_item` takes the view's world into the
    /// item's own space (the placement and the build matrix, inverted);
    /// `camera` is the view's camera uniform (gpu.rs: eye, right, up,
    /// forward, params, view); `backs` keeps the fill's far side (the wire
    /// culls as ever). Writes this frame's arguments, then encodes
    /// the culling in `pass`.
    pub fn cull(
        &self,
        queue: &wgpu::Queue,
        pipelines: &PatchPipelines,
        pass: &mut wgpu::ComputePass<'_>,
        to_item: glam::DMat4,
        camera: &[f32; 24],
        backs: bool,
    ) {
        let Some(c) = &self.culling else {
            return;
        };
        let perspective = camera[18] > 0.5;
        let eye = if perspective {
            to_item
                .transform_point3(glam::DVec3::new(
                    camera[0] as f64,
                    camera[1] as f64,
                    camera[2] as f64,
                ))
                .extend(1.)
        } else {
            to_item
                .transform_vector3(glam::DVec3::new(
                    camera[12] as f64,
                    camera[13] as f64,
                    camera[14] as f64,
                ))
                .extend(0.)
        };
        let on = CULLING.load(std::sync::atomic::Ordering::Relaxed);
        // A mirroring placement turns the faces over; don't guess.
        let faces = on && to_item.determinant() > 0.;
        let fill = faces && !backs;
        let [lo, hi] = self.net.bounds;
        let inside =
            perspective && (0..3).all(|i| eye[i] as f32 >= lo[i] && eye[i] as f32 <= hi[i]);
        let wire = faces && self.net.closed && !inside;
        let mut bytes = Vec::with_capacity(48);
        for f in eye.as_vec4().to_array() {
            bytes.extend_from_slice(&f.to_le_bytes());
        }
        for u in [
            self.fill_clusters,
            self.wire_clusters,
            self.index_count,
            self.wire_index_count,
            u32::from(fill),
            u32::from(wire),
            0,
            0,
        ] {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        queue.write_buffer(&c.cull, 0, &bytes);
        let args = |count: u32| -> Vec<u8> {
            [count, 0, 0, 0, 0]
                .iter()
                .flat_map(|v: &u32| v.to_le_bytes())
                .collect()
        };
        queue.write_buffer(&c.fill_args, 0, &args(self.index_count));
        queue.write_buffer(&c.wire_args, 0, &args(self.wire_index_count));
        pass.set_bind_group(0, &c.group, &[]);
        for (pipeline, n) in [
            (&pipelines.cull_fill, self.fill_clusters),
            (&pipelines.cull_wire, self.wire_clusters),
        ] {
            let groups = n.div_ceil(64);
            if groups == 0 {
                continue;
            }
            pass.set_pipeline(pipeline);
            let x = groups.min(65535);
            pass.dispatch_workgroups(x, groups.div_ceil(x), 1);
        }
    }

    /// The clusters culling left (`cull` this frame), through placement
    /// slot `slot` (`bind_placement`; nothing when it isn't bound).
    pub fn draw_fill(&self, pass: &mut wgpu::RenderPass<'_>, slot: usize) {
        let Some((_, group)) = &self.groups[slot] else {
            return;
        };
        pass.set_bind_group(3, group, &[]);
        pass.set_index_buffer(self.index.slice(..), wgpu::IndexFormat::Uint32);
        crate::graphics::draw_calls::count();
        match &self.culling {
            Some(c) => pass.draw_indexed_indirect(&c.fill_args, 0),
            None => pass.draw_indexed(0..self.index_count, 0, 0..self.fill_clusters),
        }
    }

    /// Every cluster into the shadow map (gpu.rs `shadow_pass`, with a
    /// patch shadow pipeline set), through the plain placement: what the
    /// eye's culling left isn't what the light sees.
    pub fn draw_shadow(&self, pass: &mut wgpu::RenderPass<'_>) {
        let Some((_, group)) = &self.groups[0] else {
            return;
        };
        pass.set_bind_group(1, group, &[]);
        pass.set_index_buffer(self.index.slice(..), wgpu::IndexFormat::Uint32);
        crate::graphics::draw_calls::count();
        pass.draw_indexed(0..self.index_count, 0, 0..self.fill_clusters);
    }

    /// The patches' bounds in the item's own space (their controls',
    /// which hold the surface); `None` without patches.
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let [lo, hi] = self.net.bounds;
        (self.fill_clusters > 0 && (0..3).all(|i| lo[i] <= hi[i])).then_some((lo, hi))
    }

    pub fn draw_wire(&self, pass: &mut wgpu::RenderPass<'_>, slot: usize) {
        let Some((_, group)) = &self.groups[slot] else {
            return;
        };
        pass.set_bind_group(3, group, &[]);
        pass.set_index_buffer(self.wire_index.slice(..), wgpu::IndexFormat::Uint32);
        crate::graphics::draw_calls::count();
        match &self.culling {
            Some(c) => pass.draw_indexed_indirect(&c.wire_args, 0),
            None => pass.draw_indexed(0..self.wire_index_count, 0, 0..self.wire_clusters),
        }
    }
}

/// A patch pipeline: the fill (as gpu.rs `fill_pipeline`) or the wire (as
/// the resident edges).
fn make_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    samples: u32,
    shader: &wgpu::ShaderModule,
    vertex: &str,
    fragment: &str,
    fill: bool,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Operandi patches"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vertex),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba8Unorm,
                blend: (!fill).then_some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: fill.then_some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: fill,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: Default::default(),
            bias: if fill {
                Default::default()
            } else {
                wgpu::DepthBiasState {
                    constant: -2,
                    slope_scale: -1.,
                    clamp: 0.,
                }
            },
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        multiview: None,
        cache: None,
    })
}

/// The patch pipelines: the fill (as `fill_pipeline`) and the wire (as
/// the resident edges).
pub struct PatchPipelines {
    pub layout: wgpu::BindGroupLayout,
    pub(crate) raster: PatchRaster,
    alternate_raster: Option<PatchRaster>,
    shader: wgpu::ShaderModule,
    pipeline_layout: wgpu::PipelineLayout,
    cull_layout: wgpu::BindGroupLayout,
    cull_fill: wgpu::ComputePipeline,
    cull_wire: wgpu::ComputePipeline,
    /// The fill's index list per (level, flip, polygonal) and the wire's per level,
    /// with their lengths: the same for every item, so made once.
    indices: std::sync::Mutex<IndexLists>,
    /// 0, 1, 2 ... `SMALL_CLUSTERS`: the clusters a small item draws (all
    /// of them), where a culled one binds the list culling left.
    every: wgpu::Buffer,
    /// The patches into the shadow map (`PATCH_SHADOW_SHADER`), and
    /// see-through casters' lighter shadows.
    pub shadow: wgpu::RenderPipeline,
    pub shadow_clear: wgpu::RenderPipeline,
    /// The small items' net lists on the card, by their net (its
    /// address: the lists keep it alive), for the next item showing it.
    nets: std::sync::Mutex<Nets>,
    /// Net lists uploaded so far.
    net_uploads: std::sync::atomic::AtomicU64,
}
/// Only the draw pipelines depend on the sample count. Patch geometry,
/// culling, shadow passes and shared index lists serve both counts.
pub(crate) struct PatchRaster {
    samples: u32,
    fill: wgpu::RenderPipeline,
    material_fill: Option<(String, wgpu::RenderPipeline)>,
    pub(crate) marks: wgpu::RenderPipeline,
    pub(crate) edges: wgpu::RenderPipeline,
    pub(crate) outline_mask: [wgpu::RenderPipeline; 2],
    /// A Wireframe view's selected polygons (gpu/wire_marks.rs).
    pub(crate) wire_marks: [wgpu::RenderPipeline; 2],
}

impl PatchRaster {
    fn new(
        device: &wgpu::Device,
        layout: &wgpu::PipelineLayout,
        shader: &wgpu::ShaderModule,
        samples: u32,
    ) -> Self {
        Self {
            samples,
            fill: make_pipeline(
                device,
                layout,
                samples,
                shader,
                "vs_patch_fill",
                "fs_fill",
                true,
            ),
            marks: crate::gpu::storm_marks::pipeline(
                &crate::gpu::PipelineParts {
                    device,
                    layout,
                    shader,
                    samples,
                },
                "vs_patch_fill",
                &[],
            ),
            edges: make_pipeline(
                device,
                layout,
                samples,
                shader,
                "vs_patch_edge",
                "fs",
                false,
            ),
            outline_mask: crate::item_outline_gpu::mask_pipelines(
                device,
                layout,
                samples,
                shader,
                "vs_patch_fill",
                &[],
            ),
            wire_marks: crate::gpu::wire_marks::pipelines(
                &crate::gpu::PipelineParts {
                    device,
                    layout,
                    shader,
                    samples,
                },
                "vs_patch_fill",
                &[],
            ),
            material_fill: None,
        }
    }
}

#[derive(Default)]
struct IndexLists {
    fill: operandi_core::fxhash::FxHashMap<(u8, bool, bool), (wgpu::Buffer, u32)>,
    wire: operandi_core::fxhash::FxHashMap<u8, (wgpu::Buffer, u32)>,
}
fn index_buffer(device: &wgpu::Device, label: &str, indices: &[u32]) -> (wgpu::Buffer, u32) {
    let bytes: Vec<u8> = indices.iter().flat_map(|v| v.to_le_bytes()).collect();
    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: &bytes,
        usage: wgpu::BufferUsages::INDEX,
    });
    (buffer, indices.len() as u32)
}
type Nets = operandi_core::fxhash::FxHashMap<usize, std::sync::Weak<NetLists>>;
fn net_key(net: &Arc<PatchNet>) -> usize {
    Arc::as_ptr(net) as usize
}
impl PatchPipelines {
    fn made(
        &self,
        nets: &mut Nets,
        device: &wgpu::Device,
        net: &Arc<PatchNet>,
    ) -> (Arc<NetLists>, u64) {
        // Drags leave one dead entry a frame behind.
        if nets.len() >= 64 && nets.len().is_power_of_two() {
            nets.retain(|_, weak| weak.strong_count() > 0);
        }
        let (lists, sent) = NetLists::new(device, net);
        nets.insert(net_key(net), Arc::downgrade(&lists));
        self.net_uploads
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        (lists, sent)
    }
    /// `net`'s lists on the card: the ones an item showing the very net
    /// made, or new ones (then the bytes sent are returned too).
    fn net_lists(&self, device: &wgpu::Device, net: &Arc<PatchNet>) -> (Arc<NetLists>, u64) {
        let mut nets = self.nets.lock().unwrap_or_else(|e| e.into_inner());
        match nets.get(&net_key(net)).and_then(std::sync::Weak::upgrade) {
            Some(lists) => (lists, 0),
            None => self.made(&mut nets, device, net),
        }
    }
    /// Bring an item's `lists` to `net`, the same patches moved (a drag).
    /// The lists another item of that net already made are taken; lists
    /// no other item draws from are rewritten where they changed; and
    /// lists other items still draw from are left to them, and new ones
    /// made (the others take those as they follow). Returns the bytes
    /// sent.
    fn follow(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        lists: &mut Arc<NetLists>,
        net: &Arc<PatchNet>,
    ) -> u64 {
        if Arc::ptr_eq(&lists.net, net) {
            return 0;
        }
        let mut nets = self.nets.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(held) = nets.get(&net_key(net)).and_then(std::sync::Weak::upgrade) {
            *lists = held;
            return 0;
        }
        if Arc::strong_count(lists) == 1 {
            // Its entry is the one other reference `get_mut` would mind.
            nets.remove(&net_key(&lists.net));
            if let Some(own) = Arc::get_mut(lists) {
                let sent = send_net_chunks(queue, &own.parts[0], &own.parts[4], &own.net, net);
                own.net = net.clone();
                nets.insert(net_key(net), Arc::downgrade(lists));
                return sent;
            }
        }
        let (made, sent) = self.made(&mut nets, device, net);
        *lists = made;
        sent
    }
    /// Net lists uploaded so far: one per net, however many items show it.
    #[cfg(test)]
    pub fn net_uploads(&self) -> u64 {
        self.net_uploads.load(std::sync::atomic::Ordering::Relaxed)
    }
}
impl PatchPipelines {
    /// The fill's index list for one instance at `level` (`index_pattern`).
    fn index(
        &self,
        device: &wgpu::Device,
        level: u8,
        flip: bool,
        polygonal: bool,
    ) -> (wgpu::Buffer, u32) {
        let mut lists = self.indices.lock().unwrap_or_else(|e| e.into_inner());
        lists
            .fill
            .entry((level, flip, polygonal))
            .or_insert_with(|| {
                index_buffer(
                    device,
                    "Operandi patch indices",
                    &index_pattern(level, flip, polygonal),
                )
            })
            .clone()
    }
    /// The wire's index list for one instance at `level` (`wire_pattern`).
    fn wire_index(&self, device: &wgpu::Device, level: u8) -> (wgpu::Buffer, u32) {
        let mut lists = self.indices.lock().unwrap_or_else(|e| e.into_inner());
        lists
            .wire
            .entry(level)
            .or_insert_with(|| {
                index_buffer(device, "Operandi patch wire indices", &wire_pattern(level))
            })
            .clone()
    }
}

impl PatchPipelines {
    pub fn new(
        device: &wgpu::Device,
        samples: u32,
        world_shader: &str,
        groups: [&wgpu::BindGroupLayout; 3],
        shadow: [&wgpu::BindGroupLayout; 2],
    ) -> Self {
        let layout = layout(device);
        let (shadow, shadow_clear) = shadow_pipelines(device, shadow, &layout);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Operandi patch shader"),
            source: wgpu::ShaderSource::Wgsl(format!("{world_shader}\n{PATCH_SHADER}").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Operandi patches"),
            bind_group_layouts: &[groups[0], groups[1], groups[2], &layout],
            push_constant_ranges: &[],
        });
        let raster = PatchRaster::new(device, &pipeline_layout, &shader, samples);
        let cull_layout = cull_layout(device);
        let cull_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Operandi patch culling"),
            source: wgpu::ShaderSource::Wgsl(CULL_SHADER.into()),
        });
        let cull_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Operandi patch culling"),
            bind_group_layouts: &[&cull_layout],
            push_constant_ranges: &[],
        });
        let compute = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("Operandi patch culling"),
                layout: Some(&cull_pipeline_layout),
                module: &cull_shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        Self {
            raster,
            alternate_raster: None,
            shader,
            pipeline_layout,
            layout,
            cull_fill: compute("cull_fill"),
            cull_wire: compute("cull_wire"),
            cull_layout,
            indices: Default::default(),
            every: storage(
                device,
                "Operandi patch clusters, every one",
                &(0..SMALL_CLUSTERS)
                    .flat_map(u32::to_le_bytes)
                    .collect::<Vec<u8>>(),
            ),
            shadow,
            shadow_clear,
            nets: Default::default(),
            net_uploads: Default::default(),
        }
    }
}

/// The patches' shadow map pipelines, as gpu.rs `shadow_pipeline` and
/// `shadow_clear_pipeline` are for stored fill. `groups`: the shadow
/// pass's light uniform layout and the see-through table's.
fn shadow_pipelines(
    device: &wgpu::Device,
    groups: [&wgpu::BindGroupLayout; 2],
    patches: &wgpu::BindGroupLayout,
) -> (wgpu::RenderPipeline, wgpu::RenderPipeline) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Operandi patch shadows"),
        source: wgpu::ShaderSource::Wgsl(PATCH_SHADOW_SHADER.into()),
    });
    let make = |clear: bool| {
        let with_table = [groups[0], patches, groups[1]];
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Operandi patch shadows"),
            bind_group_layouts: if clear { &with_table } else { &with_table[..2] },
            push_constant_ranges: &[],
        });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Operandi patch shadows"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some(if clear {
                    "vs_patch_shadow_clear"
                } else {
                    "vs_patch_shadow"
                }),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: clear.then(|| wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_patch_shadow_clear"),
                compilation_options: Default::default(),
                targets: &[],
            }),
            // As the stored shadow pass: open meshes cast from either
            // side, and the same push off the surface.
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 2.,
                    clamp: 0.,
                },
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        })
    };
    (make(false), make(true))
}

impl PatchPipelines {
    /// Keep the material fill in step with the resident fill: `module` is
    /// the generated material programs (`shader_wgsl`) the resident fill
    /// draws with, `None` for the plain one. `world` makes the resident
    /// shader around a module (gpu.rs `world_shader`).
    pub(crate) fn select_samples(&mut self, device: &wgpu::Device, samples: u32) {
        if self.raster.samples == samples {
            return;
        }
        let raster = self.alternate_raster.take().unwrap_or_else(|| {
            PatchRaster::new(device, &self.pipeline_layout, &self.shader, samples)
        });
        self.alternate_raster = Some(std::mem::replace(&mut self.raster, raster));
    }

    pub fn sync_materials(
        &mut self,
        device: &wgpu::Device,
        module: Option<&str>,
        world: impl Fn(&str) -> String,
    ) {
        let Some(module) = module else {
            self.raster.material_fill = None;
            return;
        };
        if self
            .raster
            .material_fill
            .as_ref()
            .is_some_and(|(m, _)| m == module)
        {
            return;
        }
        let source = format!("{}\n{PATCH_SHADER}", world(module));
        if crate::material_gpu::valid(&source).is_err() {
            self.raster.material_fill = None;
            return;
        }
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Operandi patch shader (image layers)"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let fill = make_pipeline(
            device,
            &self.pipeline_layout,
            self.raster.samples,
            &shader,
            "vs_patch_fill",
            "fs_fill",
            true,
        );
        self.raster.material_fill = Some((module.to_owned(), fill));
    }
    /// The fill to draw with now.
    pub fn fill(&self) -> &wgpu::RenderPipeline {
        self.raster
            .material_fill
            .as_ref()
            .map_or(&self.raster.fill, |(_, p)| p)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn index_pattern_covers_each_patch_grid() {
        let indices = super::index_pattern(2, false, false);
        let per = super::per_instance(2);
        assert_eq!(indices.len() as u32, per * 4 * 6);
        assert!(indices.iter().all(|&i| i < per * 9));
        // The first quad winds as the polygon does: (0,1) (0,0) (1,0).
        assert_eq!(&indices[..3], &[1, 0, 3]);
        let flipped = super::index_pattern(2, true, false);
        assert_eq!(&flipped[..3], &[1, 3, 0]);
    }

    /// The patches are cut into the very triangles the stored surface has,
    /// which Storm draws: cut the other way, bent quads sank behind its
    /// picture and left square holes in the selection fill.
    #[test]
    fn patches_are_cut_as_the_stored_surface_is() {
        use glam::DVec3;
        use operandi_core::PolygonRepresentation;
        use operandi_core::subdivision::{self, SubdivisionSettings, patches};
        use std::collections::BTreeSet;
        type Triangle = BTreeSet<usize>;
        /// Far under the samples' spacing, over the patches' f32 controls'
        /// rounding.
        const NEAR: f64 = 1e-5;
        for kind in [
            PolygonRepresentation::Subdivs,
            PolygonRepresentation::CatmullClark,
        ] {
            // A box with one corner pulled out, so its quads bend.
            let mut mesh =
                operandi_core::Mesh::clone(&crate::tests::box_app().editor.scene.items[0].mesh);
            mesh.vertices[0] *= 1.7;
            mesh.attributes.representations = vec![kind; mesh.faces.len()];
            let settings = SubdivisionSettings::default();
            let net = patches::PatchState::for_settings(&mesh, &settings)
                .expect("draws as patches")
                .1;
            let polygonal = net.polygonal();
            assert_eq!(polygonal, kind == PolygonRepresentation::CatmullClark);
            let level = settings.subdivision_level;
            let surface = subdivision::display_surface(&mesh, &settings).unwrap().0;
            let key = |p: DVec3| {
                let near = |v: &DVec3| v.distance(p) < NEAR;
                let found = surface.vertices.iter().position(near);
                found.expect("a point of the stored surface")
            };
            let (l, side) = (u32::from(level), u32::from(level) + 1);
            let one = super::index_pattern(level, false, polygonal);
            let one = &one[..(l * l * 6) as usize];
            let mut drawn: BTreeSet<Triangle> = BTreeSet::new();
            for patch in 0..net.patches.len() {
                for t in one.as_chunks::<3>().0 {
                    let at = |g: u32| {
                        let along = |k: u32| f64::from(k) / f64::from(l);
                        key(net.evaluate(patch, along(g / side), along(g % side)))
                    };
                    drawn.insert(t.iter().map(|&g| at(g)).collect());
                }
            }
            let stored: BTreeSet<Triangle> = (0..surface.faces.len())
                .flat_map(|f| {
                    let corners = &surface.faces[f].vertices;
                    let at = |c: usize| key(surface.vertices[corners[c] as usize]);
                    let cut = surface.surface_triangles(f).unwrap();
                    cut.into_iter()
                        .map(|t| t.into_iter().map(at).collect())
                        .collect::<Vec<Triangle>>()
                })
                .collect();
            assert_eq!(drawn.len(), stored.len(), "{kind:?}");
            assert!(drawn == stored, "{kind:?}: cut differently");
        }
    }

    /// A Catmull-Clark patch's four cells are cut as the stored surface
    /// cuts its polygons: across, past the patch's corner and its middle
    /// (sample 4), wound the same way round as the plain pattern.
    #[test]
    fn polygonal_index_pattern_cuts_each_cell_across_its_corner() {
        let plain = super::index_pattern(2, false, false);
        let fans = super::index_pattern(2, false, true);
        assert_eq!(plain.len(), fans.len());
        // Samples a * 3 + b; cells in (i, j) order: (0,0) (0,1) (1,0) (1,1),
        // whose patch corners are samples 0, 2, 6 and 8.
        for (cell, corner) in [(0, 0u32), (1, 2), (2, 6), (3, 8)] {
            let at = cell * 6;
            let (first, second) = (&fans[at..at + 3], &fans[at + 3..at + 6]);
            assert!(
                first.contains(&corner) && !first.contains(&4),
                "cell {cell}"
            );
            assert!(
                second.contains(&4) && !second.contains(&corner),
                "cell {cell}"
            );
            // The same four samples as the plain cell, the same way round.
            let set = |i: &[u32]| {
                let mut s = i.to_vec();
                s.sort_unstable();
                s.dedup();
                s
            };
            assert_eq!(set(&fans[at..at + 6]), set(&plain[at..at + 6]));
            let area = |t: &[u32]| {
                let p = |s: u32| ((s / 3) as i32, (s % 3) as i32);
                let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
                (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
            };
            for k in [0, 3] {
                assert_eq!(
                    area(&fans[at + k..at + k + 3]),
                    area(&plain[at + k..at + k + 3])
                );
            }
        }
        let flipped = super::index_pattern(2, true, true);
        assert_eq!(
            (flipped[0], flipped[1], flipped[2]),
            (fans[0], fans[2], fans[1])
        );
    }

    #[test]
    fn cull_shader_validates() {
        use egui_wgpu::wgpu::naga;
        let module = naga::front::wgsl::parse_str(super::CULL_SHADER).unwrap_or_else(|e| {
            panic!("{}", e.emit_to_string(super::CULL_SHADER));
        });
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap();
    }

    #[test]
    fn patch_shadow_shader_validates() {
        use egui_wgpu::wgpu::naga;
        let source = super::PATCH_SHADOW_SHADER;
        let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|e| {
            panic!("{}", e.emit_to_string(source));
        });
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap();
    }

    #[test]
    fn patch_shader_validates() {
        use egui_wgpu::wgpu::naga;
        let source = format!(
            "{}\n{}",
            crate::gpu::world_shader_for_tests(&operandi_core::shader_wgsl::module(&[])),
            super::PATCH_SHADER
        );
        let module = naga::front::wgsl::parse_str(&source).unwrap_or_else(|e| {
            panic!("{}", e.emit_to_string(&source));
        });
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap();
    }
}
