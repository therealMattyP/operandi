//! The light grids of volumes lit by the scene's lights (Use Scene Lights,
//! volume_scene_lights.rs): how much of each light gets through the smoke
//! to each cell, one channel per light.
//!
//! The item's own light marches from every cell toward the light, up to
//! 256 steps (volume_light.rs). With four lights that took over half a
//! second on a laptop, and a dragged light makes its shadow again every
//! frame (#2543). Here the smoke's depth doubles instead: a first pass adds
//! up a short stretch from each cell toward the light, then each pass adds
//! to a cell's stretch the equally long one that starts where it ends. All
//! cells on a line through the light look the same way along it, so seven
//! passes of one lookup reach as far as 256 steps.
//!
//! Only the lights that moved are made again. While a light or the smoke
//! keeps changing (dragged, playback) the grid is made at half the cells
//! per axis, and at full size in the first frame after.
use super::volume_gpu::shader_source;
use super::volume_light::{Made, Sources};
use super::volume_scene_lights::{MOST_LIGHTS, SceneRows};
use crate::item_kinds_gpu::Frame;
use egui_wgpu::wgpu::{self, util::DeviceExt};

/// Most steps toward a light, as the item's own light takes (LIGHT_STEPS).
const MOST_STEPS: f32 = 256.0;
/// Samples the first pass takes along its stretch.
const FIRST_SAMPLES: f32 = 2.0;
/// Cells per axis while busy: one for this many.
const BUSY_SHARE: u32 = 2;
/// Frames a grid (and the textures it is made with) stays when not drawn.
const KEPT_FRAMES: u64 = 120;
const WORKING_FRAMES: u64 = 8;

struct Grid {
    made: Made,
    lights: Vec<[f32; 4]>,
    view: wgpu::TextureView,
    used: u64,
}

/// Textures a grid of one size is made with, kept between drag frames.
struct Working {
    /// The smoke's depth so far, read from one and written to the other.
    depth: [wgpu::TextureView; 2],
    /// Where the finished grid goes; the grid's last texture comes back.
    spare: wgpu::TextureView,
    used: u64,
}

pub(crate) struct SceneGrids {
    first: wgpu::ComputePipeline,
    double: wgpu::ComputePipeline,
    finish: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    /// By item.
    grids: std::collections::HashMap<u64, Grid>,
    /// By size.
    working: std::collections::HashMap<[u32; 3], Working>,
}

/// How a grid's passes reach Shadow Reach: the first pass's stretch in
/// voxels, and how many passes double it.
fn stretches(rows: &SceneRows, size: [u32; 3]) -> (f32, u32) {
    let cell = (rows.dims / glam::UVec3::from(size).as_dvec3()).max_element() as f32;
    stretches_for(rows.reach, rows.shadow_steps, cell)
}

fn stretches_for(reach: f32, shadow_steps: f32, cell: f32) -> (f32, u32) {
    // Shadow Steps as in `light_grid`: 6 puts samples half a cell apart.
    let spacing = (cell * 3.0 / shadow_steps.max(1.0)).max(0.5);
    let steps = (reach / spacing).ceil().clamp(1.0, MOST_STEPS);
    let doublings = (steps / FIRST_SAMPLES).log2().ceil().max(0.0) as u32;
    (reach / (1u32 << doublings) as f32, doublings)
}

/// The lights of `now` to make again in a grid made for `before`.
fn moved(before: Option<&[[f32; 4]]>, now: &[[f32; 4]]) -> Vec<usize> {
    let before = before.filter(|b| b.len() == now.len());
    (0..now.len())
        .filter(|&k| before.is_none_or(|b| b[k] != now[k]))
        .collect()
}

impl SceneGrids {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Operandi VDB scene light grid"),
            source: wgpu::ShaderSource::Wgsl(grid_source().into()),
        });
        let layout = layout(device);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Operandi VDB scene light grid"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = |entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        Self {
            first: pipeline("first_stretch"),
            double: pipeline("double_stretch"),
            finish: pipeline("finish_grid"),
            layout,
            grids: Default::default(),
            working: Default::default(),
        }
    }

    /// Item `item`'s grid, its moved lights made again on `encoder`. `made`
    /// is what the full-size grid is made from besides the lights.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn grid(
        &mut self,
        frame: &Frame<'_>,
        encoder: &mut wgpu::CommandEncoder,
        (item, now): (u64, u64),
        made: Made,
        rows: &SceneRows,
        sources: &Sources<'_>,
        busy: bool,
    ) -> &wgpu::TextureView {
        let lights = &rows.lights;
        let is = |g: &Grid, made: &Made| g.made == *made && g.lights == *lights;
        let old = self.grids.get(&item);
        let mut made = made;
        // A full-size grid that still holds stays, busy or not.
        if busy && !old.is_some_and(|g| is(g, &made)) {
            made.size = made.size.map(|n| n.div_ceil(BUSY_SHARE));
        }
        if !old.is_some_and(|g| is(g, &made)) {
            let old = self.grids.remove(&item).filter(|g| g.made == made);
            let which = moved(old.as_ref().map(|g| g.lights.as_slice()), lights);
            let old = old.map(|g| g.view);
            let view = self.make(
                frame.device,
                encoder,
                (made.size, rows),
                &which,
                old,
                sources,
                now,
            );
            let lights = lights.clone();
            let grid = Grid {
                made,
                lights,
                view,
                used: now,
            };
            self.grids.insert(item, grid);
        }
        let grid = self.grids.get_mut(&item).expect("made above");
        grid.used = now;
        &grid.view
    }

    /// A grid with the lights `which` made again and the others as in `old`.
    #[allow(clippy::too_many_arguments)]
    fn make(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        (size, rows): ([u32; 3], &SceneRows),
        which: &[usize],
        old: Option<wgpu::TextureView>,
        sources: &Sources<'_>,
        now: u64,
    ) -> wgpu::TextureView {
        let work = self.working.entry(size).or_insert_with(|| Working {
            depth: [texture(device, size), texture(device, size)],
            spare: texture(device, size),
            used: now,
        });
        work.used = now;
        let (mut stretch, doublings) = stretches(rows, size);
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Operandi VDB scene light grid"),
            timestamp_writes: None,
        });
        let mut run = |pipeline: &wgpu::ComputePipeline, stretch, from, old, to| {
            let params = pass_params(device, which, stretch);
            let group = group(device, &self.layout, sources, &params, [from, old, to]);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            let [x, y, z] = size.map(|n| n.div_ceil(4));
            pass.dispatch_workgroups(x, y, z);
        };
        let [mut from, mut to] = work.depth.each_ref();
        let kept = old.as_ref().unwrap_or(from);
        run(&self.first, stretch, from, from, to);
        for _ in 0..doublings {
            std::mem::swap(&mut from, &mut to);
            run(&self.double, stretch, from, from, to);
            stretch *= 2.0;
        }
        run(&self.finish, stretch, to, kept, &work.spare);
        drop(pass);
        let next = old.unwrap_or_else(|| texture(device, size));
        std::mem::replace(&mut work.spare, next)
    }

    /// Grids not drawn for a while leave the card, and sooner the textures
    /// they are made with.
    pub(crate) fn forget_unused(&mut self, now: u64) {
        self.grids
            .retain(|_, g| now.saturating_sub(g.used) < KEPT_FRAMES);
        self.working
            .retain(|_, w| now.saturating_sub(w.used) < WORKING_FRAMES);
    }
}

/// One pass's settings: the lights it makes (-1 for none) and its stretch.
fn pass_params(device: &wgpu::Device, which: &[usize], stretch: f32) -> wgpu::Buffer {
    let mut rows = [[-1.0f32; MOST_LIGHTS], [stretch, 0.0, 0.0, 0.0]];
    for (slot, k) in rows[0].iter_mut().zip(which) {
        *slot = *k as f32;
    }
    let bytes: Vec<u8> = rows
        .as_flattened()
        .iter()
        .flat_map(|f| f.to_le_bytes())
        .collect();
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Operandi VDB scene light pass"),
        contents: &bytes,
        usage: wgpu::BufferUsages::UNIFORM,
    })
}

fn texture(device: &wgpu::Device, size: [u32; 3]) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("Operandi VDB scene light grid"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: size[2],
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

fn layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty,
        count: None,
    };
    let uniform = wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let texture = |sample_type| wgpu::BindingType::Texture {
        sample_type,
        view_dimension: wgpu::TextureViewDimension::D3,
        multisampled: false,
    };
    let smooth = texture(wgpu::TextureSampleType::Float { filterable: true });
    let exact = texture(wgpu::TextureSampleType::Float { filterable: false });
    let out = wgpu::BindingType::StorageTexture {
        access: wgpu::StorageTextureAccess::WriteOnly,
        format: wgpu::TextureFormat::Rgba16Float,
        view_dimension: wgpu::TextureViewDimension::D3,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Operandi VDB scene light grid"),
        entries: &[
            entry(1, uniform),
            entry(2, smooth),
            entry(3, texture(wgpu::TextureSampleType::Uint)),
            entry(
                5,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
            entry(7, exact),
            entry(8, smooth),
            entry(9, out),
            entry(10, uniform),
            entry(11, exact),
        ],
    })
}

fn group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    s: &Sources<'_>,
    params: &wgpu::Buffer,
    [from, old, to]: [&wgpu::TextureView; 3],
) -> wgpu::BindGroup {
    let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
    let texture = |binding, view| entry(binding, wgpu::BindingResource::TextureView(view));
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Operandi VDB scene light grid"),
        layout,
        entries: &[
            entry(1, s.settings.as_entire_binding()),
            texture(2, s.atlas),
            texture(3, s.indirection),
            entry(5, wgpu::BindingResource::Sampler(s.sampler)),
            texture(7, s.field),
            texture(8, from),
            texture(9, to),
            entry(10, params.as_entire_binding()),
            texture(11, old),
        ],
    })
}

fn grid_source() -> String {
    shader_source(false, true) + SHADER
}

/// The passes, after the ray marcher's shader (it samples the smoke).
/// `light_tex` holds the smoke's depth so far, `light_out` takes the next.
const SHADER: &str = r#"
// (the lights made, -1 for none), (the stretch in voxels, 0, 0, 0)
struct ScenePass { which: vec4<f32>, stretch: vec4<f32> };
@group(0) @binding(10) var<uniform> stage: ScenePass;
@group(0) @binding(11) var old_grid: texture_3d<f32>;

// Deep enough to be black, and far from a half float's largest value.
const MOST_DEPTH: f32 = 1e4;

fn cell_place(id: vec3<u32>) -> vec3<f32> {
  return (vec3<f32>(id) + 0.5) / vec3<f32>(textureDimensions(light_out)) * vol.dims.xyz;
}

// The way from `p` toward light `k`, and how far off it is.
fn toward_light(k: i32, p: vec3<f32>) -> vec4<f32> {
  let l = vol.scene_light[k];
  if (l.w < 0.5) { return vec4<f32>(l.xyz, 1e30); }
  let to = l.xyz - p;
  let far = length(to);
  return vec4<f32>(to / max(far, 1e-6), far);
}

@compute @workgroup_size(4, 4, 4) fn first_stretch(@builtin(global_invocation_id) id: vec3<u32>) {
  if (any(id >= textureDimensions(light_out))) { return; }
  let p = cell_place(id);
  let dv = stage.stretch.x * 0.5;
  var depth = vec4<f32>(0.0);
  for (var c = 0; c < 4; c = c + 1) {
    let k = i32(stage.which[c]);
    if (k < 0) { break; }
    let way = toward_light(k, p);
    for (var i = 0; i < 2; i = i + 1) {
      let t = (f32(i) + 0.5) * dv;
      let q = p + way.xyz * t;
      if (t >= way.w || !inside(q)) { break; }
      depth[c] = depth[c] + max(sample_at(q).x, 0.0) * vol.march.y * dv;
    }
  }
  textureStore(light_out, id, min(depth, vec4<f32>(MOST_DEPTH)));
}

@compute @workgroup_size(4, 4, 4) fn double_stretch(@builtin(global_invocation_id) id: vec3<u32>) {
  if (any(id >= textureDimensions(light_out))) { return; }
  let p = cell_place(id);
  var depth = textureLoad(light_tex, id, 0);
  for (var c = 0; c < 4; c = c + 1) {
    let k = i32(stage.which[c]);
    if (k < 0) { break; }
    let way = toward_light(k, p);
    let q = p + way.xyz * stage.stretch.x;
    if (stage.stretch.x >= way.w || !inside(q)) { continue; }
    depth[c] = depth[c] + textureSampleLevel(light_tex, smooth_sampler, q / vol.dims.xyz, 0.0)[c];
  }
  textureStore(light_out, id, min(depth, vec4<f32>(MOST_DEPTH)));
}

@compute @workgroup_size(4, 4, 4) fn finish_grid(@builtin(global_invocation_id) id: vec3<u32>) {
  if (any(id >= textureDimensions(light_out))) { return; }
  let depth = textureLoad(light_tex, id, 0);
  var through = textureLoad(old_grid, id, 0);
  for (var c = 0; c < 4; c = c + 1) {
    let k = i32(stage.which[c]);
    if (k < 0) { break; }
    through[k] = exp(-depth[c] * vol.shadow.x);
  }
  textureStore(light_out, id, through);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_passes_reach_as_far_as_the_steps_they_replace() {
        // 256 steps one voxel apart: two samples doubled seven times.
        assert_eq!(stretches_for(256.0, 6.0, 2.0), (2.0, 7));
        // A coarser grid takes one pass fewer.
        assert_eq!(stretches_for(256.0, 6.0, 4.0), (4.0, 6));
        for (reach, steps, cell) in [(1.0, 0.0, 1.0), (37.0, 6.0, 1.0), (1e4, 32.0, 8.0)] {
            let (first, doublings) = stretches_for(reach, steps, cell);
            assert!((first * (1u32 << doublings) as f32 - reach).abs() < 1e-2);
            assert!(doublings <= 7);
        }
    }

    #[test]
    fn only_a_moved_light_is_made_again() {
        let a = [[0.0, 1.0, 0.0, 0.0], [5.0, 5.0, 5.0, 1.0]];
        let mut b = a;
        b[1][0] = 6.0;
        assert_eq!(moved(Some(&a), &b), vec![1]);
        assert_eq!(moved(Some(&a[..1]), &b), vec![0, 1]);
        assert_eq!(moved(None, &b), vec![0, 1]);
    }

    #[test]
    fn the_shader_compiles() {
        crate::material_gpu::valid(&grid_source()).expect("the scene light grid validates");
    }
}
