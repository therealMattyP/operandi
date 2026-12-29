//! Simulated particles and material points in the viewport, drawn through
//! the item-kind hook (item_kinds_gpu.rs) in the main pass: one quad per
//! point showing a lit ball, depth-tested against the scene and written to
//! its depth, so whatever is in front of a ball hides it and balls cover
//! each other without a sort.
//!
//! A ball's depth is the sphere's, not the quad's: where a grain presses
//! into a wall, only the part in front of the wall shows. Its edge is
//! smoothed through the sample mask.
use crate::item_kinds_gpu::{Frame, KindDraw, KindRenderer, Targets};
use eframe::egui;
use egui_wgpu::wgpu::{self, util::DeviceExt};
use operandi_core::physics_particles::PointData;
use std::collections::HashMap;
use std::sync::Arc;

/// The item kind name for [`KindDraw::kind`].
pub const KIND: &str = "physics.points";

/// Bytes per point on the graphics card (two `vec4<f32>`: place and
/// size, then its own colour with 1 in `w`, or 0 there for the item's).
const POINT_BYTES: u64 = 32;

/// What a Particles item or a material body draws.
pub struct Payload {
    /// The points, in world space.
    pub data: Arc<PointData>,
    /// Every how manyth point draws.
    pub step: usize,
    /// A ball's radius in metres at size 1.
    pub radius: f64,
    /// The smallest and largest radius on screen, points.
    pub screen_radius: [f32; 2],
    /// The ball's rim, body and highlight.
    pub colors: [egui::Color32; 3],
    /// Colours each point by a value instead, when set
    /// (`physics_point_values.rs` `ColorByValue`).
    pub color_by: Option<operandi_core::physics_point_values::ColorByValue>,
}

/// One item's points on the graphics card.
struct Resident {
    /// Held, so a later frame's data can't take its address.
    data: Arc<PointData>,
    step: usize,
    color_by: Option<operandi_core::physics_point_values::ColorByValue>,
    buffer: wgpu::Buffer,
    count: u32,
    used: u64,
}

pub struct Renderer {
    /// Made the first time a view has points to draw, not at launch: an
    /// Intel driver's shader compiler (igc64.dll) crashed while making it,
    /// so the app didn't open at all for a tester with no simulated
    /// points in sight (#1747, 2026-12-19).
    pipeline: Option<wgpu::RenderPipeline>,
    targets: Targets,
    layout: wgpu::BindGroupLayout,
    resident: HashMap<u64, Resident>,
    prepared: HashMap<u32, Vec<(wgpu::BindGroup, u32)>>,
    frame: u64,
}

/// Frames an item's points stay on the card without being drawn (another
/// view may still draw them).
const KEPT_FRAMES: u64 = 120;

const SHADER: &str = r#"
struct Camera { eye: vec4<f32>, right: vec4<f32>, up: vec4<f32>, forward: vec4<f32>, params: vec4<f32>, view: vec4<f32> };
struct Params {
  // (radius in metres, smallest, largest radius in points, -)
  size: vec4<f32>,
  rim: vec4<f32>,
  body: vec4<f32>,
  light: vec4<f32>,
};
@group(0) @binding(0) var<uniform> cam: Camera;
@group(0) @binding(1) var<uniform> prm: Params;
// Per point: world position and size, then its own colour (w 1) or
// none (w 0: the item's colour).
@group(0) @binding(2) var<storage, read> points: array<vec4<f32>>;

const SAMPLES: u32 = //{samples}u;

// Depth buffer value at distance `z` along the view.
fn depth_at(z: f32) -> f32 {
  if (cam.params.z > 0.5) { return (z - cam.params.w) / z; }
  return (z + cam.eye.w) / cam.params.w;
}

struct Out {
  @builtin(position) position: vec4<f32>,
  // Across the ball, -1..1, up positive.
  @location(0) uv: vec2<f32>,
  // (distance along the view, radius in metres)
  @location(1) @interpolate(flat) ball: vec2<f32>,
  // The point's own colour, w 1; w 0 for the item's.
  @location(2) @interpolate(flat) own: vec4<f32>,
};

@vertex fn vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> Out {
  var corners = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
  let p = points[2u * ii];
  let d = p.xyz - cam.eye.xyz;
  let z = dot(d, cam.forward.xyz);
  let perspective = cam.params.z > 0.5;
  var out: Out;
  if (perspective && z <= cam.params.w) {
    // Behind the near clip: outside the view.
    out.position = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    return out;
  }
  let w = select(1.0, z, perspective);
  let real = prm.size.x * p.w;
  // Screen points a metre covers here.
  let scale = cam.params.y * cam.view.y * 0.5 / w;
  let drawn = clamp(real * scale, prm.size.y, prm.size.z) / scale;
  // A pixel of room around the ball for its smooth edge.
  let c = corners[vi] * (1.0 + 1.0 / (drawn * scale));
  let x = (dot(d, cam.right.xyz) + c.x * drawn) * cam.params.x;
  let y = (dot(d, cam.up.xyz) + c.y * drawn) * cam.params.y;
  out.position = vec4<f32>(x, y, depth_at(z) * w, w);
  out.uv = c;
  // A far ball drawn larger than it is doesn't reach further forward.
  out.ball = vec2<f32>(z, min(real, drawn));
  out.own = points[2u * ii + 1u];
  return out;
}

struct Pixel {
  @location(0) color: vec4<f32>,
  @builtin(frag_depth) depth: f32,
  @builtin(sample_mask) mask: u32,
};

// How much of the pixel lies inside the disc of `radius` at `centre`.
fn disc(uv: vec2<f32>, centre: vec2<f32>, radius: f32, pixel: f32) -> f32 {
  return clamp((radius - distance(uv, centre)) / pixel + 0.5, 0.0, 1.0);
}

@fragment fn fs(in: Out) -> Pixel {
  let pixel = max(fwidth(in.uv.x), 1e-6);
  let covered = u32(round(disc(in.uv, vec2<f32>(0.0), 1.0, pixel) * f32(SAMPLES)));
  if (covered == 0u) { discard; }
  // A dark rim, the body shifted toward the light, a small highlight.
  // A point's own colour shades like the item's (Ball::new).
  var rim = prm.rim.rgb;
  var body = prm.body.rgb;
  var light = prm.light.rgb;
  if (in.own.w > 0.5) {
    body = in.own.rgb;
    rim = body * 0.45;
    light = body + (vec3<f32>(1.0) - body) * 0.6;
  }
  var c = mix(rim, body, disc(in.uv, vec2<f32>(-0.12, 0.12), 0.82, pixel));
  c = mix(c, light, disc(in.uv, vec2<f32>(-0.34, 0.34), 0.28, pixel));
  let front = in.ball.x - in.ball.y * sqrt(max(1.0 - dot(in.uv, in.uv), 0.0));
  var out: Pixel;
  out.color = vec4<f32>(c, 1.0);
  let near = select(front, max(front, cam.params.w), cam.params.z > 0.5);
  out.depth = clamp(depth_at(near), 0.0, 1.0);
  out.mask = (1u << covered) - 1u;
  return out;
}
"#;

fn source(samples: u32) -> String {
    SHADER.replace("//{samples}", &samples.to_string())
}

fn point_bytes(data: &PointData, step: usize, most: usize, colors: Option<&[[u8; 3]]>) -> Vec<u8> {
    let mut out = Vec::new();
    let points = data.positions.iter().enumerate().step_by(step.max(1));
    for (i, p) in points.take(most) {
        let size = data.sizes.get(i).copied().unwrap_or(1.0);
        for v in [p.x, p.y, p.z, size] {
            out.extend_from_slice(&(v as f32).to_le_bytes());
        }
        let own = match colors.and_then(|c| c.get(i)) {
            Some(c) => [c[0], c[1], c[2]].map(|v| f32::from(v) / 255.0).to_vec(),
            None => vec![0.0; 3],
        };
        let flag = if colors.is_some_and(|c| i < c.len()) {
            1.0
        } else {
            0.0
        };
        for v in own.into_iter().chain([flag]) {
            out.extend_from_slice(&f32::to_le_bytes(v));
        }
    }
    out
}

fn params_bytes(p: &Payload) -> Vec<u8> {
    let color = |c: egui::Color32| {
        [c.r(), c.g(), c.b(), 255]
            .map(|v| f32::from(v) / 255.0)
            .to_vec()
    };
    let [smallest, largest] = p.screen_radius;
    let [rim, body, light] = p.colors.map(color);
    [
        vec![p.radius as f32, smallest, largest, 0.0],
        rim,
        body,
        light,
    ]
    .concat()
    .iter()
    .flat_map(|f| f.to_le_bytes())
    .collect()
}

impl Renderer {
    /// A different sample count uses the same uploaded points.
    pub(crate) fn take_scene_assets(&mut self, previous: &mut Self) {
        self.resident = std::mem::take(&mut previous.resident);
        self.prepared = std::mem::take(&mut previous.prepared);
        self.frame = std::mem::take(&mut previous.frame);
    }

    pub(crate) fn forget_view(&mut self, view: u32) {
        self.prepared.remove(&view);
    }

    pub fn new(device: &wgpu::Device, targets: Targets) -> Self {
        let buffer = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Operandi simulated points"),
            entries: &[
                buffer(0, wgpu::BufferBindingType::Uniform),
                buffer(1, wgpu::BufferBindingType::Uniform),
                buffer(2, wgpu::BufferBindingType::Storage { read_only: true }),
            ],
        });
        Self {
            pipeline: None,
            targets,
            layout,
            resident: HashMap::new(),
            prepared: HashMap::new(),
            frame: 0,
        }
    }

    /// The points pipeline for this renderer's targets (see `pipeline`).
    fn make_pipeline(&self, device: &wgpu::Device) -> wgpu::RenderPipeline {
        let targets = self.targets;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Operandi simulated points shader"),
            source: wgpu::ShaderSource::Wgsl(source(targets.samples).into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Operandi simulated points"),
            bind_group_layouts: &[&self.layout],
            push_constant_ranges: &[],
        });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Operandi simulated points"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                targets: &[Some(targets.color.into())],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: targets.depth,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: targets.samples,
                ..Default::default()
            },
            multiview: None,
            cache: None,
        })
    }

    /// Puts `draw`'s points on the card unless they are there already.
    fn upload(&mut self, device: &wgpu::Device, draw: &KindDraw, p: &Payload) {
        let now = self.frame;
        if let Some(r) = self.resident.get_mut(&draw.item)
            && Arc::ptr_eq(&r.data, &p.data)
            && r.step == p.step
            && r.color_by == p.color_by
        {
            r.used = now;
            return;
        }
        let limit = u64::from(device.limits().max_storage_buffer_binding_size);
        let colors = p.color_by.as_ref().and_then(|c| c.colors(&p.data));
        let bytes = point_bytes(
            &p.data,
            p.step,
            (limit / POINT_BYTES) as usize,
            colors.as_deref(),
        );
        if bytes.is_empty() {
            self.resident.remove(&draw.item);
            return;
        }
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Operandi simulated points"),
            contents: &bytes,
            usage: wgpu::BufferUsages::STORAGE,
        });
        self.resident.insert(
            draw.item,
            Resident {
                data: p.data.clone(),
                step: p.step,
                color_by: p.color_by.clone(),
                buffer,
                count: (bytes.len() as u64 / POINT_BYTES) as u32,
                used: now,
            },
        );
    }
}

impl KindRenderer for Renderer {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn prepare(&mut self, frame: &Frame<'_>, _encoder: &mut wgpu::CommandEncoder) {
        self.frame += 1;
        let now = self.frame;
        (self.resident).retain(|_, r| now.saturating_sub(r.used) < KEPT_FRAMES);
        self.prepared.remove(&frame.view);
        if frame.items.is_empty() {
            return;
        }
        let uniform = |label, contents: &[u8]| {
            frame
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents,
                    usage: wgpu::BufferUsages::UNIFORM,
                })
        };
        let camera: Vec<u8> = frame.camera.iter().flat_map(|f| f.to_le_bytes()).collect();
        let camera = uniform("Operandi simulated points camera", &camera);
        let mut draws = Vec::new();
        for draw in frame.items {
            let Some(p) = draw.payload.downcast_ref::<Payload>() else {
                continue;
            };
            self.upload(frame.device, draw, p);
            let Some(resident) = self.resident.get(&draw.item) else {
                continue;
            };
            let params = uniform("Operandi simulated points look", &params_bytes(p));
            let group = frame.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Operandi simulated points"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: camera.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: params.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: resident.buffer.as_entire_binding(),
                    },
                ],
            });
            draws.push((group, resident.count));
        }
        if !draws.is_empty() && self.pipeline.is_none() {
            self.pipeline = Some(self.make_pipeline(frame.device));
        }
        self.prepared.insert(frame.view, draws);
    }

    fn draw_opaque(&self, pass: &mut wgpu::RenderPass<'_>, view: u32) {
        let Some(draws) = self.prepared.get(&view).filter(|d| !d.is_empty()) else {
            return;
        };
        let Some(pipeline) = &self.pipeline else {
            return;
        };
        pass.set_pipeline(pipeline);
        for (group, count) in draws {
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..6, 0..*count);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shader_compiles_for_every_sample_count() {
        for samples in [1, 2, 4, 8] {
            crate::material_gpu::valid(&source(samples)).expect("the points shader validates");
        }
    }

    /// No points shader is compiled at launch (#1747): only once a view
    /// has points to draw (particle_draw_tests.rs draws them).
    #[test]
    fn the_pipeline_waits_until_there_are_points() {
        let Some(state) = crate::performance_tests::headless_gpu() else {
            return;
        };
        let targets = Targets {
            color: wgpu::TextureFormat::Rgba8Unorm,
            depth: wgpu::TextureFormat::Depth32Float,
            samples: 4,
        };
        let renderer = Renderer::new(&state.device, targets);
        assert!(renderer.pipeline.is_none());
        // Making it later still works.
        let _ = renderer.make_pipeline(&state.device);
    }

    #[test]
    fn points_carry_their_size_and_thin_out_by_step() {
        let data = PointData {
            positions: (0..5)
                .map(|i| glam::DVec3::new(f64::from(i), 0., 0.))
                .collect(),
            sizes: vec![1.0, 1.0, 2.0],
            ..Default::default()
        };
        let floats: Vec<f32> = point_bytes(&data, 2, 10, None)
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        // Points 0, 2 and 4; one without a size has size 1; none has its
        // own colour.
        let z = [0.0f32; 4];
        let want: Vec<f32> = [
            [0., 0., 0., 1.],
            z,
            [2., 0., 0., 2.],
            z,
            [4., 0., 0., 1.],
            z,
        ]
        .concat();
        assert_eq!(floats, want);
        assert_eq!(
            point_bytes(&data, 1, 2, None).len(),
            2 * POINT_BYTES as usize
        );
    }

    #[test]
    fn points_carry_their_own_colour_when_coloured_by_a_value() {
        let data = PointData {
            positions: vec![glam::DVec3::ZERO; 2],
            ..Default::default()
        };
        let colors = [[255u8, 0, 0], [0, 0, 255]];
        let floats: Vec<f32> = point_bytes(&data, 1, 10, Some(&colors))
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        assert_eq!(&floats[4..8], &[1., 0., 0., 1.]);
        assert_eq!(&floats[12..16], &[0., 0., 1., 1.]);
    }
}
