//! Ray-marched VDB Volumes in the viewport (volume.rs, volume_bricks.rs in
//! the core), drawn through the item-kind hook (item_kinds_gpu.rs) in the
//! blended pass after every surface.
//!
//! The method is Leonard Billeke's VDBKit for Modo (MIT, his own code),
//! moved from GLSL 1.20 to WGSL: each volume's box is drawn (its far
//! faces, so the camera may be inside), and every pixel marches its ray
//! front to back through the brick atlas, two lookups per sample, skipping
//! a whole brick where the indirection is empty. Each sample with density
//! sends a short shadow ray toward the light (self-shadowing, the biggest
//! visual gain per cost), and fire adds blackbody light from the
//! temperature grid. Steps are measured in voxels, so a volume looks the
//! same at any size in the scene.
//!
//! Unlike the Modo kit, the ray stops at the scene's depth, so meshes in
//! front of or inside the smoke cover the right part of it.
//!
//! Every volume has a budget of samples per frame (`budget`): what its
//! box covers of the view, times its steps, times one plus its shadow
//! steps. Past it the shadow rays take fewer steps first, then the view
//! ray (its steps grow longer, the opacity follows). A smoke that fills
//! the view at full size cost seconds of the graphics card per frame,
//! which froze the window and, held that long, garbled the whole UI
//! (#1892, #1893). While the view moves the budget is smaller still; the
//! first frame after it stops draws at the full budget again.
//!
//! A deformed volume (volume_stack.rs in the core) draws its deformation
//! field's box instead, and each sample first reads the field (8 texel
//! loads, trilinear) for the texel it came from, then the bricks there.
//! The voxels stay as read; only the field is new on the card.
use crate::graphics::volume_light::{LightGrids, Made, Sources};
use crate::graphics::volume_scene_grid::SceneGrids;
use crate::graphics::volume_scene_lights::{self, SceneDraw, SceneRows};
use crate::item_kinds_gpu::{Frame, KindRenderer, Targets};
use egui_wgpu::wgpu::{self, util::DeviceExt};
use operandi_core::volume::Volume;
use operandi_core::volume_bricks::{BRICK, Bricks};
use operandi_core::volume_stack::DeformField;
use std::collections::HashMap;
use std::sync::Arc;

/// The item kind name for [`crate::item_kinds_gpu::KindDraw::kind`].
pub const KIND: &str = "volume.vdb";

/// What a VDB Volume item draws: its settings and its read voxels.
pub struct Payload {
    pub volume: Volume,
    pub bricks: Arc<Bricks>,
    /// Where its deformers moved it, when they do (volume_deform_cache.rs).
    pub field: Option<Arc<DeformField>>,
    /// The hot range fire is coloured by, when not the bricks' own (a
    /// sequence's range over its frames read so far).
    pub hot_range: Option<[f32; 2]>,
}

/// One volume's textures on the graphics card, kept while it is drawn.
struct Resident {
    atlas: wgpu::TextureView,
    indirection: wgpu::TextureView,
    /// The frame it was last drawn in.
    used: u64,
}

struct Prepared {
    /// Each volume's bindings, and whether the scene's lights light it.
    groups: Vec<(wgpu::BindGroup, bool)>,
    /// The view's light table and shadow maps, when they light any volume.
    scene: Option<wgpu::BindGroup>,
    /// The view's camera when they were made: a view whose camera moved
    /// since draws with the moving budget.
    camera: [f32; 24],
    /// What the scene's lights lit, and how many frames in a row it has
    /// changed.
    lit: Option<Lit>,
    changes: u32,
}

/// What a view's scene-lit volumes are drawn from besides the camera: the
/// voxels' and fields' addresses, and the lights.
#[derive(PartialEq)]
struct Lit {
    sources: Vec<[usize; 2]>,
    lights: Vec<crate::graphics::viewport_lighting::Light>,
}

impl Lit {
    fn of(frame: &Frame<'_>) -> Option<Self> {
        let lights = frame.lights.as_ref()?.lights.to_vec();
        let volumes = (frame.items.iter()).filter_map(|d| d.payload.downcast_ref::<Payload>());
        let sources: Vec<_> = (volumes.filter(|p| p.volume.scene_lights))
            .map(sources)
            .collect();
        (!sources.is_empty()).then_some(Self { sources, lights })
    }
}

pub struct Renderer {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    ramp: wgpu::TextureView,
    /// By the bricks' address: one upload per read volume.
    resident: HashMap<usize, (Arc<Bricks>, Resident)>,
    /// Deformation fields by address, with the frame each was last drawn.
    fields: HashMap<usize, (Arc<DeformField>, wgpu::TextureView, u64)>,
    /// The field bound for an undeformed volume (never read).
    no_field: wgpu::TextureView,
    prepared: HashMap<u32, Prepared>,
    frame: u64,
    /// Each drawn volume's light grid (volume_light.rs).
    light: LightGrids,
    targets: Targets,
    /// Volumes lit by the scene's lights draw with a pipeline of their own,
    /// made when the first one shows (volume_scene_lights.rs).
    scene: Option<SceneDraw>,
    /// Their light grids (volume_scene_grid.rs).
    scene_grids: Option<SceneGrids>,
    /// A volume was drawn quickly because its light or smoke kept changing
    /// (`take_unfinished`).
    unfinished: bool,
}

/// Samples one volume may take in a frame while the view stands still
/// (`budget`): a few tenths of a second on a laptop's graphics card.
const STILL_SAMPLES: f64 = 3.0e8;
/// The same while the view moves, so orbiting stays smooth.
const MOVING_SAMPLES: f64 = 4.0e7;
/// Fewest view-ray steps a budget leaves.
const FEWEST_STEPS: f64 = 24.0;

thread_local! {
    /// The window is busy (playback, scrubbing, a running Simulate, the
    /// pointer held down, the view being turned): volumes draw with the
    /// moving budget, so each redraw is quick and the window answers at once.
    /// One per thread: a view is set up and drawn on the same one, and tests
    /// running side by side don't change each other's.
    static BUSY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Set before each viewport frame (view_world.rs).
pub(crate) fn set_busy(busy: bool) {
    BUSY.set(busy);
}

/// A volume's steps and shadow steps for this frame: its own, or fewer
/// when they would take more than `samples`. `covered` is how many pixels
/// its box covers, `deepest` how many steps a ray through it takes at
/// most at its own step length.
fn budget(
    steps: u32,
    shadow_steps: u32,
    shadowed: bool,
    covered: f64,
    deepest: f64,
    samples: f64,
) -> (u32, u32) {
    let along = f64::from(steps).min(deepest.max(1.0));
    let cost = |along: f64, shadow: u32| {
        let per_sample = 1.0 + if shadowed { f64::from(shadow) } else { 0.0 };
        covered * along * per_sample
    };
    let mut shadow = shadow_steps;
    while shadowed && shadow > 1 && cost(along, shadow) > samples {
        shadow -= 1;
    }
    if cost(along, shadow) <= samples {
        return (steps, shadow);
    }
    let fit = samples / cost(1.0, shadow);
    let fewer = fit.clamp(FEWEST_STEPS, along).floor();
    (fewer as u32, shadow)
}

/// How many pixels of a `size` view the box `box_to_world` (texel box of
/// `dims`) covers: its corners' screen rectangle, or the whole view when
/// one is behind a perspective eye.
fn covered_pixels(
    camera: &[f32; 24],
    size: [u32; 2],
    box_to_world: glam::DMat4,
    dims: glam::DVec3,
) -> f64 {
    let v =
        |i: usize| glam::DVec3::new(camera[i].into(), camera[i + 1].into(), camera[i + 2].into());
    let (eye, right, up, forward) = (v(0), v(4), v(8), v(12));
    let (sx, sy, perspective) = (
        f64::from(camera[16]),
        f64::from(camera[17]),
        camera[18] > 0.5,
    );
    let whole = f64::from(size[0]) * f64::from(size[1]);
    let (mut lo, mut hi) = (glam::DVec2::splat(f64::MAX), glam::DVec2::splat(f64::MIN));
    for corner in 0..8 {
        let at = glam::DVec3::new(
            if corner & 1 == 0 { 0.0 } else { dims.x },
            if corner & 2 == 0 { 0.0 } else { dims.y },
            if corner & 4 == 0 { 0.0 } else { dims.z },
        );
        let rel = box_to_world.transform_point3(at) - eye;
        let depth = if perspective { rel.dot(forward) } else { 1.0 };
        if depth <= 1e-6 {
            return whole;
        }
        let ndc = glam::DVec2::new(sx * rel.dot(right) / depth, sy * rel.dot(up) / depth)
            + glam::DVec2::new(camera[7].into(), camera[11].into());
        lo = lo.min(ndc);
        hi = hi.max(ndc);
    }
    let lo = lo.clamp(glam::DVec2::splat(-1.0), glam::DVec2::splat(1.0));
    let hi = hi.clamp(glam::DVec2::splat(-1.0), glam::DVec2::splat(1.0));
    let share = ((hi.x - lo.x) * (hi.y - lo.y) / 4.0).clamp(0.0, 1.0);
    share * whole
}

const SHADER: &str = r#"
struct Camera { eye: vec4<f32>, right: vec4<f32>, up: vec4<f32>, forward: vec4<f32>, params: vec4<f32>, view: vec4<f32> };
struct Volume {
  box_to_world: mat4x4<f32>,
  world_to_box: mat4x4<f32>,
  // Texels per axis; w unused.
  dims: vec4<f32>,
  // The atlas's size in bricks; w unused.
  atlas: vec4<f32>,
  // (target width, height in pixels, jitter on, most steps)
  target_size: vec4<f32>,
  // (step in voxels, density scale, opacity, exposure)
  march: vec4<f32>,
  // (strength, steps, reach in voxels, ambient)
  shadow: vec4<f32>,
  // Toward the light, in box space (normalised).
  light_dir: vec4<f32>,
  light_color: vec4<f32>,
  smoke: vec4<f32>,
  // (emission, temperature low, high, blackbody mix)
  fire: vec4<f32>,
  // The bricks' box in texels; w 1 when a deformation field is bound.
  rest_dims: vec4<f32>,
  // The field's cells per axis; w how much it squeezes (empty jumps).
  field: vec4<f32>,
  // Flame Core: (colour, 1 when on) and the temperature values it fades
  // in between (from, to; the file's whole hot range, not Temp Min/Max).
  core: vec4<f32>,
  core_range: vec4<f32>,
//{scene_fields}
};
@group(0) @binding(0) var<uniform> cam: Camera;
@group(0) @binding(1) var<uniform> vol: Volume;
@group(0) @binding(2) var atlas: texture_3d<f32>;
@group(0) @binding(3) var indirection: texture_3d<u32>;
@group(0) @binding(4) var ramp: texture_2d<f32>;
@group(0) @binding(5) var smooth_sampler: sampler;
@group(0) @binding(7) var field_texture: texture_3d<f32>;
// The light reaching each cell (volume_light.rs): read while marching,
// written by `light_grid`.
@group(0) @binding(8) var light_tex: texture_3d<f32>;
@group(0) @binding(9) var light_out: texture_storage_3d<rgba16float, write>;
//{depth_binding}

const BRICK: f32 = 8.0;
// Most samples along one light grid cell's march toward the light.
const LIGHT_STEPS: i32 = 256;
const EMPTY: u32 = 0xffffffffu;

fn project(p: vec3<f32>) -> vec4<f32> {
  let d = p - cam.eye.xyz;
  let z = dot(d, cam.forward.xyz);
  // right.w and up.w slide the picture on screen (`camera_uniform`).
  let w = select(1.0, z, cam.params.z > 0.5);
  let x = dot(d, cam.right.xyz) * cam.params.x + cam.right.w * w;
  let y = dot(d, cam.up.xyz) * cam.params.y + cam.up.w * w;
  if (cam.params.z > 0.5) { return vec4<f32>(x, y, z - cam.params.w, z); }
  return vec4<f32>(x, y, clamp((z + cam.eye.w) / cam.params.w, 0.0, 1.0), 1.0);
}

struct Out { @builtin(position) position: vec4<f32>, @location(0) box_pos: vec3<f32> };

// The box's 36 corners (12 triangles), from the vertex index alone.
@vertex fn vs(@builtin(vertex_index) i: u32) -> Out {
  var corners = array<u32, 36>(
    0u, 2u, 1u, 1u, 2u, 3u,   4u, 5u, 6u, 5u, 7u, 6u,
    0u, 1u, 4u, 1u, 5u, 4u,   2u, 6u, 3u, 3u, 6u, 7u,
    0u, 4u, 2u, 2u, 4u, 6u,   1u, 3u, 5u, 3u, 7u, 5u);
  let c = corners[i];
  let unit = vec3<f32>(f32(c & 1u), f32((c >> 1u) & 1u), f32((c >> 2u) & 1u));
  let p = vol.box_to_world * vec4<f32>(unit * vol.dims.xyz, 1.0);
  var out: Out;
  out.position = project(p.xyz);
  out.box_pos = unit * vol.dims.xyz;
  return out;
}

// Per-pixel ray offset (0-1): hides the slice banding fixed steps make.
// Interleaved gradient noise (Jimenez 2014): neighbouring pixels get
// evenly spread offsets, so the screen shows a fine, even pattern instead
// of white noise's clumps (#977).
fn ray_offset(p: vec2<f32>) -> f32 {
  return fract(52.9829189 * fract(dot(floor(p), vec2<f32>(0.06711056, 0.00583715))));
}

// (density, temperature) of voxel `v` (rest texels), 0 in an empty brick
// or outside.
fn voxel(v: vec3<i32>) -> vec2<f32> {
  let slots = vec3<i32>(vol.rest_dims.xyz / BRICK);
  let b = vec3<i32>(floor(vec3<f32>(v) / BRICK));
  if (any(b < vec3<i32>(0)) || any(b >= slots)) { return vec2<f32>(0.0); }
  let slot = textureLoad(indirection, b, 0).r;
  if (slot == EMPTY) { return vec2<f32>(0.0); }
  let ab = vec3<u32>(vol.atlas.xyz);
  let at = vec3<i32>(i32(slot % ab.x), i32((slot / ab.x) % ab.y), i32(slot / (ab.x * ab.y)));
  return textureLoad(atlas, at * 8 + (v - b * 8), 0).rg;
}

// Trilinear taps on a brick face can span several atlas slots. The
// atlas's neighbouring slot is unrelated, so look each voxel up.
fn sample_brick_edge(p: vec3<f32>) -> vec2<f32> {
  let q = p - vec3<f32>(0.5);
  let i0 = vec3<i32>(floor(q));
  let f = q - floor(q);
  var sum = vec2<f32>(0.0);
  for (var c = 0; c < 8; c = c + 1) {
    let d = vec3<i32>(c & 1, (c >> 1u) & 1, (c >> 2u) & 1);
    let w3 = mix(vec3<f32>(1.0) - f, f, vec3<f32>(d));
    sum = sum + voxel(i0 + d) * (w3.x * w3.y * w3.z);
  }
  return sum;
}

// (density, temperature) at box-space point `p` (in texels); density -1
// means all the sampling taps are inside an empty brick.
fn sample_volume(p: vec3<f32>) -> vec2<f32> {
  let slots = vec3<i32>(vol.rest_dims.xyz / BRICK);
  let b = vec3<i32>(floor(p / BRICK));
  if (any(b < vec3<i32>(0)) || any(b >= slots)) { return vec2<f32>(-1.0, 0.0); }
  let local = p - vec3<f32>(b) * BRICK;
  // Check both sides of the face, including points in an empty brick
  // whose interpolation taps still see density in the next brick.
  if (any(local < vec3<f32>(0.5)) || any(local > vec3<f32>(BRICK - 0.5))) {
    return sample_brick_edge(p);
  }
  let slot = textureLoad(indirection, b, 0).r;
  if (slot == EMPTY) { return vec2<f32>(-1.0, 0.0); }
  let ab = vec3<u32>(vol.atlas.xyz);
  let at = vec3<f32>(f32(slot % ab.x), f32((slot / ab.x) % ab.y), f32(slot / (ab.x * ab.y)));
  let uvw = (at * BRICK + local) / (vol.atlas.xyz * BRICK);
  return textureSampleLevel(atlas, smooth_sampler, uvw, 0.0).rg;
}

// Stay on the ray's sample grid and stop before the first half voxel
// where a tap can see a neighbouring brick.
fn empty_brick_jump(p: vec3<f32>, rd: vec3<f32>, spacing: f32) -> f32 {
  let local = p - floor(p / BRICK) * BRICK;
  let edge = select(vec3<f32>(0.5), vec3<f32>(BRICK - 0.5), rd > vec3<f32>(0.0));
  let moving = abs(rd) > vec3<f32>(1e-12);
  let speed = select(vec3<f32>(1.0), rd, moving);
  let t = select(vec3<f32>(1e30), (edge - local) / speed, moving);
  return max(floor(min(min(t.x, t.y), t.z) / spacing), 1.0) * spacing;
}

// The texel field point `p` came from (w 1), or w 0 where the deformed
// lattice doesn't reach: the field's grid points, trilinear, counting
// only the ones a moved cell reached (DeformField::rest_at).
fn rest_of(p: vec3<f32>) -> vec4<f32> {
  let cells = vol.field.xyz;
  let g = p / vol.dims.xyz * cells;
  if (any(g < vec3<f32>(0.0)) || any(g > cells)) { return vec4<f32>(0.0); }
  let base = clamp(floor(g), vec3<f32>(0.0), cells - 1.0);
  let t = g - base;
  let b = vec3<i32>(base);
  var sum = vec4<f32>(0.0);
  for (var c = 0; c < 8; c = c + 1) {
    let d = vec3<i32>(c & 1, (c >> 1u) & 1, (c >> 2u) & 1);
    let w3 = mix(vec3<f32>(1.0) - t, t, vec3<f32>(d));
    let w = w3.x * w3.y * w3.z;
    let r = textureLoad(field_texture, b + d, 0);
    sum = sum + vec4<f32>(r.xyz * (w * r.w), w * r.w);
  }
  if (sum.w < 0.5) { return vec4<f32>(0.0); }
  return vec4<f32>(sum.xyz / sum.w, 1.0);
}

// (density, temperature) at drawn-box point `p`: through the deformation
// field when there is one.
fn sample_at(p: vec3<f32>) -> vec2<f32> {
  if (vol.rest_dims.w < 0.5) { return sample_volume(p); }
  let r = rest_of(p);
  if (r.w < 0.5) { return vec2<f32>(-1.0, 0.0); }
  return sample_volume(r.xyz);
}

fn inside(p: vec3<f32>) -> bool {
  return all(p >= vec3<f32>(0.0)) && all(p <= vol.dims.xyz);
}

// Light reaching box-space point `p` from the light grid.
fn light_at(p: vec3<f32>) -> f32 {
  if (vol.shadow.x <= 0.001) { return 1.0; }
  return textureSampleLevel(light_tex, smooth_sampler, p / vol.dims.xyz, 0.0).r;
}

// One cell of the light grid: the light left after marching from the
// cell's centre toward the light, through Shadow Reach voxels of smoke.
// Shadow Steps sets how finely: 6 puts samples half a cell apart.
@compute @workgroup_size(4, 4, 4) fn light_grid(@builtin(global_invocation_id) id: vec3<u32>) {
  let size = textureDimensions(light_out);
  if (any(id >= size)) { return; }
  let p = (vec3<f32>(id) + 0.5) / vec3<f32>(size) * vol.dims.xyz;
  let cell = max(max(vol.dims.x / f32(size.x), vol.dims.y / f32(size.y)), vol.dims.z / f32(size.z));
  let reach = vol.shadow.z;
  let spacing = cell * 3.0 / max(vol.shadow.y, 1.0);
  let n = clamp(i32(ceil(reach / max(spacing, 0.5))), 1, LIGHT_STEPS);
  let dv = reach / f32(n);
  let step = vol.light_dir.xyz * dv;
  var q = p + step * 0.5;
  var tau = 0.0;
  for (var i = 0; i < LIGHT_STEPS; i = i + 1) {
    if (i >= n || !inside(q)) { break; }
    let s = sample_at(q);
    if (s.x > 0.0) { tau = tau + s.x * vol.march.y * dv; }
    q = q + step;
  }
  textureStore(light_out, id, vec4<f32>(exp(-tau * vol.shadow.x), 0.0, 0.0, 1.0));
}

fn srgb(c: vec3<f32>) -> vec3<f32> {
  let x = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
  return select(1.055 * pow(x, vec3<f32>(1.0 / 2.4)) - 0.055, x * 12.92, x <= vec3<f32>(0.0031308));
}

// How far along the pixel's ray (world units) the nearest surface is.
fn scene_distance(pixel: vec2<i32>, dir: vec3<f32>) -> f32 {
  let d = scene_depth(pixel);
  if (d >= 1.0) { return 1e30; }
  if (cam.params.z > 0.5) {
    let z = cam.params.w / max(1.0 - d, 1e-7);
    return z / max(dot(dir, cam.forward.xyz), 1e-6);
  }
  return d * cam.params.w;
}

@fragment fn fs(in: Out) -> @location(0) vec4<f32> {
  let frag = in.position;
  let ndc = vec2<f32>(frag.x / vol.target_size.x * 2.0 - 1.0, 1.0 - frag.y / vol.target_size.y * 2.0)
    - vec2<f32>(cam.right.w, cam.up.w);
  var origin = cam.eye.xyz;
  var dir = cam.forward.xyz;
  let side = cam.right.xyz * (ndc.x / cam.params.x) + cam.up.xyz * (ndc.y / cam.params.y);
  if (cam.params.z > 0.5) {
    dir = normalize(cam.forward.xyz + side);
  } else {
    // From the orthographic view's nearest depth.
    origin = cam.eye.xyz + side - cam.forward.xyz * cam.eye.w;
  }
  let t_scene = scene_distance(vec2<i32>(frag.xy), dir);
  // The ray in box space (texels); `t` stays world units along `dir`.
  let ro = (vol.world_to_box * vec4<f32>(origin, 1.0)).xyz;
  let rd = (vol.world_to_box * vec4<f32>(dir, 0.0)).xyz;
  let per_unit = max(length(rd), 1e-12);
  let inv = 1.0 / rd;
  let t0 = (vec3<f32>(0.0) - ro) * inv;
  let t1 = (vol.dims.xyz - ro) * inv;
  let tn = min(t0, t1);
  let tf = max(t0, t1);
  let t_enter = max(max(tn.x, tn.y), tn.z);
  let t_exit = min(min(tf.x, tf.y), tf.z);
  // Both the near and the far faces reach here (the box may be mirrored,
  // so culling by winding isn't safe): only the far one shades, so each
  // pixel marches once.
  let t_face = dot(in.box_pos - ro, rd) / max(dot(rd, rd), 1e-30);
  if (t_face < (t_enter + t_exit) * 0.5) { discard; }
  let t_min = max(t_enter, 0.0);
  let t_max = min(t_exit, t_scene);
  if (t_max <= t_min) { discard; }
  let steps = i32(vol.target_size.w);
  var step_vox = vol.march.x;
  var step = step_vox / per_unit;
  let span = t_max - t_min;
  if (span / step > f32(steps)) {
    step = span / f32(steps);
    step_vox = step * per_unit;
  }
  // A whole brick, for skipping empty ones (less where a deformation
  // squeezes the bricks).
  let brick_step = BRICK * vol.field.w / per_unit;
  // Samples sit on fixed distances from the eye (whole steps plus the
  // pixel's offset), not counted from where the ray enters the box: a
  // simulated domain's box changes size every frame, and starting from
  // it moved every sample, which flickered during playback (#977).
  var offset = 0.5;
  if (vol.target_size.z > 0.5) { offset = ray_offset(frag.xy); }
  var t = (floor(t_min / step) + offset) * step;
  if (t < t_min) { t = t + step; }
  // Whole steps per empty-brick jump, so jumps keep the samples' places.
  let skip = max(floor(brick_step * 0.5 / step), 1.0) * step;
  var acc = vec3<f32>(0.0);
  var trans = 1.0;
  for (var i = 0; i < 1024; i = i + 1) {
    if (i >= steps || t > t_max || trans < 0.004) { break; }
    let p = ro + rd * t;
    let s = sample_at(p);
    if (s.x < 0.0) {
      // In a deformed field the rest-space brick faces aren't planes
      // along this ray. Use the existing deformation-scaled jump there.
      if (vol.rest_dims.w < 0.5) {
        t = t + empty_brick_jump(p, rd, step);
      } else {
        t = t + skip;
      }
      continue;
    }
    // Raw density times the artist's scale, not divided by the frame's
    // maximum: caches clamp density into narrow bands, and normalising
    // would flatten the smoke's inner structure (VDBKit).
    let sigma = s.x * vol.march.y;
    if (sigma > 1e-7) {
      let a = 1.0 - exp(-sigma * step_vox);
//{light}
      acc = acc + trans * lit * a;
      trans = trans * (1.0 - a);
    }
    // Fire adds light whatever the smoke's opacity here, so flames stay
    // bright behind smoke.
    if (vol.fire.x > 0.0 && s.y > 0.0) {
      let k = clamp((s.y - vol.fire.y) / max(1e-5, vol.fire.z - vol.fire.y), 0.0, 1.0);
      if (k > 0.002) {
        let bb = textureSampleLevel(ramp, smooth_sampler, vec2<f32>(k, 0.5), 0.0).rgb;
        let flat_flame = vec3<f32>(1.0, 0.45, 0.12);
        // Squared falloff keeps the core hot and the fringes dim.
        var tint = mix(flat_flame, bb, vol.fire.w);
        if (vol.core.w > 0.0) {
          tint = mix(tint, vol.core.rgb, smoothstep(vol.core_range.x, vol.core_range.y, s.y));
        }
        let fire = tint * k * k;
        acc = acc + trans * fire * vol.fire.x * step_vox;
      }
    }
    t = t + step;
  }
  let alpha = (1.0 - trans) * vol.march.z;
  var light = acc * vol.march.w * vol.march.z;
  if (abs(vol.smoke.w - 1.0) > 0.001) {
    light = pow(max(light, vec3<f32>(0.0)), vec3<f32>(1.0 / max(0.1, vol.smoke.w)));
  }
  if (alpha < 0.002 && max(light.r, max(light.g, light.b)) < 0.002) { discard; }
  // The target holds gamma-encoded colour; premultiplied alpha. The
  // colour is encoded before it is multiplied by its coverage: encoding
  // the premultiplied light lifted thin smoke many times over, so over a
  // bright surface it summed to a flat white. Fire may give more light
  // than the smoke covers; it is then encoded against its own brightness.
  let a = clamp(max(alpha, max(light.r, max(light.g, light.b))), 1e-4, 1.0);
  return vec4<f32>(srgb(light / a) * a, clamp(alpha, 0.0, 1.0));
}
"#;

/// How the item's own light shades a sample.
const OWN_LIGHT: &str = r#"      let sh = light_at(p);
      let lit = vol.smoke.rgb * (vol.shadow.w + (1.0 - vol.shadow.w) * sh) * vol.light_color.rgb;"#;

const DEPTH_SINGLE: &str = r#"
@group(0) @binding(6) var depth_texture: texture_depth_2d;
fn scene_depth(p: vec2<i32>) -> f32 { return textureLoad(depth_texture, p, 0); }
"#;
const DEPTH_MULTI: &str = r#"
@group(0) @binding(6) var depth_texture: texture_depth_multisampled_2d;
fn scene_depth(p: vec2<i32>) -> f32 { return textureLoad(depth_texture, p, 0); }
"#;

/// The ray marcher's shader, for single or multisampled depth, lit by the
/// item's own light or by the scene's. Two shaders, not a switch in one: a
/// graphics card pays for code it doesn't run too (#2543).
pub(crate) fn shader_source(multi: bool, scene: bool) -> String {
    let (fields, light, rest) = if scene {
        (
            volume_scene_lights::FIELDS,
            volume_scene_lights::LIGHT,
            volume_scene_lights::SHADER,
        )
    } else {
        ("", OWN_LIGHT, "")
    };
    SHADER
        .replace(
            "//{depth_binding}",
            if multi { DEPTH_MULTI } else { DEPTH_SINGLE },
        )
        .replace("//{scene_fields}", fields)
        .replace("//{light}", light)
        + rest
}

/// What volume `p`'s light grid is made from, read off its settings rows
/// (`uniform`), with the grid's size.
fn light_made(rows: &[u8], p: &Payload) -> Made {
    let word = |i: usize| u32::from_le_bytes(rows[i * 4..i * 4 + 4].try_into().unwrap());
    let float = |i: usize| f32::from_bits(word(i));
    // dims, density, shadow strength, steps and reach, light, rest box,
    // field.
    let used = (32..35).chain([45, 48, 49, 50]).chain(52..55).chain(68..76);
    let dims = glam::DVec3::new(float(32).into(), float(33).into(), float(34).into());
    Made {
        sources: sources(p),
        size: crate::graphics::volume_light::grid_size(dims),
        settings: used.map(word).collect(),
    }
}

fn sources(p: &Payload) -> [usize; 2] {
    let field = p.field.as_ref().map_or(0, |f| Arc::as_ptr(f) as usize);
    [Arc::as_ptr(&p.bricks) as usize, field]
}

/// Uniform bytes for one volume, and its scene lights when they light it
/// (their rows follow the others).
fn uniform(
    frame: &Frame<'_>,
    draw: &crate::item_kinds_gpu::KindDraw,
    p: &Payload,
    samples: f64,
) -> (Vec<u8>, Option<SceneRows>) {
    let b = &p.bricks;
    let v = &p.volume;
    let rest_dims = b.texel_dims();
    let stride = f64::from(b.stride);
    // The drawn box: the bricks' own, or the deformation field's.
    let (box_to_item, dims) = match &p.field {
        Some(f) => (f.box_to_item, f.dims),
        None => (v.box_to_item(b), rest_dims),
    };
    let box_to_world = draw.world * box_to_item;
    let world_to_box = if box_to_world.determinant().abs() > 1e-300 {
        box_to_world.inverse()
    } else {
        glam::DMat4::IDENTITY
    };
    let item_to_box = if box_to_item.determinant().abs() > 1e-300 {
        box_to_item.inverse()
    } else {
        glam::DMat4::IDENTITY
    };
    let light = item_to_box
        .transform_vector3(glam::DVec3::from_array(v.light_dir))
        .normalize_or(glam::DVec3::Y);
    let deepest = dims.length() / v.step_scale.max(0.05);
    let covered = covered_pixels(frame.camera, frame.size, box_to_world, dims);
    let (steps, shadow_steps) = budget(
        v.steps,
        v.shadow_steps,
        // Shadows come from the light grid: one lookup per sample.
        false,
        covered,
        deepest,
        samples,
    );
    let [t_lo, t_hi] = p.hot_range.unwrap_or(b.temperature_range);
    let span = (t_hi - t_lo).max(1e-5);
    let reach = (v.shadow_reach / stride).max(1.0) as f32;
    let scene = v
        .scene_lights
        .then(|| {
            let shadow = (reach, shadow_steps as f32);
            volume_scene_lights::rows(frame.lights.as_ref(), box_to_world, dims, shadow)
        })
        .flatten();
    let mut rows: Vec<f32> = [
        box_to_world.as_mat4().to_cols_array().to_vec(),
        world_to_box.as_mat4().to_cols_array().to_vec(),
        vec![dims.x as f32, dims.y as f32, dims.z as f32, 0.0],
        vec![
            b.atlas_bricks[0] as f32,
            b.atlas_bricks[1] as f32,
            b.atlas_bricks[2] as f32,
            0.0,
        ],
        vec![
            frame.size[0] as f32,
            frame.size[1] as f32,
            if v.jitter { 1.0 } else { 0.0 },
            steps as f32,
        ],
        vec![
            v.step_scale.max(0.05) as f32,
            // K = 4, VDBKit's calibration: a smoke column ~80 voxels deep at
            // EmberGen's typical density reads about alpha 0.6 at Density 1.
            (v.density * 4.0) as f32,
            v.opacity.clamp(0.0, 1.0) as f32,
            v.exposure as f32,
        ],
        vec![
            v.shadow as f32,
            shadow_steps as f32,
            reach,
            v.ambient.clamp(0.0, 1.0) as f32,
        ],
        vec![light.x as f32, light.y as f32, light.z as f32, 0.0],
        vec![
            v.light_color[0] as f32,
            v.light_color[1] as f32,
            v.light_color[2] as f32,
            1.0,
        ],
        vec![
            v.smoke_color[0] as f32,
            v.smoke_color[1] as f32,
            v.smoke_color[2] as f32,
            // Gamma, 1 leaves the light as it is.
            v.gamma.clamp(0.1, 10.0) as f32,
        ],
        vec![
            v.emission as f32,
            t_lo + v.temp_min as f32 * span,
            t_lo + v.temp_max as f32 * span,
            v.blackbody.clamp(0.0, 1.0) as f32,
        ],
        vec![
            rest_dims.x as f32,
            rest_dims.y as f32,
            rest_dims.z as f32,
            if p.field.is_some() { 1.0 } else { 0.0 },
        ],
        match &p.field {
            Some(f) => vec![
                f.cells[0] as f32,
                f.cells[1] as f32,
                f.cells[2] as f32,
                f.shrink.clamp(0.0, 1.0),
            ],
            None => vec![1.0, 1.0, 1.0, 1.0],
        },
        vec![
            v.core_color[0] as f32,
            v.core_color[1] as f32,
            v.core_color[2] as f32,
            if v.core > 0.0 { 1.0 } else { 0.0 },
        ],
        {
            let [from, to] = v.core_range([t_lo, t_hi]);
            vec![from, to, 0.0, 0.0]
        },
    ]
    .concat();
    if let Some(scene) = &scene {
        rows.extend(scene.uniform());
    }
    let bytes = rows.iter().flat_map(|f| f.to_le_bytes()).collect();
    (bytes, scene)
}

/// Planck's law through CIE XYZ to linear sRGB, 800 K to 6500 K, each
/// entry scaled to unit luminance and then by how hot it is (VDBKit's
/// ramp). RGBA8, `n` entries.
pub fn blackbody_ramp(n: usize) -> Vec<u8> {
    let gauss = |x: f64, a: f64, mu: f64, s1: f64, s2: f64| {
        let t = (x - mu) / if x < mu { s1 } else { s2 };
        a * (-0.5 * t * t).exp()
    };
    // CIE 1931 colour matching, multi-lobe Gaussian fit (Wyman et al.).
    let x_bar = |w| {
        gauss(w, 1.056, 599.8, 37.9, 31.0)
            + gauss(w, 0.362, 442.0, 16.0, 26.7)
            + gauss(w, -0.065, 501.1, 20.4, 26.2)
    };
    let y_bar = |w| gauss(w, 0.821, 568.8, 46.9, 40.5) + gauss(w, 0.286, 530.9, 16.3, 31.1);
    let z_bar = |w| gauss(w, 1.217, 437.0, 11.8, 36.0) + gauss(w, 0.681, 459.0, 26.0, 13.8);
    let mut out = Vec::with_capacity(n * 4);
    for i in 0..n {
        let t = if n > 1 {
            i as f64 / (n - 1) as f64
        } else {
            0.0
        };
        let kelvin = 800.0 + t * (6500.0 - 800.0);
        let (mut x, mut y, mut z) = (0.0, 0.0, 0.0);
        let mut w = 380.0;
        while w <= 780.0 {
            let l = w * 1e-9;
            let e = (1.4388e-2 / (l * kelvin)).exp() - 1.0;
            let radiance = if e > 0.0 {
                3.7418e-16 / (l.powi(5) * e)
            } else {
                0.0
            };
            x += radiance * x_bar(w);
            y += radiance * y_bar(w);
            z += radiance * z_bar(w);
            w += 5.0;
        }
        let y = if y > 0.0 { y } else { 1e-9 };
        let (x, z) = (x / y, z / y);
        let rgb = [
            3.2406 * x - 1.5372 - 0.4986 * z,
            -0.9689 * x + 1.8758 + 0.0415 * z,
            0.0557 * x - 0.2040 + 1.0570 * z,
        ]
        .map(|c: f64| c.max(0.0) * t.powf(0.65));
        let m = rgb.iter().copied().fold(1.0, f64::max);
        out.extend(rgb.map(|c| ((c / m).min(1.0) * 255.0) as u8));
        out.push(255);
    }
    out
}

impl Renderer {
    /// A different sample count uses the same uploaded scene assets.
    pub(crate) fn take_scene_assets(&mut self, previous: &mut Self) {
        self.resident = std::mem::take(&mut previous.resident);
        self.fields = std::mem::take(&mut previous.fields);
        self.prepared = std::mem::take(&mut previous.prepared);
        self.frame = std::mem::take(&mut previous.frame);
        std::mem::swap(&mut self.light, &mut previous.light);
        std::mem::swap(&mut self.scene_grids, &mut previous.scene_grids);
    }

    /// Whether a volume drawn since the last ask is to be drawn again in
    /// full: its light or smoke changed frame after frame, by a script or a
    /// kit, say, and no pointer release brings the next frame.
    pub(crate) fn take_unfinished(&mut self) -> bool {
        std::mem::take(&mut self.unfinished)
    }

    /// What the scene's lights light in this view, and how many frames in a
    /// row that has changed.
    fn changes(&self, frame: &Frame<'_>) -> (Option<Lit>, u32) {
        let lit = Lit::of(frame);
        let changes = (self.prepared.get(&frame.view))
            .filter(|p| lit.is_some() && p.lit.is_some() && p.lit != lit)
            .map_or(0, |p| p.changes + 1);
        (lit, changes)
    }

    /// Whether every volume draws with the moving budget, and whether those
    /// the scene lights draw with it and a coarser light grid. One change
    /// draws in full at once; from the second in a row on, quickly.
    fn pace(&mut self, frame: &Frame<'_>, changes: u32) -> (bool, bool) {
        let busy = BUSY.get();
        let moved = (self.prepared.get(&frame.view)).is_some_and(|p| p.camera != *frame.camera);
        self.unfinished |= changes > 1 && !busy;
        (busy || moved, busy || changes > 1)
    }

    pub(crate) fn forget_view(&mut self, view: u32) {
        self.prepared.remove(&view);
    }

    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, targets: Targets) -> Self {
        let multi = targets.samples > 1;
        let source = shader_source(multi, false);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Operandi VDB volume shader"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let layout = Self::bind_layout(device, multi);
        let pipeline = pipeline(device, &shader, &[&layout], targets);
        let sampler = Self::sampler(device);
        let ramp = Self::ramp(device, queue);
        let no_field = Self::no_field(device, queue);
        let light = LightGrids::new(device, &shader);
        Self {
            pipeline,
            layout,
            sampler,
            ramp,
            fields: HashMap::new(),
            no_field,
            resident: HashMap::new(),
            prepared: HashMap::new(),
            frame: 0,
            light,
            targets,
            scene: None,
            scene_grids: None,
            unfinished: false,
        }
    }

    /// The bindings of the ray marcher: camera, volume settings, brick
    /// atlas, indirection, blackbody ramp, sampler, scene depth and
    /// deformation field.
    fn bind_layout(device: &wgpu::Device, multi: bool) -> wgpu::BindGroupLayout {
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let uniform = |binding, visibility| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let texture =
            |binding, sample_type, view_dimension, multisampled| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: fragment,
                ty: wgpu::BindingType::Texture {
                    sample_type,
                    view_dimension,
                    multisampled,
                },
                count: None,
            };
        let both = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Operandi VDB volume"),
            entries: &[
                uniform(0, both),
                uniform(1, both),
                texture(
                    2,
                    wgpu::TextureSampleType::Float { filterable: true },
                    wgpu::TextureViewDimension::D3,
                    false,
                ),
                texture(
                    3,
                    wgpu::TextureSampleType::Uint,
                    wgpu::TextureViewDimension::D3,
                    false,
                ),
                texture(
                    4,
                    wgpu::TextureSampleType::Float { filterable: true },
                    wgpu::TextureViewDimension::D2,
                    false,
                ),
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: fragment,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                texture(
                    6,
                    wgpu::TextureSampleType::Depth,
                    wgpu::TextureViewDimension::D2,
                    multi,
                ),
                texture(
                    7,
                    wgpu::TextureSampleType::Float { filterable: false },
                    wgpu::TextureViewDimension::D3,
                    false,
                ),
                texture(
                    8,
                    wgpu::TextureSampleType::Float { filterable: true },
                    wgpu::TextureViewDimension::D3,
                    false,
                ),
            ],
        })
    }

    fn sampler(device: &wgpu::Device) -> wgpu::Sampler {
        device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Operandi VDB volume"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        })
    }

    /// The blackbody colours fire is drawn with.
    fn ramp(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
        const RAMP: usize = 256;
        device
            .create_texture_with_data(
                queue,
                &wgpu::TextureDescriptor {
                    label: Some("Operandi blackbody ramp"),
                    size: wgpu::Extent3d {
                        width: RAMP as u32,
                        height: 1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
                wgpu::util::TextureDataOrder::LayerMajor,
                &blackbody_ramp(RAMP),
            )
            .create_view(&Default::default())
    }

    /// The field bound for an undeformed volume (never read).
    fn no_field(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
        field_texture(
            device,
            queue,
            &DeformField {
                box_to_item: glam::DMat4::IDENTITY,
                dims: glam::DVec3::ONE,
                cells: [1, 1, 1],
                rest: vec![[0.0; 4]; 8],
                shrink: 1.0,
            },
        )
    }

    fn upload(device: &wgpu::Device, queue: &wgpu::Queue, b: &Bricks) -> Resident {
        let size3 = |d: [u32; 3]| wgpu::Extent3d {
            width: d[0],
            height: d[1],
            depth_or_array_layers: d[2],
        };
        let texture = |label, size, format, bytes: &[u8]| {
            device
                .create_texture_with_data(
                    queue,
                    &wgpu::TextureDescriptor {
                        label: Some(label),
                        size,
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D3,
                        format,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    },
                    wgpu::util::TextureDataOrder::LayerMajor,
                    bytes,
                )
                .create_view(&Default::default())
        };
        // Written straight into one buffer: a small Vec per voxel made a
        // new smoke frame cost the window about half its time in playback.
        let mut atlas_bytes = Vec::with_capacity(b.atlas.len() * 4);
        for [d, t] in &b.atlas {
            atlas_bytes.extend_from_slice(&d.to_le_bytes());
            atlas_bytes.extend_from_slice(&t.to_le_bytes());
        }
        let mut indirection_bytes = Vec::with_capacity(b.indirection.len() * 4);
        for slot in &b.indirection {
            indirection_bytes.extend_from_slice(&slot.to_le_bytes());
        }
        Resident {
            atlas: texture(
                "Operandi VDB brick atlas",
                size3(b.atlas_bricks.map(|n| n * BRICK as u32)),
                wgpu::TextureFormat::Rg16Float,
                &atlas_bytes,
            ),
            indirection: texture(
                "Operandi VDB indirection",
                size3(b.slots),
                wgpu::TextureFormat::R32Uint,
                &indirection_bytes,
            ),
            used: 0,
        }
    }
}

/// The ray marcher's pipeline: the box's faces, blended premultiplied
/// over the view.
pub(crate) fn pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layouts: &[&wgpu::BindGroupLayout],
    targets: Targets,
) -> wgpu::RenderPipeline {
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Operandi VDB volume"),
        bind_group_layouts: layouts,
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Operandi VDB volume"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs"),
            targets: &[Some(wgpu::ColorTargetState {
                format: targets.color,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        // Every face: the shader keeps the far ones (see `fs`).
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: targets.samples,
            ..Default::default()
        },
        multiview: None,
        cache: None,
    })
}

impl KindRenderer for Renderer {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn prepare(&mut self, frame: &Frame<'_>, encoder: &mut wgpu::CommandEncoder) {
        self.frame += 1;
        let (lit, changes) = self.changes(frame);
        let (moving, changing) = self.pace(frame, changes);
        let camera = frame
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Operandi VDB camera"),
                contents: &frame
                    .camera
                    .iter()
                    .flat_map(|f| f.to_le_bytes())
                    .collect::<Vec<u8>>(),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let mut groups = Vec::new();
        for draw in frame.items {
            let Some(p) = draw.payload.downcast_ref::<Payload>() else {
                continue;
            };
            let key = Arc::as_ptr(&p.bricks) as usize;
            let resident = &mut self
                .resident
                .entry(key)
                .or_insert_with(|| {
                    (
                        p.bricks.clone(),
                        Self::upload(frame.device, frame.queue, &p.bricks),
                    )
                })
                .1;
            resident.used = self.frame;
            let field = p.field.as_ref().map(|f| {
                let entry = self
                    .fields
                    .entry(Arc::as_ptr(f) as usize)
                    .or_insert_with(|| (f.clone(), field_texture(frame.device, frame.queue, f), 0));
                entry.2 = self.frame;
                &entry.1
            });
            let samples = if moving || (changing && p.volume.scene_lights) {
                MOVING_SAMPLES
            } else {
                STILL_SAMPLES
            };
            let (rows, scene) = uniform(frame, draw, p, samples);
            let settings = frame
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Operandi VDB volume settings"),
                    contents: &rows,
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let field = field.unwrap_or(&self.no_field);
            let made = light_made(&rows, p);
            let sources = Sources {
                settings: &settings,
                atlas: &resident.atlas,
                indirection: &resident.indirection,
                sampler: &self.sampler,
                field,
            };
            let light = if let Some(lights) = &scene {
                self.scene_grids
                    .get_or_insert_with(|| SceneGrids::new(frame.device))
                    .grid(
                        frame,
                        encoder,
                        (draw.item, self.frame),
                        made,
                        lights,
                        &sources,
                        changing,
                    )
            } else {
                self.light
                    .grid(frame.device, encoder, draw.item, made, sources, self.frame)
            };
            let group = frame.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Operandi VDB volume"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: camera.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: settings.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&resident.atlas),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&resident.indirection),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(&self.ramp),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: wgpu::BindingResource::TextureView(frame.depth),
                    },
                    wgpu::BindGroupEntry {
                        binding: 7,
                        resource: wgpu::BindingResource::TextureView(field),
                    },
                    wgpu::BindGroupEntry {
                        binding: 8,
                        resource: wgpu::BindingResource::TextureView(light),
                    },
                ],
            });
            groups.push((group, scene.is_some()));
        }
        let camera = *frame.camera;
        let scene = groups.iter().any(|(_, scene)| *scene).then(|| {
            self.scene
                .get_or_insert_with(|| SceneDraw::new(frame.device, &self.layout, self.targets))
                .group(frame)
        });
        let prepared = Prepared {
            groups,
            scene: scene.flatten(),
            camera,
            lit,
            changes,
        };
        self.prepared.insert(frame.view, prepared);
        // Volumes not drawn in any view for a while leave the card.
        let now = self.frame;
        self.resident
            .retain(|_, (_, r)| now.saturating_sub(r.used) < 120);
        // A field is replaced on every deformer change: drop old ones soon.
        self.fields
            .retain(|_, (_, _, used)| now.saturating_sub(*used) < 8);
        self.light.forget_unused(now);
        if let Some(grids) = &mut self.scene_grids {
            grids.forget_unused(now);
        }
    }

    fn blends(&self, view: u32) -> bool {
        self.prepared
            .get(&view)
            .is_some_and(|p| !p.groups.is_empty())
    }

    fn draw_blended(&self, pass: &mut wgpu::RenderPass<'_>, view: u32) {
        let Some(p) = self.prepared.get(&view) else {
            return;
        };
        // In their order, so smoke in front still covers smoke behind.
        for (group, scene) in &p.groups {
            match (&self.scene, &p.scene) {
                (Some(draw), Some(lights)) if *scene => draw.bind(pass, lights),
                _ => pass.set_pipeline(&self.pipeline),
            }
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..36, 0..1);
        }
    }
}

/// A deformation field as a 3D texture of rest texels (RGBA32F: half
/// floats would be a texel off on a big volume).
fn field_texture(device: &wgpu::Device, queue: &wgpu::Queue, f: &DeformField) -> wgpu::TextureView {
    let [nx, ny, nz] = f.counts();
    let bytes: Vec<u8> = f
        .rest
        .iter()
        .flat_map(|r| r.iter().flat_map(|c| c.to_le_bytes()))
        .collect();
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("Operandi VDB deformation field"),
                size: wgpu::Extent3d {
                    width: nx as u32,
                    height: ny as u32,
                    depth_or_array_layers: nz as u32,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format: wgpu::TextureFormat::Rgba32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &bytes,
        )
        .create_view(&Default::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_volume_keeps_its_steps_and_a_view_filling_one_gets_fewer() {
        // A quarter of a 1080p view: within the still budget as set.
        let small = budget(
            192,
            6,
            true,
            0.25 * 1920.0 * 1080.0 / 4.0,
            400.0,
            STILL_SAMPLES,
        );
        assert_eq!(small, (192, 6));
        // The whole view: the shadow rays go down first, then the view ray,
        // and the cost ends within the budget.
        let whole = 1920.0 * 1080.0;
        let (steps, shadow) = budget(192, 6, true, whole, 400.0, STILL_SAMPLES);
        assert!(shadow < 6 && steps < 192, "{steps} {shadow}");
        let cost = whole * f64::from(steps) * (1.0 + f64::from(shadow));
        assert!(cost <= STILL_SAMPLES * 1.01, "{cost}");
        // Moving takes fewer still, never below the floor.
        let (moving, _) = budget(192, 6, true, whole, 400.0, MOVING_SAMPLES);
        assert!(
            moving < steps && f64::from(moving) >= FEWEST_STEPS,
            "{moving}"
        );
        // Without shadow rays their steps cost nothing and stay.
        assert_eq!(
            budget(192, 6, false, 1000.0, 400.0, STILL_SAMPLES),
            (192, 6)
        );
    }

    #[test]
    fn a_box_covers_its_screen_rectangle_or_the_whole_view_behind_the_eye() {
        use glam::{DMat4, DVec3};
        // Eye at z = 5 looking down -z, 90° wide: x/z and y/z are the NDC.
        let mut camera = [0f32; 24];
        camera[0..3].copy_from_slice(&[0.0, 0.0, 5.0]);
        camera[4..7].copy_from_slice(&[1.0, 0.0, 0.0]);
        camera[8..11].copy_from_slice(&[0.0, 1.0, 0.0]);
        camera[12..15].copy_from_slice(&[0.0, 0.0, -1.0]);
        camera[16..19].copy_from_slice(&[1.0, 1.0, 1.0]);
        let size = [1000, 1000];
        // A unit box 4 to 5 units away, centred: its near face spans an
        // eighth of each axis, 1/64 of the view.
        let at = DMat4::from_translation(DVec3::new(-0.5, -0.5, 0.0));
        let covered = covered_pixels(&camera, size, at, DVec3::ONE);
        assert!((covered - 1.0e6 / 64.0).abs() < 1.0, "{covered}");
        // The eye inside the box: all of it.
        let around = DMat4::from_translation(DVec3::new(-1.0, -1.0, 4.0));
        assert_eq!(
            covered_pixels(&camera, size, around, DVec3::splat(2.0)),
            1.0e6
        );
    }

    #[test]
    fn the_blackbody_ramp_runs_from_dark_red_to_white() {
        let ramp = blackbody_ramp(256);
        assert_eq!(ramp.len(), 256 * 4);
        let at = |i: usize| [ramp[i * 4], ramp[i * 4 + 1], ramp[i * 4 + 2]];
        assert_eq!(at(0), [0, 0, 0], "the coldest entry is black");
        let warm = at(64);
        assert!(
            warm[0] > warm[1] && warm[1] > warm[2],
            "warm is red-orange: {warm:?}"
        );
        let hot = at(255);
        assert!(
            hot.iter().all(|&c| c > 150),
            "the hottest is near white: {hot:?}"
        );
    }

    #[test]
    fn sparse_brick_edges_blend_on_both_sides_on_the_gpu() {
        let Some(state) = crate::performance_tests::headless_gpu() else {
            println!("no graphics device; skipped");
            return;
        };
        let (device, queue) = (&state.device, &state.queue);
        let file = std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/volumes/sphere.vdb"
        ));
        let mut bricks = operandi_core::volume_bricks::load(file, &Default::default()).unwrap();
        // One occupied brick touching two empty ones. The filled atlas
        // slot has density and heat 1 everywhere (half-float 1 = 0x3c00).
        bricks.slots = [3, 1, 1];
        bricks.indirection = vec![u32::MAX, 0, u32::MAX];
        bricks.atlas_bricks = [1, 1, 1];
        bricks.atlas = vec![[0x3c00; 2]; BRICK.pow(3) as usize];
        let textures = Renderer::upload(device, queue, &bricks);
        let source = shader_source(false, false)
            + r#"
@group(0) @binding(8) var<storage, read_write> result: array<vec2<f32>>;
@compute @workgroup_size(1) fn edge_samples(@builtin(global_invocation_id) id: vec3<u32>) {
  let points = array<f32, 5>(7.75, 8.25, 15.75, 16.25, 20.0);
  result[id.x] = sample_volume(vec3<f32>(points[id.x], 4.0, 4.0));
}
"#;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("VDB brick edge samples"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            module: &module,
            entry_point: Some("edge_samples"),
            layout: None,
            label: None,
            compilation_options: Default::default(),
            cache: None,
        });
        let mut uniform = [0.0f32; 84];
        uniform[36..39].copy_from_slice(&[1.0, 1.0, 1.0]); // atlas
        uniform[68..71].copy_from_slice(&[24.0, 8.0, 8.0]); // rest_dims
        let params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: &uniform
                .iter()
                .flat_map(|x| x.to_le_bytes())
                .collect::<Vec<_>>(),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 40,
                usage,
                mapped_at_creation: false,
            })
        };
        let output = buffer(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
        let read = buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&textures.atlas),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&textures.indirection),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: output.as_entire_binding(),
                },
            ],
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(5, 1, 1);
        }
        encoder.copy_buffer_to_buffer(&output, 0, &read, 0, 40);
        queue.submit([encoder.finish()]);
        read.slice(..)
            .map_async(wgpu::MapMode::Read, |result| result.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let bytes = read.slice(..).get_mapped_range();
        let expected = [0.25, 0.25, 0.75, 0.75, 0.75, 0.75, 0.25, 0.25, -1.0, 0.0];
        for (b, want) in bytes.as_chunks::<4>().0.iter().zip(expected) {
            assert_eq!(f32::from_le_bytes(*b), want);
        }
    }

    #[test]
    fn the_shader_compiles_for_single_and_multisampled_depth() {
        for (multi, scene) in [(false, false), (true, false), (false, true), (true, true)] {
            let source = shader_source(multi, scene);
            crate::material_gpu::valid(&source).expect("the volume shader validates");
            // A volume lit by its own light carries nothing for the scene's.
            assert_eq!(source.contains("viewport_lights"), scene);
            assert_eq!(source.contains("light_at(p)"), !scene);
        }
    }
}
