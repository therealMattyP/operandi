//! Scene lights on VDB Volumes in the Advanced viewport (Use Scene
//! Lights, volume.rs in the core). The ray marcher (volume_gpu.rs) reads
//! the view's own light table and shadow maps (viewport_lighting.wgsl,
//! gpu/advanced_shadows.rs), so smoke takes the lights' colour,
//! intensity, falloff, cones and IES profiles, and the meshes' shadows,
//! as the surfaces do. Final renders light volumes with the scene's
//! lights as well (Cycles); the item's own light stays for views without
//! scene lights.
//!
//! Each volume takes its `MOST_LIGHTS` brightest lights (`pick`). Its
//! light grid (volume_scene_grid.rs) keeps how much of each gets through
//! the smoke, one channel per light, so the march reads all of them with
//! one lookup per sample.
//!
//! These volumes have a shader and pipeline of their own (`SceneDraw`), so
//! a volume lit by its own light costs what it did without all this.
use super::viewport_lighting::{Kind, Light};
use super::volume_gpu::{pipeline, shader_source};
use crate::item_kinds_gpu::{Frame, SceneLights, Targets};
use egui_wgpu::wgpu;
use glam::{DMat4, DVec3};

/// Most scene lights one volume takes: one per light grid channel.
pub(crate) const MOST_LIGHTS: usize = 4;

/// The lights of `lights` that light a volume centred at `centre`
/// (world): the brightest there, in the table's order, so a light keeps its
/// channel while another is dragged. The headlight is left out: it follows
/// the camera, so the smoke's shadows would be made again every frame of
/// an orbit.
pub(crate) fn pick(lights: &[Light], centre: DVec3) -> Vec<usize> {
    let mut scored: Vec<(usize, f32)> = lights
        .iter()
        .enumerate()
        .filter(|(_, light)| light.scene)
        .map(|(i, light)| (i, strength_at(light, centre.as_vec3())))
        .filter(|(_, s)| *s > 0.0 && s.is_finite())
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    scored.truncate(MOST_LIGHTS);
    let mut picked: Vec<usize> = scored.into_iter().map(|(i, _)| i).collect();
    picked.sort_unstable();
    picked
}

/// How bright `light` is at `p`: its radiance through its distance
/// falloff (as `viewport_light_ray`). Cones and shadows are left to the
/// shader, since part of the box may be in the light when its centre
/// isn't.
fn strength_at(light: &Light, p: glam::Vec3) -> f32 {
    let radiance = glam::Vec3::from_array(light.rows[2][..3].try_into().unwrap());
    if light.kind() == Kind::Directional {
        return radiance.max_element();
    }
    let d2 = light.origin().distance_squared(p).max(1e-8);
    radiance.max_element() * d2.powf(-0.5 * light.rows[1][3])
}

/// A volume's scene lights, as its shader reads them.
pub(crate) struct SceneRows {
    /// Each light's place in the light table.
    index: Vec<usize>,
    /// Toward each light in box space: a direction (w 0) or its place (w 1).
    pub(crate) lights: Vec<[f32; 4]>,
    /// The drawn box in voxels.
    pub(crate) dims: DVec3,
    /// Shadow Reach in voxels, and Shadow Steps.
    pub(crate) reach: f32,
    pub(crate) shadow_steps: f32,
}

impl SceneRows {
    /// The rows after the volume's own in its uniform (`FIELDS`).
    pub(crate) fn uniform(&self) -> Vec<f32> {
        let mut rows = [[0.0f32; 4]; 2 + MOST_LIGHTS];
        rows[0][0] = self.lights.len() as f32;
        for (k, (i, light)) in self.index.iter().zip(&self.lights).enumerate() {
            rows[1][k] = *i as f32;
            rows[2 + k] = *light;
        }
        rows.concat()
    }
}

/// The scene lights of a volume with box `dims`, or `None` when the view
/// has none that reach it: the item's own light shades it then.
pub(crate) fn rows(
    lights: Option<&SceneLights<'_>>,
    box_to_world: DMat4,
    dims: DVec3,
    (reach, shadow_steps): (f32, f32),
) -> Option<SceneRows> {
    let rows = rows_for(lights?.lights, box_to_world, dims)?;
    Some(SceneRows {
        reach,
        shadow_steps,
        ..rows
    })
}

/// [`rows`] with Shadow Reach and Steps still to fill in.
fn rows_for(lights: &[Light], box_to_world: DMat4, dims: DVec3) -> Option<SceneRows> {
    let world_to_box = box_to_world.inverse();
    if !world_to_box.is_finite() {
        return None;
    }
    let index = pick(lights, box_to_world.transform_point3(dims * 0.5));
    let place = |i: &usize| {
        let light = &lights[*i];
        if light.kind() == Kind::Directional {
            world_to_box
                .transform_vector3(-light.facing().as_dvec3())
                .normalize_or(DVec3::Y)
                .as_vec3()
                .extend(0.0)
                .to_array()
        } else {
            world_to_box
                .transform_point3(light.origin().as_dvec3())
                .as_vec3()
                .extend(1.0)
                .to_array()
        }
    };
    let lights = index.iter().map(place).collect();
    (!index.is_empty()).then_some(SceneRows {
        index,
        lights,
        dims,
        reach: 0.0,
        shadow_steps: 0.0,
    })
}

/// The pipeline of volumes lit by the scene's lights.
pub(crate) struct SceneDraw {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

impl SceneDraw {
    /// `volume` is the ray marcher's own bind group layout.
    pub(crate) fn new(
        device: &wgpu::Device,
        volume: &wgpu::BindGroupLayout,
        targets: Targets,
    ) -> Self {
        let source = shader_source(targets.samples > 1, true);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Operandi VDB volume shader (scene lights)"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let layout = layout(device);
        let pipeline = pipeline(device, &shader, &[volume, &layout], targets);
        Self { pipeline, layout }
    }

    /// The view's light table and shadow maps.
    pub(crate) fn group(&self, frame: &Frame<'_>) -> Option<wgpu::BindGroup> {
        let lights = frame.lights.as_ref()?;
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        Some(frame.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Operandi VDB scene lights"),
            layout: &self.layout,
            entries: &[
                entry(0, lights.table.as_entire_binding()),
                entry(1, wgpu::BindingResource::TextureView(lights.shadow_map)),
                entry(2, wgpu::BindingResource::Sampler(lights.compare)),
            ],
        }))
    }

    pub(crate) fn bind(&self, pass: &mut wgpu::RenderPass<'_>, lights: &wgpu::BindGroup) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, lights, &[]);
    }
}

/// The ray marcher's second bind group: the light table, the shadow
/// maps and their compare sampler, as the surfaces bind them.
fn layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let fragment = wgpu::ShaderStages::FRAGMENT;
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Operandi VDB scene lights"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: fragment,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: fragment,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: fragment,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                count: None,
            },
        ],
    })
}

/// The volume uniform's fields for its scene lights (`SceneRows::uniform`):
/// (count, 0, 0, 0), their places in the light table, and toward each in
/// box space.
pub(crate) const FIELDS: &str = "  scene: vec4<f32>,
  scene_index: vec4<f32>,
  scene_light: array<vec4<f32>, 4>,";

/// How the scene's lights shade a sample.
pub(crate) const LIGHT: &str = r#"      let shine = scene_light_at((vol.box_to_world * vec4<f32>(p, 1.0)).xyz, scene_through(p));
      let lit = vol.smoke.rgb * (vec3<f32>(vol.shadow.w) + (1.0 - vol.shadow.w) * shine);"#;

/// The ray marcher's scene lighting, added to its shader (volume_gpu.rs).
/// The light and shadow lookups follow viewport_lighting.wgsl's, with
/// three differences: smoke has no surface, so there is no normal offset
/// and no angle to the light; one filtered shadow compare per sample is
/// enough for something this soft; and smoke beyond the maps' depth (they
/// are fitted to the meshes, not the volumes) is shadowed by what lies
/// in front of it.
pub(crate) const SHADER: &str = r#"
@group(1) @binding(0) var<storage, read> viewport_lights: array<vec4<f32>>;
@group(1) @binding(1) var shadow_map: texture_depth_2d_array;
@group(1) @binding(2) var shadow_cmp: sampler_comparison;

fn shadow_record(layer: u32) -> u32 {
  return 1u + 6u * u32(viewport_lights[0].x) + 5u * layer;
}

fn volume_shadow_texel(layer: u32, p: vec3<f32>) -> f32 {
  let i = shadow_record(layer);
  let m = mat4x4<f32>(viewport_lights[i], viewport_lights[i+1u], viewport_lights[i+2u], viewport_lights[i+3u]);
  let clip = m * vec4<f32>(p, 1.0);
  if (clip.w <= 0.0) { return 1.0; }
  let q = clip.xyz / clip.w;
  let uv = vec2<f32>(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5);
  if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || q.z < 0.0) { return 1.0; }
  // The maps reach only as deep as the meshes do: smoke past them all is
  // in shadow wherever any of them is in the way.
  return textureSampleCompareLevel(shadow_map, shadow_cmp, uv, i32(layer), min(q.z, 1.0));
}

fn cube_face(d: vec3<f32>) -> u32 {
  let a = abs(d);
  if (a.x >= max(a.y, a.z)) { return select(0u, 1u, d.x < 0.0); }
  if (a.y >= a.z) { return select(2u, 3u, d.y < 0.0); }
  return select(4u, 5u, d.z < 0.0);
}

// How much of a light the meshes let through to world point `p`.
fn volume_light_visibility(origin: vec4<f32>, maps: vec2<f32>, p: vec3<f32>) -> f32 {
  let first = u32(maps.x);
  let count = u32(maps.y);
  if (count == 0u) { return 1.0; }
  if (count == 1u) { return volume_shadow_texel(first, p); }
  if (origin.w > 0.5) { return volume_shadow_texel(first + cube_face(p - origin.xyz), p); }
  let depth = dot(p - cam.eye.xyz, cam.forward.xyz);
  for (var i = 0u; i + 1u < count; i++) {
    let layer = first + i;
    if (depth <= viewport_lights[shadow_record(layer) + 4u].x) { return volume_shadow_texel(layer, p); }
  }
  return volume_shadow_texel(first + count - 1u, p);
}

fn ies_entry(at: u32, k: u32) -> f32 {
  return viewport_lights[at + 1u + k / 4u][k % 4u];
}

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

// Light record `i`'s share at world point `p`, from its centre: its
// falloff, cone, IES profile and emitter size, as viewport_light_ray.
fn volume_light_share(i: u32, p: vec3<f32>) -> f32 {
  let origin = viewport_lights[i];
  let facing = viewport_lights[i+1u];
  let colour = viewport_lights[i+2u];
  let u = viewport_lights[i+3u];
  let w = viewport_lights[i+4u];
  if (origin.w == 0.0) { return 1.0; }
  let delta = origin.xyz - p;
  let d2 = dot(delta, delta);
  if (d2 <= 1e-8) { return 0.0; }
  let l = delta * inverseSqrt(d2);
  var share = pow(d2, -0.5 * facing.w);
  let cosine = -dot(l, facing.xyz);
  if (origin.w == 2.0) {
    if (cosine <= colour.w) { return 0.0; }
    if (u.w > colour.w) { share *= smoothstep(colour.w, u.w, cosine); }
  }
  if (origin.w <= 2.0 && w.w > 0.5) {
    share *= viewport_ies(u32(w.w), -l, facing.xyz, w.xyz);
  }
  if (origin.w == 3.0) {
    let area = 4.0 * length(cross(u.xyz, w.xyz)) * select(1.0, 0.785398163, w.w > 0.5);
    share *= area * max(cosine, 0.0);
  }
  if (origin.w == 4.0) {
    let projected = length(cross(normalize(u.xyz + vec3<f32>(1e-12)), l));
    share *= 4.0 * length(cross(u.xyz, w.xyz)) * projected;
  }
  return share;
}

// How much of each light gets through the smoke to box-space point `p`.
fn scene_through(p: vec3<f32>) -> vec4<f32> {
  if (vol.shadow.x <= 0.001) { return vec4<f32>(1.0); }
  return textureSampleLevel(light_tex, smooth_sampler, p / vol.dims.xyz, 0.0);
}

// The volume's scene lights at world point `p`, each through the smoke
// (`through`: its light grid channel) and past the meshes' shadows.
fn scene_light_at(p: vec3<f32>, through: vec4<f32>) -> vec3<f32> {
  var sum = vec3<f32>(0.0);
  let table = u32(viewport_lights[0].x);
  for (var k = 0u; k < u32(vol.scene.x); k++) {
    let j = u32(vol.scene_index[k]);
    if (j >= table || through[k] <= 0.0) { continue; }
    let i = 1u + 6u * j;
    let share = volume_light_share(i, p);
    if (share <= 0.0) { continue; }
    let seen = volume_light_visibility(viewport_lights[i], viewport_lights[i+5u].zw, p);
    sum += viewport_lights[i+2u].rgb * (share * through[k] * seen);
  }
  return sum;
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn light(kind: f32, origin: [f32; 3], radiance: f32, falloff: f32, scene: bool) -> Light {
        Light {
            rows: [
                [origin[0], origin[1], origin[2], kind],
                [0.0, -1.0, 0.0, falloff],
                [radiance, radiance, radiance, -1.0],
                [0.0; 4],
                [0.0; 4],
                [1.0, 1.0, 0.0, 0.0],
            ],
            casts: true,
            scene,
            profile: None,
        }
    }

    #[test]
    fn a_volume_takes_its_brightest_scene_lights_and_not_the_headlight() {
        let lights = vec![
            light(0.0, [0.0; 3], 5.0, 0.0, false),
            // Far and squared falloff: 4 / 100.
            light(1.0, [10.0, 0.0, 0.0], 4.0, 2.0, true),
            light(0.0, [0.0; 3], 1.0, 0.0, true),
            light(1.0, [1.0, 0.0, 0.0], 2.0, 2.0, true),
            light(1.0, [0.0, 2.0, 0.0], 3.0, 1.0, true),
            light(1.0, [0.0, 0.0, 3.0], 0.0, 0.0, true),
            light(2.0, [0.0, 0.0, 9.0], 1.0, 2.0, true),
        ];
        assert_eq!(pick(&lights, DVec3::ZERO), vec![1, 2, 3, 4]);
    }

    #[test]
    fn rows_put_each_light_in_the_boxs_own_space() {
        // A box 10 voxels to the metre, its corner at x = 2.
        let box_to_world = DMat4::from_translation(DVec3::new(2.0, 0.0, 0.0))
            * DMat4::from_scale(DVec3::splat(0.1));
        let lights = vec![
            light(0.0, [0.0; 3], 1.0, 0.0, true),
            light(1.0, [3.0, 1.0, 0.0], 1.0, 0.0, true),
        ];
        let rows = rows_for(&lights, box_to_world, DVec3::splat(10.0))
            .unwrap()
            .uniform();
        assert_eq!(rows[0], 2.0);
        assert_eq!(&rows[4..6], &[0.0, 1.0]);
        // Toward the directional light: up (it faces down).
        assert_eq!(&rows[8..12], &[0.0, 1.0, 0.0, 0.0]);
        let at = &rows[12..16];
        assert!((at[0] - 10.0).abs() < 1e-4 && (at[1] - 10.0).abs() < 1e-4 && at[3] == 1.0);
        // Unused slots stay empty.
        assert_eq!(&rows[16..], &[0.0; 8]);
        // No light reaches it: the item's own light.
        assert!(rows_for(&[], box_to_world, DVec3::ONE).is_none());
        assert!(rows_for(&lights, DMat4::ZERO, DVec3::ONE).is_none());
    }
}
